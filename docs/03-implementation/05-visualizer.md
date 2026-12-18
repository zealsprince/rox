# Visualizer

How the spectrum analyzer and the waveform seekbar are wired: the PCM tap the engine
feeds, the analysis feed the UI drains into, the FFT, the per-track peaks cache format,
and the pacing between the feed and the paint callback. This makes the visualizer
contract from [components](../02-architecture/02-components.md#visualizer-subsystem)
concrete, within the call made in
[ADR 8](../02-architecture/decisions/08-adr-visualizer-rendering.md) (spectrum and
waveform draw with gpui primitives; generative visuals run as GPU shaders through the
vendored gpui, per its amendment and
[ADR 23](../02-architecture/decisions/23-adr-shader-pipeline.md)), plus the one panel
that takes the other side of that trade: Milkdrop, under
[ADR 28](../02-architecture/decisions/28-adr-milkdrop.md). Version-sensitive: the tap
ring is rtrb, the FFT is hand-rolled, the paint path is gpui's `canvas()`, and the
Milkdrop engine is libprojectM pinned to master commit `88f23c76` (CMake version 4.2.0;
the pin is in `scripts/vendor-projectm.sh` and `flake.nix`, bumped together), with the
patches under `patches/projectm/` applied on top by both.

## From the tap to the feed

The engine's PCM tap is the input. It's a second rtrb SPSC ring beside the sample
ring, 16,384 `f32` samples (`TAP_SAMPLES` in `rox-playback/src/output.rs`), and the RT
callback pushes a pre-volume copy of every stereo frame it plays and ignores push
failure, so the visuals track the program material rather than the listening level.
Lossy: a slow visualizer loses samples, never slows audio. This is
the same tap the [playback doc](01-playback.md#thread-and-channel-wiring) describes from
the producer side.

```
 RT output callback            tap thread (5 ms)               paint callback (canvas)
 ──────────────────            ─────────────────               ───────────────────────
 push pre-volume   ──tap ring──▶ Tap::drain: read all slots
 stereo frames                   push into AudioFeed
                                 (interleaved stereo)  ──feed──▶ latest_mono window
                                                                  Hann + FFT per zone
                                                                  fold bins to bar levels
                                                                  paint quads
```

The consumer side is one drain on a thread of its own. `Tap` (in
`crates/rox-services/src/player.rs`) starts it with the session, and every
`TAP_INTERVAL` = 5 ms it reads every available slot in one `read_chunk` and pushes the
two ring slices into the `AudioFeed`. Nothing here is real-time; the RT boundary is the
tap ring itself. The drain is off the UI thread because a window busy drawing holds it
back there: the feed goes stale for every visual at once, and a stall longer than the
ring drops samples.

`AudioFeed` (`crates/rox-viz/src/feed.rs`) is the seam. A `Mutex<VecDeque<f32>>` of
interleaved stereo, newest at the back, capped at `KEEP_SAMPLES` = `MAX_FFT_SIZE * 2 * 2`
= 65,536 samples (the largest window with slack), older samples dropped off the front on
every push. The feed also holds three atomics: `sample_rate` (`AtomicU32`, set per
session, 48,000 default), `written` (`AtomicU64`, total samples ever pushed), which lets
a view tell silence, nothing new, from a repeat of the same window, and `track`, the
queue entry that's audible, which the player's pump stamps on its 16 ms tick.
`latest_mono(out)` copies the newest `out.len()` frames folded to mono ((L+R)/2),
newest last, and returns how many it copied; short means not enough buffered yet.

`magnitudes(size)` is the spectrum every view shares. The feed keeps one `Analyzer`
per window size it has been asked for, and the spectrum it last produced alongside the
`written` count that window ended at. The first view to ask after a push runs the
transform, and every other view asking for the same size gets the same
`Arc<[f32]>` back until the feed moves again. `None` means the feed doesn't hold a full
window yet, or the size isn't one the analyzer takes, which answers `None` rather than
panicking with the lock held.

The signal hub (`crates/rox-viz/src/signal.rs`) is built bound to its player's feed
(`SignalHub::with_feed`). Every read that reports a value (`value`, `raw_value`,
`live`, `settling`) advances the engine first, deduped to once per frame by
`TICK_MIN`, and takes its song-change edge off the feed's `track`. There's no tick to
call from outside, so a new consumer only has to read it. `with_feed` is the
constructor for anything showing live values. The one hub without a feed comes from
`SignalHub::unfed`, used by the signals window when it opens with no workspace up.
With no player to borrow from, it builds a hub over the saved pool that never moves
and reads empty, so the pool stays editable and persistable without audio.

A route carries one reading onto a host's knob (`apply_routes`,
`crates/rox-panel-api/src/signal_ui.rs`). The reading goes through the route's curve, then
onto its span: `from + (to - from) * curve(value)`. Linear passes the value
exactly, overshoot included, as every route did before curves. The others hold it to 0 to
1 first: Ease In is `x^2`, Ease Out `1 - (1 - x)^2`, Ease In and Out the smoothstep
`x^2 (3 - 2x)`, and an exponent is `x^p` with `p` held to 0.1 to 10 (`Curve::bend`,
`crates/rox-viz/src/signal.rs`). Every route row has the curve picker, the shader slots'
route editor included.

The span is signed. A host whose knob has no meaning below zero holds the output there
itself: a shader slot and a canvas item's opacity and scale. Where the knob is an
offset, a canvas item's position or rotation sway, `"from": -1.0, "to": 1.0` swings it
the whole sway either way round its home. A host says which of its
targets are offsets (`RouteHost::signed`), and on those the Quiet and Loud sliders run
-100% to 100% with zero in the middle, and a typed value reaches 400% either way
(`SpanRange`). Elsewhere they run 0 to 100% and typing reaches 400%, as before. Neither
the parser nor the saved form changed, so a route reads and writes the same bytes.

Every route on one target counts. Each host's `RouteTargets::apply` composes a route's
output with what the routes before it left: a share of a setting multiplies and an offset
or a reading adds. A canvas sway adds and its opacity and scale multiply (below). A
shader slot's first route replaces its hand-set value and every route after adds to it.
There's no per-route flag: no shipped look or default workspace had two routes on one
target, so no picture moved. A knob's route row
lists every route on it, each with its own switch and trash, and right-clicking a bound
knob adds another route from the picked signal or from Time rather than repointing the
one there. Picking a signal the knob already follows opens that route instead. On an
offset, a new Time route starts at `-1` to `1`.

A route can read time instead of a signal. Its `time` holds a period in seconds, held to
0.1 to 3,600, a shape, and a phase from 0 to 1, and the reading is the shape at
`fract(t / period + phase)` with `t` in seconds on the host's own clock, taken in f64 so
a clock that has run for days keeps its precision (`Wave::at`). A saw climbs from 0 to 1
and drops back on the wrap, a triangle climbs to 1 halfway and back, and a sine is
`0.5 - 0.5 cos(2 pi x)`, so each starts its cycle at 0. `apply_routes` skips time routes.
A host with a clock reads them through `apply_time_routes`, and only the canvas has one,
so a time route anywhere else stays silent and its row offers no Time. Both fields save
only when set, a field that doesn't parse reads as its default, and a route saved before
them reads and writes the same bytes:

```json
{ "enabled": true, "signal": 0, "target": "bubble.y", "from": 0.0, "to": 1.0,
  "time": { "period": 6.0, "shape": "saw", "phase": 0.25 },
  "curve": "ease_out" }
```

An exponent saves as `"curve": { "power": 2.5 }`.

## FFT

`Analyzer` (`crates/rox-viz/src/analysis.rs`) is one window's worth of transform.
Hand-rolled and dependency-free: an FFT at these sizes at 60 Hz is nothing, and it keeps
the crate free of a DSP dependency until one is justified.

- **Window sizes**: `FFT_SIZE` = 4096 default, between `MIN_FFT_SIZE` = 512 and
  `MAX_FFT_SIZE` = 16,384. Must be a power of two; `new` asserts it. Short windows react
  fast, long ones resolve finer.
- **Window function**: a precomputed Hann window (`0.5 - 0.5 cos(2 pi t)`), with its sum
  cached for amplitude normalization.
- **Transform**: an in-place iterative radix-2 Cooley-Tukey FFT (bit-reversal
  permutation, then butterflies), real input in `re`, `im` zeroed each call.
- **Magnitudes**: `sqrt(re^2 + im^2) * 2 / window_sum` per bin, so a full-scale sine
  comes out near 1.0. Only the lower half-spectrum is returned (`size / 2` bins); the
  mirror above Nyquist is dropped.
- **Band mapping**: `log_bands(bands, lo_hz, hi_hz, sample_rate, half)` maps
  log-spaced bands across `lo_hz..hi_hz` to half-spectrum bin ranges, each at least one
  bin wide, so neighbours share bins where the FFT is too coarse to split them. It rounds
  each edge down to a bin, and the spectrum bars, the EQ window's bars and the stored
  acoustic vectors are built on that. `mel_bands` and `linear_bands` take the same
  arguments and round the same way for the spectrum's other scales. They share a helper
  that `log_bands` stays out of, so its edges can't move with theirs. A signal's band
  and the renderer spectrum's log row use `band_bins(lo_hz, hi_hz, sample_rate, half)`
  instead: the bins whose centres fall in `[lo_hz, hi_hz)`, at least one. The floor rule read a band about half a bin low. A
  tone a quarter hertz under a band's top edge read 7 to 31 dB under its level, and 0.1
  to 4.4 dB under with the centre rule; pink noise in 30 to 120 Hz read 2.6 dB louder
  than the centre rule reads it, and within 0.5 dB from 120 Hz up, at both 44.1 and 48
  kHz (`a_band_reads_the_bins_whose_centres_it_holds`, `rox-viz/src/signal.rs`).

## Spectrum panel

`SpectrumPanel` (`crates/rox-panels/src/spectrum.rs`) owns the config and the bar state.
`SpectrumConfig` is the per-view config, serialized into the panel's layout node (see
[panels](06-panels.md#the-panel-config-model)): `freq_lo` / `freq_hi` (analyzed range,
default 30 Hz to 16 kHz), `bar_width`, `bar_gap`, `fft_size` (default 8192), `gradient`,
`gradient_curve` (the ramp's exponent on the level, default 1.5), `outline`, `caps`, `freeze`, `cap_gravity`, `labels`, and the split-zoning knobs
`split` / `split_hz` / `fft_size_hi`. Split zoning analyzes below and above `split_hz`
at different window sizes, so each end of the range trades reactivity for resolution on
its own.

The calibration fields:

| Field | Values | Default |
|---|---|---|
| `freq_scale` | `log`, `mel` or `linear` | `log` |
| `floor_db` | -120 to -40 dBFS | -66 |
| `ceil_db` | -40 to 0 dBFS, at least 6 dB over the floor | -12 |
| `attack_ms` | 1 to 500 ms | 25 |
| `release_ms` | 10 to 2000 ms | 100 |
| `level_marks` | bool | false |

Each is left out of the saved config at its default, so a layout saved without them
loads with the -66 to -12 dB window, the 40/s and 10/s ease and the log layout, and
saves back byte for byte. `db_window` clamps the pair and pushes a ceiling that isn't
6 dB over the floor up to it; NaN reads as the default. An unknown `freq_scale` reads as `log` and leaves the
rest of the config alone.

The scale picks the band layout: `log_bands`, `mel_bands` or `linear_bands`. Mel is
O'Shaughnessy's `2595 log10(1 + f / 700)`; it gives the low end more hertz per band than
log does and the top end fewer. `FreqScale::frac` places a frequency along the axis for
the same scale, and the axis labels, the split-drag rule and the signal band overlay all
go through it. On a mel or linear axis the low marks pack together, so a mark closer than
`LABEL_GAP` = 0.05 of the axis to the last labeled one keeps its rule and drops its label.

`Bars` is the state machine between the feed and the paint. One `step` per frame:

1. Derive the bar count from the width, `(width / (bar_w + bar_gap))` clamped to
   `MIN_BARS` = 16, `MAX_BARS` = 512.
2. If the mapping changed (bar count, rate, range, fft sizes, split), rebuild the zones
   and reset the level vectors. Each `Zone` is a window size and its slice of band
   bin-ranges.
3. If there's new audio since last tick (`written` moved), take the feed's `magnitudes`
   at each zone's size and set each bar's target from the band's peak magnitude in dB:
   `20 log10(peak)`, normalized from the floor to the ceiling and clamped to 0..1. The
   magnitudes put a full-scale sine at 1.0, so the window is in dBFS. With no new audio
   the targets hold until the feed has been idle past `SILENT_AFTER` = 0.15 s, then the
   bars fall to silence.
4. Ease each level toward its target. Each frame a bar covers `dt / tau` of the gap,
   where tau is `attack_ms` rising and `release_ms` falling, so a step lands about 63% of
   the way in one tau; a frame longer than tau lands all of it. The defaults are the
   40/s rise and 10/s fall the bars were tuned at. Peak-hold caps rise with the bar and
   fall back under `cap_gravity`.
5. Set `alive` if any bar or cap is still above `EPSILON`.

`paint` draws the frame with gpui quads in a `canvas()` callback: dB gridlines at
-20, -40 and -60 where they fall inside the window, then per bar a filled bar (flat accent, or a loudness gradient when `gradient` is on) or a hollow
outline, plus a peak-hold cap when `caps` is on. With `level_marks` on, an overlay
replaces the gridlines with labeled ones in the style of the frequency marks: round dBFS
levels inside the window at the first step of 3, 6, 10 or 20 dB that keeps it to six
marks, labeled at the low end of the axis, the top one with its unit. A band at the
ceiling reaches `DEPTH_FILL` = 0.94 of the panel, and the marks sit on that scale. Both
`step` and `paint` run inside the paint callback on the UI thread, which is the
[components](../02-architecture/02-components.md#visualizer-subsystem) boundary for
windowed analysis: its cost is one window per frame however long the track runs. Only
the whole-file decodes below, the waveform precompute among them, leave the UI thread.

## Oscilloscope panel

`OscilloscopePanel` (`crates/rox-panels/src/oscilloscope.rs`) draws the newest audio as
a trace. `OscilloscopeConfig` carries `window_ms` (1 to 100, default 20), `gain`,
`trigger` and `trigger_level`, `channels` (mono, overlay or split), `line_width`,
`fill`, `grid`, the gradient fields, `persistence` (how many past frames trail behind)
and `freeze`.

On each frame with fresh audio, `Scope` pulls three windows' worth of the newest samples
and draws one window of them, starting at the trigger. The stereo modes trigger on the
left channel and draw the right from the same start.

- **Off**: the newest window, so the trace scrolls.
- **Rising** and **Falling**: the first whole sample where the signal crosses
  `trigger_level` that way, within the older two windows. A tone whose period isn't a
  whole number of samples starts up to a sample apart from one frame to the next, and
  harmonics or hiss can put the crossing on a different part of the cycle.
- **Pitch**: the trace locks to the fundamental. It's opt-in: `Rising` stays the
  default, and a saved config loads with the trigger it had.

Pitch runs in five steps:

1. The pull grows to at least one window plus `pitch::window_for(rate)`, a power of two
   that holds two periods of 50 Hz: 2048 samples at 44.1 and 48 kHz.
2. `PitchTracker::period` (`crates/rox-viz/src/pitch.rs`) reads the period off the
   oldest of those samples with McLeod's normalized square difference function: the
   autocorrelation through two FFTs at twice the window, divided by the energy at each
   lag. It takes the first key maximum within 0.9 of the highest, interpolates it with a
   parabola, then re-reads the period at the largest multiple that fits (up to 8) and
   divides back down, which cuts the interpolation error by that multiple. The function's
   height at the period is the clarity: near 1 for a steady tone, under 0.5 for noise.
3. The trace locks once the clarity reaches 0.8 and holds the lock down to 0.6, so a
   wavering note doesn't flip between the lock and the crossing every frame.
4. `pitch::rising_zero` reads the fundamental's phase with a Hann-weighted least-squares
   fit of one sinusoid at the period, solving for its negative-frequency image too so a
   short window doesn't bias a plain tone. It places the rising zero from that phase,
   then reads the phase again over a window centred on that point and nudges it. The
   centred reading sits on the same part of the waveform every frame, so the harmonics'
   bias stays constant. It also never extrapolates with the period, which on a glide is
   an average over the window.
5. The drawn window starts at that fractional sample, each point interpolated between
   its neighbours.

With no clear pitch, a fundamental under a fifth of the waveform's level (a tone with
its fundamental missing), or less than two periods of room around the zero, the frame
takes the rising crossing at `trigger_level`. Silence and noise land there.

On generated sines, a band-limited sawtooth, a tone with harmonics and a 220 to 247 Hz
glide, the start moves under 0.002 samples between frames. Under hiss about 22 dB down
it moves 0.35 samples, where the rising crossing jumps half a period. Release builds
measure the period at 110 to 114 microseconds and the lock at 4.8 per frame for the
2048-sample window (`pitch_cost`, ignored by default). rox-viz builds at opt-level 3 in
the dev profile too.

## Frame pacing

Two clocks drive redraws, so the panel animates while playing and settles cleanly when
it stops:

- **Playing**: the pump ticks the player's clock, which the panel
  observes through `observe_clock`, so it repaints on the next frame. The player itself
  notifies only on state changes, so a window with nothing moving draws nothing.
  `step` reads the feed's `written` counter moving as fresh audio.
- **Not playing but still moving**: `body` calls `request_animation_frame()` while
  `bars.alive`, so the decay and the falling caps finish animating after audio stops
  without holding a frame loop open once they settle.
- **Frozen**: with `freeze` on and playback paused, `step` parks the levels exactly where
  they are and stops animating; paint keeps showing the standing frame. A settings edit
  that remaps the bars still applies, because the feed keeps the last window and the
  frame re-analyzes at the new mapping.

Both clocks go through `pace::Pace` with the panel's frame rate limit, so under a
limit the repaint waits for its slot. With none set the calls are the plain ones. The
limits are in [Panels](06-panels.md#frame-rate-limits-and-high-dpi).

A track loaded paused has never pushed anything into the tap, so the frozen bars would
have nothing to show. `Player::prime_feed` closes that: it decodes one window at the
current position off-thread (`engine::decode_window`, resampled to the device rate,
interleaved stereo) and pushes it into the feed so the frozen frame is real.

## Waveform peaks cache

The waveform seekbar draws from a peak reduction of the whole track, cached to disk so
the strip comes back instantly after the first play instead of re-decoding. Each bin is a
`PeakBin` (`rox-library/src/peaks.rs`): the sample extremes over its frames, which draw
the outer envelope, and the RMS across them, which draws the flatter loudness band
inside it.

`engine::decode_peaks(path, bins)` (`rox-playback/src/engine.rs`) is the reducer. It
decodes the whole file through the same path playback uses, no audio device, and folds
it to at most `bins` bins per lane: a coarse pass of one bin per `BLOCK_FRAMES` = 2048
frames keeps memory flat whatever the track length, then folds down to `bins` keeping
each bucket's extremes so transients aren't averaged away and taking the root mean
square of the bucket's RMS values. Bins are normalized so the loudest extreme hits 1,
with a `pow(0.7)` perceptual curve so quiet passages stay visible. The RMS goes through
the same scale and curve so it never leaves the envelope. The waveform panel asks for
`PEAK_BINS` = 2048 bins and resamples that down to the drawn bar count at paint time.

A remote track with a length but no whole bytes yet draws a `Growing` waveform
(`rox-playback/src/growing.rs`): the same bins, placed by frame position over the
stated length, each marked known once audio lands in it. Unknown bins draw as the
pulsing stand-in. A download feeds it from a decode trailing the bytes, and a stream
past the download cap from the PCM tap at the playhead. It's never cached; only the
whole-bytes decode is.

The cache is one small binary file per track under `waveforms/` in the app's data dir
(`crates/rox-library/src/peaks.rs`). The entry name is `{fnv1a(path):016x}.peaks`, an
FNV-1a hash of the path; the path stored inside disambiguates a hash collision. The
layout, little-endian throughout:

```
offset  bytes  field
0       8      magic  b"roxwave3"
8       8      source size   (u64)
16      8      source mtime  (u64, unix seconds)
24      4      path length N (u32)
28      N      path bytes
28+N    4      bin count C   (u32)
32+N    C*12   C triples of (min, max, rms) f32
```

The magic is the format version, bumped when the layout changes so old entries read as
misses and get rewritten. Load re-derives the source's `(size, mtime)`, and a mismatch
on size, mtime, path, magic, or a truncated body is a miss, not an error: the file was
edited or replaced, or the entry is stale or garbage, and the panel decodes fresh and
overwrites. `store` failures log and move on; a lost entry only costs a re-decode next
time.

The panel's load is one background task: `peaks::load` first, and on a miss
`decode_peaks` then `peaks::store`, all on the background executor so a long track's full
decode never touches the UI thread. A generation counter drops a result that arrives after
the track already changed.

## Milkdrop panel

A MilkDrop preset is a program, not a shader: a per-frame equation block, a warp mesh,
custom waves and shapes, and hand-written GLSL for the composite. Twenty years of them
exist and nothing but libprojectM runs them, so rox links libprojectM in and gives it
the three things it needs: a current OpenGL context, a framebuffer, and audio. None
of rox's renderers (blade on Vulkan and Metal, Direct3D 11 on Windows) will let a
second renderer into their swapchain, which is why the engine runs on a thread with a
context of its own and the frame comes back over the CPU. That readback is the cost
ADR 8 refused for the generative visual and ADR 28 takes here, because the alternative
is porting MilkDrop to WGSL.

```
 rox-milkdrop worker (own GL context)            UI thread (MilkdropPanel canvas)
 ────────────────────────────────────            ───────────────────────────────
 drain commands
 feed.since(cursor) ──▶ projectm_pcm_add_float
 projectm_opengl_render_frame_fbo(fbo)
 glReadPixels ──▶ PBO[n]      (async)
 map PBO[n-1], flip rows ──▶ Frame { seq }  ──slot──▶ frame_after(last_seq)
 sleep to the next 1/fps deadline                     update_user_texture(id, rgba8)
                                                      paint_screen_shader(one-pass chain)
```

Three crates split the work. `rox-milkdrop-sys` is the C API: `build.rs` runs cmake on
the vendored projectM source and links the static library and the C++ runtime, and
`src/lib.rs` is hand-written `extern "C"` declarations checked against the headers, no
bindgen. `rox-milkdrop` is the engine, DSP-adjacent like `rox-viz` and drawing nothing.
The panel is in `rox-panels` beside every other panel.

**The worker.** `Engine::spawn` starts one thread named `rox-milkdrop` and returns at
once, since a cold driver can take a second to hand over a context. The thread makes a
windowless context (`context.rs`: EGL surfaceless on Linux through glutin, CGL on macOS,
WGL on Windows behind a 1x1 window nobody shows, a 1x1 pbuffer where surfaceless is
refused), creates the projectM instance with a load proc that resolves GL through
glutin, and loops on a wall-clock deadline at `1/fps`. A slow frame is absorbed rather
than drifting the schedule. Each iteration drains the command channel, pulls what
arrived on the `AudioFeed` since its cursor (`AudioFeed::since`, the one addition this
made to `rox-viz`; a slow reader gets a gap, never a repeat), pushes it as stereo PCM
in chunks capped at `projectm_pcm_get_max_samples`, and renders into an FBO. The
readback runs through two pixel buffer objects: frame N's `glReadPixels` starts into one
while frame N-1 is mapped out of the other, one frame of latency spent on not stalling
the pipeline. The mapped rows are flipped top-first into a publish buffer and swapped
into the shared slot with a sequence number. Failure at any step is a
`Status::Failed(message)` the panel shows as body text, never a panic: a machine with
no usable GL keeps every other panel working. A readback the driver refuses to map is
a failure too, after `MAP_MISS_LIMIT` refusals in a row (thirty, half a second at sixty
frames), since one refusal is a hiccup the next frame covers and a run of them is a
driver that never will. The status a running worker publishes carries `GL_RENDERER`
and `GL_VERSION` beside the projectM version.

libprojectM's own log goes through `projectm_set_log_callback`, set once per process
before the first engine and forwarded to `log` under a `projectm:` prefix, error and
fatal as `error`, warn as `warn`, info as `info`. Without the callback every `LOG_*` in
the library is a no-op, so the GL probe's summary line, shader compile errors, and
failed texture loads go nowhere. A Windows release build has no stderr to catch them
either. On a worker's thread each line goes through that worker's `Ledger` first (see
the notes below), and a line already seen since the last load began isn't logged
again. A shape's missing image is logged by projectM on every frame the shape draws,
sixty lines a second, and reaches rox's log once per load.

The panel shows a message in two states that aren't failures but look like one from
the chair. A worker still `Starting` past `STALL_GRACE` (five seconds, counted from
the spawn or the latest resume) gets "still starting" over the body; a `Running`
worker that has never put a frame up as a texture gets "no frame has arrived" with the
renderer and GL version named. Both keep the transport controls, since pressing Next
and watching a preset name land is how a reader tells a live worker from a dead one.
Until this, both states were a black panel with no word, which on the machine it
happens on looks like the feature working with the lights off.

The context ask is 3.3 core first, then, off macOS, the driver's default (no version,
compatibility profile). The retry exists because of one Windows report: an Intel
driver refused the versioned core request with `0xC007000D`, a code no header names,
and the same code shows up in id Tech game logs on Haswell-era Intel parts right after
they hand out 3.1. projectM accepts a 3.3+ compatibility context and probes the version
itself, so a driver that can only do 3.1 is refused there, with the version in the log.

Everything the panel paints over the frame (the preset banner, the transport strip, the
failure and stall overlays) is a deferred draw. The frame is a shader region, and the
DirectX renderer runs regions once at the deferred-draw boundary, after every ordinary
primitive, so text painted in tree order sat under the opaque frame. That's why the
same Windows report showed a black panel and not the failure message the panel had
been drawing all along. Blade runs regions in paint order and isn't affected.

The GL the crate calls for itself (framebuffer, texture storage, the PBOs, `glGetString`
for the log) is twenty-eight `extern "system"` pointers in `gl.rs`, resolved by name off
the same load proc. No `gl` or `glow` crate for twenty-eight functions.

Preset switches are the one reentrant path: projectM's callbacks fire from inside its
own render call, so they only record what happened and the actual load runs on the
next loop iteration. The switch-requested callback picks the next preset from the
library's rotation (random unless locked).

**A preset projectM refuses.** `projectm_load_preset_file` runs the failed callback
before it returns, so `Worker::play` knows the answer when the call comes back. A
refused file is an `Event::PresetFailed` with projectM's message and nothing else: no
`PresetChanged`, the preset that was up still up, `Engine::preset` still naming it, and
the file kept off the Previous trail. `advance`, which Next, the timed switch and the
first pick at startup share, passes over a refused pick for another, `ADVANCE_TRIES`
(four) times. A saved preset that's refused at startup falls back to `advance` too, so a
library with something in it never comes up on the idle preset.

The timed switch needs one more thing. projectM asks for a switch once and waits for a
load to start before it asks again, and a refused load never starts, so a rotation that
landed on a broken file would stop for good. After a timed switch that loaded nothing,
the worker sets the preset lock to the value it already has, the one call that clears
that wait, and projectM asks again on the next frame. `REFUSED_RUN_LIMIT` (sixteen
refusals in a row) ends that, so a folder of nothing but broken presets goes quiet
instead of failing a load every frame.

**A preset that runs without something.** projectM loads a preset whose shader doesn't
compile or whose texture isn't found, and says so only in its log. `notes.rs` reads
those lines back into `NoteKind`:

| projectM logs | level | `NoteKind` | what runs instead |
|---|---|---|---|
| `[PerPixelMesh] Error loading warp shader code:<reason>` | error | `WarpShader` | no warp shader, the mesh alone |
| `[PerPixelMesh] Error compiling warp shader code.` | error | `WarpShader` | the same |
| `[FinalComposite] Error loading composite warp shader code: <reason> - Using fallback shader.` | warn | `CompositeShader` | projectM's plain composite |
| `[FinalComposite] Error compiling composite warp shader code - Using fallback shader.` | warn | `CompositeShader` | the same |
| `[TextureManager] Failed to find requested texture "<name>"` | warn | `Texture(name)` | a placeholder texture |
| `[Shader] Error compiling fragment shader: <log>` and `[Shader] Error linking compiled shader program: <log>` | error | none: the detail of the shader line after it | |

The "loading" lines are a shader body projectM couldn't make sense of (no `shader_body`,
an unbalanced brace). The "compiling" lines cover both a shader the HLSL translator
refused, which logs nothing more, and one the GLSL compiler refused, whose own message
comes in the `[Shader]` line just before. The texture line is also what a file that's
there but won't decode gets, and what a shape's `image=` gets. projectM loads `.jpg`,
`.jpeg`, `.png`, `.bmp`, `.dib`, `.tga` and `.dds`. A sampler named `rand00` with no
texture in any folder to pick from never reaches the texture line: its declaration is
left out, the shader fails to translate, and the note is the shader's. A texture line
with an empty name is a random pick that came back empty, and is no note.

Which preset a line belongs to comes from where projectM was called from. Its log
callback is one per process, and runs on the thread that called into projectM before
that call returns. Every engine has a thread of its own (a panel's, the backdrop's, each
thumbnail worker's), so a worker keeps a thread-local `Ledger` and reads its own engine's
lines and no other's.

- `projectm_load_preset_file` compiles both shaders and looks up every texture they
  sample before it returns (`StartPresetTransition` calls `Preset::Initialize`). What
  the ledger takes in between `begin` and `loaded` is that preset's. `Worker::play` pushes
  the load's notes as `Event::PresetNote { path, kind, detail }` in one batch with its
  `PresetChanged`, so no reader takes the change without them. A refused load's lines
  are dropped.
- A shape's image is looked up on every frame the shape draws, so its line comes out of
  the render call. `Ledger::rendered` gives a frame's lines to the preset on screen when
  that preset is the only one drawing. After a hard cut that's at once. After a soft cut
  projectM draws the outgoing preset beside the incoming one for
  `projectm_get_soft_cut_duration` (three seconds), and a line from a frame in between
  could be either one's, so those are dropped. The image is asked for again on the first
  frame after the blend, plus `BLEND_SLACK`, and the note arrives then.
- A line still unread when a load begins is dropped by `begin`, since it came from a
  frame of the preset before.
- Each kind is reported once per load.

The thumbnailer's engines report notes the same way, and `thumbs.rs` keeps only the
shader ones. A shader compiles the same on every engine, but a thumbnail engine searches
the app's own `textures/` folder alone, and a texture it can't find may be one a panel
finds inside a pack.

**Frames are shared, not copied.** `frame_after` used to clone the buffer out of the
slot, and the texture upload copied it again; at a 776x1049 panel that measured 2.6 ms
of UI thread per frame, almost all of it two three-megabyte allocations faulting in a
page at a time. The pixels are now behind an `Arc`, the panel hands the same handle to
the upload, and the worker takes the buffer back once the last handle drops, so the
steady state allocates nothing on either side.

**The panel.** `MilkdropPanel` (`crates/rox-panels/src/milkdrop.rs`) spawns the engine
lazily on the first paint with a real size, hands the saved preset in with the spawn
so the worker comes up on it instead of shuffling one first, and pushes the rest of its
config down as commands (duration, beat sensitivity, hard cuts, lock, rotation) so a
restored layout comes up as it was left. The paint closure runs in order:

1. Work out the render size: the panel's device pixels times the config's `scale`,
   each side clamped to 128..=4096. A new size is only acted on when it's seen for a
   second consecutive frame (one `request_animation_frame` of debounce), so a drag
   doesn't thrash the FBO. When it commits: release the old dynamic texture, register a
   new one at the new size, send `Command::Resize`, drop the chain so it re-registers.
2. `engine.frame_after(last_seq)`: a newer frame at the texture's size goes up through
   `update_user_texture`; one from before a resize is dropped, its seq still advancing so
   it's dropped once.
3. Register the one-pass chain if missing: `register_user_shader_chain` with `FRAME_WGSL`
   as `main`, the texture bound as the asset `frame` and the grade's colour strip as
   `ramp`. A chain with an asset can only run as a screen pass, so it's painted with
   `paint_screen_shader` keyed by the panel's entity id, the same branch the shader
   panel's feedback buffer takes. Fade, hue turn, tint, the grade and the flips reach the
   pass through the signal slots.
4. `request_animation_frame` while animating: a docked panel renders cached, and the
   recorded pass replays with stale values unless the view is dirtied every frame.

Texture and chain are keyed by the window that issued them, because a compiled
pipeline and an uploaded texture both belong to one window's renderer. Popping the
panel out registers a fresh pair in the new window; the pair left behind dies with the
old window, the same life a registered image has there.

Why a dynamic texture and a chain rather than `img()` with a fresh `RenderImage` per
frame: that path runs through the sprite atlas and needs an allocation and a `drop_image`
every frame for what is really a video stream. The chain path also means a Milkdrop
frame composes like any other shader surface, so the panel takes a surface shader over
the top. The three window calls it relies on (`register_dynamic_texture`,
`update_user_texture`, `release_user_texture`) are the `c6-dynamic-user-textures.patch`
addition to the vendored gpui, on both the blade and DirectX backends.

**The grade.** `crates/rox-panel-kit/src/grade.rs` is shared by the panel and the
Milkdrop backdrop, and grades the frame by two settings split as the Ember renderer splits
them: `colors`, what the frame is painted in, and `ground`, what it's laid on. Ground Theme
lays it on the theme's background: added to it on a dark theme, whose ground keeps its hue
at no more than 0.25 lightness and 0.06 chroma, and printed like ink on a light one, where
each channel the light lacks is soaked out of the background. Which of the two follows
Ember's rule, read off the palette the theme is heading for: a background rox reads as
light and at least 0.55 lightness is paper. When song theming flips the theme with the
cover, or Ground is switched, the two looks cross-fade over 0.35 seconds. Ground Dark adds
the frame to black, which leaves the preset's own dark ground as it is on either theme.
Ember's Dark lifts a light theme's ground to a neutral grey at 0.25 lightness instead, and
Milkdrop keeps the raw black so a panel saved under the old Preset colour looks as it did.
A config saved with the single `color` field loads as the pair that looks the same: Preset
as Preset on Dark, Theme as Preset on Theme, Palette and Cover as themselves on Theme.

Colors Preset keeps the frame's own colours. Palette and Cover repaint the frame from a
ramp (`grade/ramp.rs`) built the way Ember builds its faithful look. The parts it reads are a cover's pixels clustered in Oklab
(`rox_design::cover`, worked out with the seed when the cover is baked) or, for Palette,
the theme's accent and highlight with the cover's two colours under song theming. Colours
and greys each get a strip of twelve stops by the share they cover: colours in hue order
from past the widest gap, greys dark to light. Each stop is lifted to one working
lightness so a dark cover still glows, and two far hues switch at their midpoint instead
of blending. The ramp goes to the pass as a 256 by 2 texture, the colour strip above the
grey one. A coloured pixel takes the colour stop its own hue lands on, with the hue circle
walking the strip from red out to cyan and back so it has no seam. A grey pixel takes the
grey stop its lightness lands on. A cover with no colour in it paints every pixel from its
greys by lightness, and one with no greys gives its grey pixels the colours by lightness.
The pixel's lightness then darkens its stop toward black or, past the knee, pales it
toward white. A new ramp, from a track change or a theme change, eases in over a second,
and Cover with no cover playing paints as Palette. The grade works in linear light, since the
frame's texture samples that way, and encodes to sRGB on the way out: the window surface
isn't an sRGB format, so linear values written as they are show too dark, and a dark
theme's ground comes out black.

**Parking.** What a pause or a stop does to the picture is the config's `fade` switch,
hold by default in the panel. Under hold the panel sends `Command::Pause` and keeps the
last frame up: the worker stops rendering and reading back, and every UI frame after that
samples a texture that's already there. Under fade the visual goes down to the panel
background first and parks at the bottom of the fade, since a parked worker publishes
nothing and pausing on the event would freeze the picture the fade is taking away. A
panel that comes up under hold with nothing playing (launch, a layout or workspace
apply, a panel added from the menu, a tab first shown) runs a warm-up before it parks:
`WARM_FRAMES` frames counted on `Engine::seq`, capped at `WARM_LIMIT` from the engine
reaching `Running`, then it holds the last one. The engine hears silence through it, and
a fresh engine's first frame is a bare waveform on black, which is why one frame isn't
enough. A held panel that takes a new size warms up again, since the parked worker never
renders at it. So does a held panel whose preset changes while idle, from its controls,
its menu, the picker or the `debug.milkdrop` verbs: idle there's no motion to blend
from, so the change goes out as a hard cut, and the warm-up runs on the new preset.
Idle under hold the panel keeps the engine locked with `SetLocked(true)`, so the timed
switch can't take the preset away during a warm-up. The user's own lock comes back when
the panel runs again. Under fade
an idle change is a hard cut too, and the parked worker stays parked. A switch to hold
afterwards warms up the new preset instead of holding the frame from before it. The
worker drives projectM's clock with `projectm_set_frame_time`, and that clock only runs
while frames render. projectM times presets and blends on it, so a parked engine comes
back with its preset's remaining time intact and doesn't switch on the first frame.
With no presets the panel skips the warm-up and stays bare under its "No presets yet"
banner. Play sends `Resume`. Under hold, the `run_focused` switch, off by default, lets the
panel's own focus keep the worker running so presets can be browsed in silence. It's
opt-in because focus is sticky (the dock focuses the active tab, any click on the panel
takes it), and a paused track with the visual still cycling under it reads as the pause
not having taken. The backdrop has the same hold-or-fade switch on the Appearance
page, fade by default, and parks on whether any window's player is playing rather than on
focus, which it hasn't got. A renderer can draw the backdrop too, under its own section
of the Appearance page, over this one and under the backdrop shader
([11-renderers.md](11-renderers.md#the-backdrop)).

**Presets on disk.** `settings::milkdrop_dir()` is `data_dir()/milkdrop`, with
`presets/` and `textures/` under it, plus any extra roots from the config. Nothing
creates it; the packs are the user's download, and the settings page names the three
worth having. `PresetLibrary::scan` walks the roots for `*.milk` case-insensitively and
sorts them, reading nothing inside the files: only libprojectM's parser can tell a
broken preset from a working one, and that answer arrives as `PresetFailed`. The same
walk collects every `textures/` directory it passes, and the worker hands projectM the
app's own `textures/` folder first and then those, because libprojectM searches only the
paths it's given and never beside the preset file, and the big packs ship their images
inside the pack. The directory layout is the one structure it keeps, since the packs
organise themselves by category folder, and a `Rotation` narrows what Next, Previous and
the timed switch step through to one folder or to the favourites list. With no presets
found projectM's built-in idle preset renders, so the panel is never blank. The idle
preset is a picture like any other, so the panel puts "No presets yet. Click to add
some." in the name banner's corner over it, and the click opens the picker.

The walk also counts what it passed over. `PresetLibrary::skipped` is the files under
the roots that aren't presets, as a lowercase extension and a count, most first: a
`.milk2`, a zip of presets that was never unpacked, a shader file. What a pack ships
beside its presets isn't counted: anything under a `textures/` folder, images, text
files, dotfiles and files with no extension. The picker's footer, its empty state and
the folder list print the count with the extensions, and add a line about unpacking when
one of them is an archive. The walk also counts the presets under each root
(`PresetLibrary::counted_roots`), with None for a root that wasn't a folder when it was
walked.

**The folder list.** The roots are app-wide (`core_settings::milkdrop_roots`), so one
component draws them wherever they're edited: `preset_browser::preset_folders`, on a
Milkdrop panel's Presets page and in the Milkdrop section of the Appearance page, under
the backdrop's preset. It's a table on the shape of Settings > Library's sources: a line
on what the folders are for, a head naming the Folder and Presets columns, then a row per
folder. rox's own `presets/` folder comes first, marked as such and with no Remove, then
the user's folders. A row has the path, which loses its start when it doesn't fit and
shows whole in a tooltip, the preset count from the drawing host's `Scan`, and Open and
Remove as icon buttons. A folder that wasn't there for the walk has a warning mark,
"Folder not found" in its tooltip, no count, and Open greyed out. Under the rows
is a note while a walk runs and what the last walk passed over. Add Folder and Rescan are
`preset_folder_actions`, in the head of the section that holds the table: the section
header on the panel's page, the block's header on the Appearance page. The Appearance
page draws it with the backdrop switched off too, since a panel reads the same folders.
Nothing walks for a backdrop that isn't painting, so `backdrop_visual::folders_scan` asks
for the first walk there, and for another when the folders were edited since the one it
holds.

The panel's page closes the section with the packs hint in an info banner
(`panel::banner_with`), headed as advice for rox's own folder, with each pack's name a
link.

Remove takes a folder off the list and touches nothing on disk, which its tooltip says.
There's no confirm: Add Folder puts it back. The hosts follow the edit with a walk, and
the worker takes the new library without loading anything, so a preset from the removed
folder stays up until the next switch, and the rotation steps through what's left. A
starred preset from a removed folder stays in the library as a favourite.

The picker doesn't repeat the list. Its Manage Folders button calls
`panel_settings::open_app_search`, which opens the app's Settings on the Appearance page
with the search box set to the list's label, so the window comes up on those rows.

**Walking the roots.** A walk is a stat per file, and a big pack on a slow disk takes
seconds, so no walk runs on the UI thread. The panel (`MilkdropPanel::request_scan`) and
the backdrop (`backdrop_visual::request_scan`) each read the roots, the textures folder
and the favourites on the UI thread, run `PresetLibrary::scan` on the background
executor, and take the library back in `scan_landed` and `landed`. One walk at a time
per host: asking during a walk runs another after it. A changed library moves the
host's scan generation, goes to the worker as `Command::SetLibrary`, and is logged with
its preset count. Until the first walk is back the host holds no library: the worker
isn't spawned yet, and the picker and the Presets page say "Looking for presets..."
where an empty list would have read as an answer.

Nothing watches the roots. A walk is asked for:

- on the panel's first render, and on the backdrop's first paint while it's enabled;
- when the picker opens and each time its window takes focus back
  (`PresetHost::rescan`), and when the preset folders are edited from any window;
- when a window showing the panel or the backdrop takes focus back, at most once per
  `RESCAN_GAP` (five seconds), which is the moment after a file was dropped in from a
  file manager and what a backdrop left to rotate by itself relies on;
- when the panel's Presets page is visited and a root's modified time has moved, and
  from the folder list's Rescan button on either page;
- when the Appearance page draws the folder list and the backdrop holds no walk of the
  folders as they are now;
- when a picked preset turns out to be gone from disk.

The picker reads its host's `Scan` on every render (the generation, whether the first
walk is still out, and what was passed over) and takes the preset list again when the
generation or the favourites and folder lists move.

**Telling the user a preset didn't load.** `preset_browser::failure_text` is the one
wording: "The file is no longer in its folder." when the file is gone, and otherwise
projectM's reason without the tag it opens with and with the file's name in place of
its whole path. Where it shows depends on who asked. A preset somebody picked (a tile,
Random, the one saved from last time) is tracked as `asked` until the worker answers.

- The panel puts "<name> didn't load" and the reason in the name banner's corner, for
  `FAILED_HOLD` (six seconds) after a pick and the banner's two seconds when the
  rotation passed a broken file, and puts its Now Showing readout and saved preset back
  on what the worker is still drawing.
- The backdrop has no surface of its own. A pick that didn't load raises one toast,
  keyed so a second replaces the first: in the picker's window when it's open, and
  otherwise in the window the user is in, with a Choose Preset button. The Appearance
  page keeps the same line as a banner under the Preset row until a pick loads. The
  saved preset goes back to what's showing, so a restart doesn't land on the broken
  file. The rotation passing a broken file is only logged, since the worker has
  already moved on to another.
- The picker's tile for a preset the thumbnailer couldn't render carries the same text
  in a tooltip that wraps inside the window.

A worker that can't start at all is a different thing: the panel says so over its body,
and the Appearance page shows the driver's message in a banner straight under the
backdrop's switch.

**Telling the user what a preset runs without.** A note is about a preset that plays, so
it gets no toast, no banner, and no word when the rotation brings the preset up.
`preset_browser::note_lines` is the one wording, a line per kind, with the missing
textures named together. `note_details` holds the quieter lines: projectM's reason for a
shader, cleaned like a failure's and cut to its start, and where rox looks for a
texture.

The notes are kept for the run beside the thumbnails (`Thumbnailer::noted`, reached
through `rox_panels::milkdrop::noted` and `notes`). `Thumbnailer::loaded`, which both
hosts already call on `PresetChanged`, clears a preset's notes, and that load's own
follow it. A texture dropped into a folder is found by the next load: projectM lists the
texture folders again on every load, and a folder that didn't exist before reaches it
with the next walk's `SetLibrary`.

- The panel puts the lines under the name in the banner for `NOTE_HOLD` (six seconds)
  when the user brought the preset up: a pick, or Next, Previous and Random. With the
  name banner switched off there's no line.
- The picker's header puts them under the name of the preset that's up, with Open
  Textures Folder beside them when a texture is among them.
- The picker's tile and list row get a small info mark beside the star, with the lines
  and the details in its tooltip. It shows once any engine has loaded the preset this
  run, which a thumbnail render counts as for the shaders.

**Driving it from the socket.** `debug.milkdrop` (ADR 22's debug scope, `roxctl
milkdrop` from a shell, in debug builds only) reaches the first Milkdrop panel in the front workspace by verb
rather than by pixel: `status` reads back the preset that's up, the lock, the scan
count, the rotation, the engine state, and projectM's message for the last preset it
refused; `load <file>` puts a preset up from any path, scanned or not, and re-reads the
file on a repeat call; `lock`, `next`, and `prev` do what the context menu does, and
`rescan` asks for a walk, whose count a later `status` shows. `frame <out.png>` hands back the worker's newest readback as PNG. That's engine
output (the frame before the panel's tint, grade, and flips) rather than a capture of
the window, which keeps it on the data side of the ADR's "pixels stay a screenshot
job" line. Together they make the preset-authoring loop a script: write the file, load
it, read the snapshot for a compile failure, dump a frame.

**The frame rate readout.** Show Frame Rate on the Tuning page, `show_frame_rate` in the
config and off by default, puts a chip in the panel's top left corner. Its big number is
frames shown, the uploads the paint closure counts in step 2, since that's what reaches
the screen. The line under it is the rate the render thread reaches, counted on
`Engine::seq`, against the rate the engine was given: the config's `fps`, or a lower application
limit. The two differ when the window draws slower
than the engine: the slot keeps only the newest frame, and the ones it replaced are
never uploaded. A 120 fps target in a window drawing about 61 frames a second reads 62
shown and 120 rendered. Parked or paused, both read 0. Both counts are kept whether the
chip is on or not, so it adds no work per frame. `frame_rate::ticking`
(`crates/rox-panel-kit/src/frame_rate.rs`) reads them on its own timer every 250 ms,
`Rate` averages each over the last second so one late frame doesn't swing the digits,
and the panel repaints for the chip only when a rounded number changes. While a frame
rate limit holds the rate, a third line names it and where it comes from: the panel, the
application, or the background rate. Switching it off
drops the timer. The chip is a plain child of the panel rather than a deferred one, so a
dialog's scrim covers it as it covers the visual.

**What it costs.** `cargo run -p rox-milkdrop --release --example headless -- <presets>`
runs the engine for ten seconds with no UI and prints the baseline the zero-copy
follow-up is judged against. At 1920x1080 and 60 fps over the Cream of the Crop pack
on a desktop GPU: 600 frames delivered in 10.0 s, average readback (map and flip) of
1.7 ms per frame. The cmake build of libprojectM inside `cargo build` is about 18 s
cold on a 32-thread machine and cached after that.

## Reference

The shared analysis is in `crates/rox-viz`: `feed.rs` (`AudioFeed`, the tap-to-view
seam and the shared spectrum), `analysis.rs` (`Analyzer`, the Hann-windowed FFT and
`log_bands`), `pitch.rs` (`PitchTracker`, `rising_zero`), `signal.rs` (the signal hub),
`lib.rs` (exports). The panels and the on-disk pieces are spread across three crates:
`crates/rox-panels/src/spectrum.rs` (`SpectrumPanel`, `SpectrumConfig`, the `Bars` state
machine), `crates/rox-panels/src/oscilloscope.rs` (`OscilloscopePanel`,
`OscilloscopeConfig`, the `Scope` state and the triggers),
`crates/rox-panels/src/waveform.rs` (`WaveformPanel`, the peaks load and the
morphing strip), `crates/rox-library/src/peaks.rs` (the cache format), and
`crates/rox-services/src/player.rs` (`Tap`, `prime_feed`). The tap producer and
the offline decoders (`decode_peaks`, `decode_window`) are in `crates/rox-playback`:
`output.rs`, `engine.rs`.
Milkdrop is three crates: `crates/rox-milkdrop-sys` (`build.rs` runs cmake on
`vendor/projectm`, `src/lib.rs` is the FFI surface), `crates/rox-milkdrop` (`lib.rs` for
`Engine`, `Frame`, `Command`, `Status`; `worker.rs` the render thread; `context.rs` the
headless GL context per platform; `gl.rs` the twenty-eight raw GL calls; `library.rs`
`PresetLibrary` and `Rotation`; `notes.rs` `NoteKind` and the `Ledger`;
`examples/headless.rs` the cost baseline), and
`crates/rox-panels/src/milkdrop.rs` (`MilkdropPanel`, `MilkdropConfig`, `FRAME_WGSL`, the
paint closure and the settings pages). The preset browser, `PresetHost`, `Scan`,
`failure_text`, `note_lines` and `preset_folders` are in
`crates/rox-panel-api/src/preset_browser.rs`, the picker window in
`crates/rox/src/milkdrop_picker.rs`, and the backdrop in
`crates/rox/src/backdrop_visual.rs`. The grade both draw through is
`crates/rox-panel-kit/src/grade.rs` (`Grade`, the WGSL) with `grade/ramp.rs` (`Ramp`,
`RampEase`, `source`), and a cover's parts come from `crates/rox-design/src/cover.rs`. `AudioFeed::since` in `crates/rox-viz/src/feed.rs`
is the worker's audio pull, `patches/gpui/c6-dynamic-user-textures.patch` adds
the three window calls the panel draws through, and
`patches/gpui/c8-dynamic-texture-registration-errors.patch` makes the registration
report a device that refused the allocation instead of keeping an id over nothing.
