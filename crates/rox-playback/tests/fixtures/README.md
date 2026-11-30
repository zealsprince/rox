# Test fixtures

Every other test in this crate builds its bytes in Rust. An Ogg Opus stream needs an encoder, so these files are checked in with the commands that made them.

## tone-440.opus

One second of a 440 Hz sine, 48 kHz stereo, 64 kbit/s, around -21 dBFS peak (lavfi's sine level, so the decode tests bracket the level).

```
ffmpeg -f lavfi -i "sine=frequency=440:sample_rate=48000:duration=1" -ac 2 -c:a libopus -b:a 64k tone-440.opus
```

It holds 48960 decoded frames: 312 of encoder pre-skip, 48000 of tone and 648 of end padding. Getting exactly 48000 back means both trims were applied. Symphonia's Ogg reader never signals the pre-skip.

## dense-transients.opus

Two seconds of eight detuned sine partials under a noise burst that retriggers every 250 ms, 48 kHz stereo, 128 kbit/s, the channels detuned a hertz apart. A steady tone never produces a transient frame, so this one exercises CELT's short-block path.

```
ffmpeg -f lavfi -i "aevalsrc='0.15*sin(2*PI*110*t)+0.15*sin(2*PI*165*t)+0.12*sin(2*PI*220*t)+0.12*sin(2*PI*277*t)+0.1*sin(2*PI*330*t)+0.1*sin(2*PI*440*t)+0.08*sin(2*PI*660*t)+0.08*sin(2*PI*880*t)|0.15*sin(2*PI*111*t)+0.15*sin(2*PI*166*t)+0.12*sin(2*PI*221*t)+0.12*sin(2*PI*278*t)+0.1*sin(2*PI*331*t)+0.1*sin(2*PI*441*t)+0.08*sin(2*PI*661*t)+0.08*sin(2*PI*881*t)':s=48000:d=2" -f lavfi -i "anoisesrc=c=white:r=48000:a=1:d=2:seed=7" -filter_complex "[1:a]volume='exp(-30*mod(t,0.25))':eval=frame,aformat=channel_layouts=stereo[p];[0:a][p]amix=inputs=2:weights=1 1[o]" -map "[o]" -c:a libopus -b:a 128k dense-transients.opus
```

It holds 101 audio packets and decodes to exactly 96000 frames per channel after the trims, at an RMS near 0.125 and a peak of 0.77. Regenerating gives the same packets and decoded samples, but ffmpeg picks a random Ogg serial number, so 35 container bytes differ (checked on ffmpeg 8.1.2). Compare decoded PCM, not files.

It's the regression for `opus-decoder` 0.1.1, the crate used before `opus-pure`. That crate keeps CELT's anti-collapse mask, one bit per short block, in a `u8` (`src/celt/vq.rs`). A transient 20 ms frame has eight short blocks, and a band with `tf_select=1` and `tf_res=1` gives `tf_change = -1`, which doubles them to 16. `1 << i` for `i >= 8` then panics in debug and is silently wrong in release. libopus keeps the mask in an `unsigned`. Gated noise, drum-like decays, chirps and square waves all stay at eight blocks at any bitrate. This fixture panics `opus-decoder` 0.1.1 at packet 75 of 101, as do all fourteen tracks of a real-music corpus. `opus-pure` decodes it at -68 dB from libopus.

## Choosing the decoder

Every pure-Rust Opus decoder on crates.io was run through one harness: demux the Ogg to packets, decode one packet at a time under `catch_unwind`, and compare sample by sample with ffmpeg's libopus decode of the same file. Error is the RMS of the difference relative to the reference's RMS, over fourteen 192 kbit/s tracks. Each crate was called the way its own examples and tests call it.

| crate | result | error vs libopus |
| --- | --- | --- |
| opus-pure 0.2.1 | 14/14 clean | -89 to -126 dB |
| opuscule 0.2.1 | 14/14 clean | -89 to -117 dB |
| ruopus 0.1.2 | 14/14 clean | -89 to -117 dB |
| opus-decoder 0.1.1 + the u8 fix | 8/8 clean, rest not run | -56 to -82 dB |
| opus-rs 0.1.32 | decodes | -18 to -23 dB |
| mousiki 0.2.1 | decodes | -9 to -12 dB |
| opus-wave 3.0.1 | decodes | around 0 dB, output 1.75x too loud |
| rusty-opus 0.9.1 | decodes | silence |
| opus-decoder 0.1.1 | 0/14, panics every file | n/a |

The patched opus-decoder stopped at eight files because it runs about 90x slower: two seconds of audio take opus-pure 7 ms and it 610 ms, both in an optimised build with debug assertions and overflow checks on. `ropus`, `soundkit-opus` and `opus-embedded` build C, which ADR 2 rules out.

opus-pure has no dependencies or build script, keeps its `unsafe` to AVX2 and NEON intrinsics behind runtime detection, decodes into a caller-owned buffer, has a `reset_state` for seeks, and ships a conformance suite pinned to libopus 1.6.1. Its own suite of about 320 tests passes. opuscule and ruopus measured nearly as well, but neither has a reset, and ruopus returns a fresh `Vec` per packet.
