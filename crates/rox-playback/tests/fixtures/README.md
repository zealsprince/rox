# Test fixtures

Every other test in this crate synthesizes its bytes in Rust. An Ogg Opus
stream can't be hand-built without an encoder, so this directory is the
exception: the files are checked in, and the commands that made them live here
so they can be regenerated.

## tone-440.opus

One second of a 440 Hz sine, 48 kHz stereo, at 64 kbit/s. It's a quiet tone,
around -21 dBFS peak, because that's where lavfi's sine generator sits; the
decode tests bracket the level rather than expecting full scale.

```
ffmpeg -f lavfi -i "sine=frequency=440:sample_rate=48000:duration=1" -ac 2 -c:a libopus -b:a 64k tone-440.opus
```

The file holds 48960 decoded frames: 312 of encoder pre-skip, 48000 of tone,
and 648 of end padding. That split is what makes it a gapless test rather than
just a decode test. Getting exactly 48000 frames back means both trims landed,
and the pre-skip half is the interesting one because Symphonia's Ogg reader
never signals it.

## dense-transients.opus

Two seconds of eight detuned sine partials under a noise burst that retriggers
every 250 ms, 48 kHz stereo at 128 kbit/s, the two channels detuned by a hertz
against each other so they don't collapse to mid. It exists to hold CELT's
time-resolution path open, which the 440 Hz tone above cannot do: a steady sine
never provokes a transient frame, so it never exercises the code that splits a
frame into short blocks.

```
ffmpeg -f lavfi -i "aevalsrc='0.15*sin(2*PI*110*t)+0.15*sin(2*PI*165*t)+0.12*sin(2*PI*220*t)+0.12*sin(2*PI*277*t)+0.1*sin(2*PI*330*t)+0.1*sin(2*PI*440*t)+0.08*sin(2*PI*660*t)+0.08*sin(2*PI*880*t)|0.15*sin(2*PI*111*t)+0.15*sin(2*PI*166*t)+0.12*sin(2*PI*221*t)+0.12*sin(2*PI*278*t)+0.1*sin(2*PI*331*t)+0.1*sin(2*PI*441*t)+0.08*sin(2*PI*661*t)+0.08*sin(2*PI*881*t)':s=48000:d=2" -f lavfi -i "anoisesrc=c=white:r=48000:a=1:d=2:seed=7" -filter_complex "[1:a]volume='exp(-30*mod(t,0.25))':eval=frame,aformat=channel_layouts=stereo[p];[0:a][p]amix=inputs=2:weights=1 1[o]" -map "[o]" -c:a libopus -b:a 128k dense-transients.opus
```

Regenerating gives the same audio but not the same file: ffmpeg picks a random
Ogg serial number per run, so 35 container bytes move while the packet
payloads and the decoded samples come back bit for bit identical. Checked on
ffmpeg 8.1.2. Diff the decoded PCM, not the file, if you ever need to confirm
a regeneration.

The file holds 101 audio packets and decodes to exactly 96000 frames per
channel after the trims, at an RMS near 0.125 and a peak of 0.77.

### What it's guarding

The decoder this crate used before `opus-pure` was `opus-decoder` 0.1.1, which
panics on ordinary music. CELT's anti-collapse mask is one bit per short block,
and that crate accumulated it in a `u8` (`src/celt/vq.rs`) while the block
count reaches 16 once a negative `tf_change` doubles it. `1 << i` for `i >= 8`
then overflows: a panic in debug, and in release the shift amount is masked
instead, so the mask is silently wrong and the anti-collapse never fires where
it should. libopus keeps the same mask in an `unsigned` and only narrows it at
storage.

This is a hard bug to provoke on purpose. It needs a transient frame at 20 ms
(so eight short blocks) *and* a band where the encoder chose `tf_select=1` with
`tf_res=1`, the one combination in the table that yields `tf_change = -1` and
doubles eight to sixteen. Gated noise, drum-like decays, chirps and square
waves all top out at eight blocks no matter the bitrate. Dense tonal content
under repeated broadband transients is what tips it over, which is why the
signal above looks the way it does.

Measured, not assumed: this fixture panics `opus-decoder` 0.1.1 at packet 75 of
101. All fourteen tracks of a real-music corpus panic it too, most inside a
second. `opus-pure` 0.2.6 decodes the fixture clean, with an RMS error 133 dB
below the signal against libopus 1.6.1.

The reference for that figure is libopus in float. ffmpeg decodes Opus with its
own decoder unless told otherwise, and that one sits at -68 dB on this file, so
the decoder has to be named before the input:

```
ffmpeg -c:a libopus -request_sample_fmt flt -i dense-transients.opus -f f32le reference.f32
```

## dense-transients.mka

The first 26 packets of `dense-transients.opus`, copied into Matroska without
re-encoding, so both files decode to the same samples. It covers the pre-skip in
a container that stamps packets in milliseconds.

```
ffmpeg -i dense-transients.opus -t 0.5 -map_metadata -1 -c copy -fflags +bitexact dense-transients.mka
```

It decodes to 24648 frames: 26 packets of 960, less 312 of pre-skip. This one
regenerates byte for byte on ffmpeg 8.1.3.

## Why opus-pure

Every pure-Rust Opus decoder on crates.io was put through the same harness:
demux the Ogg to raw packets, decode one packet at a time under `catch_unwind`,
and diff sample by sample against the same file decoded by ffmpeg's libopus.
Error is RMS of the difference relative to RMS of the reference, over fourteen
192 kbit/s tracks. The patched opus-decoder row stops at eight files: at 90x
the decode time it was still grinding hours later, and eight was already enough
to place it.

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

Speed separates them too. Decoding the same two seconds of audio, opus-pure
takes 7 ms and the patched opus-decoder takes 610 ms, about 90x slower, which
is what shipping per-band debug logging in the hot path costs. Both measured in
the same build: optimised, with debug assertions and overflow checks left on,
which is the profile that catches the shift overflow at all.

opus-rs, mousiki, opus-wave and rusty-opus are wrong on their own terms, not
through misuse: each was called the way its own examples and tests call it.
`ropus`, `soundkit-opus` and `opus-embedded` are disqualified before measuring
because they build C.

opus-pure wins on more than the number. It has no dependencies and no build
script, its `unsafe` is all AVX2 and NEON intrinsics behind runtime feature
detection, it decodes into a caller-owned buffer so the decode path never
allocates, it has a real `reset_state` for seeks, and it ships a decoder
conformance suite pinned against libopus 1.6.1 output. Its own test suite,
about 320 tests, passes clean. opuscule and ruopus measured nearly as well but
neither exposes a reset, and ruopus returns a fresh `Vec` per packet.

## triangles-*.wv and triangles-16.mka

Triangle waves in whole numbers, a different period per channel. The tests
compute the same waves, so a lossless file has to decode to them exactly.
`triangles.py`:

```python
import struct

def write(name, channels, bits, rate, frames, floats=False, quiet=0):
    data = bytearray()
    for frame in range(frames):
        for channel in range(channels):
            period = 400 + 100 * (0 if quiet else channel)
            half, at = period // 2, frame % period
            rise = at * 2 - half if at < half else 3 * half - 2 * at
            sample = 0 if frame < quiet else (1 << (bits - 3)) * rise // half
            if floats:
                data += struct.pack("<f", sample / 8388608)
            else:
                # A WAV keeps 8-bit samples unsigned.
                sample += 128 if bits == 8 else 0
                data += sample.to_bytes(bits // 8, "little", signed=bits > 8)
    size = 4 if floats else bits // 8
    mask = {1: 0x4, 2: 0x3, 4: 0x33, 6: 0x3F, 8: 0x63F}[channels]
    head = struct.pack("<HHIIHHHHI", 0xFFFE, channels, rate, rate * channels * size,
                       channels * size, size * 8, 22, size * 8, mask)
    head += struct.pack("<H", 3 if floats else 1)
    head += bytes.fromhex("000000001000800000aa00389b71")
    body = b"WAVEfmt " + struct.pack("<I", len(head)) + head
    body += b"data" + struct.pack("<I", len(data)) + data
    open(name, "wb").write(b"RIFF" + struct.pack("<I", len(body)) + body)

write("triangles-16.wav", 2, 16, 44100, 22050)
write("triangles-8-mono.wav", 1, 8, 22050, 5000)
write("triangles-32.wav", 2, 32, 96000, 6000)
write("triangles-24-surround.wav", 6, 24, 48000, 2400)
write("triangles-float.wav", 2, 24, 44100, 6000, floats=True)
```

```
python3 triangles.py
wavpack --blocksize=4096 triangles-16.wav -o triangles-16.wv
wavpack --blocksize=1000 triangles-8-mono.wav -o triangles-8-mono.wv
wavpack -h --blocksize=2000 triangles-32.wav -o triangles-32.wv
wavpack -h --blocksize=1000 triangles-24-surround.wav -o triangles-24-surround.wv
wavpack -h --blocksize=2000 triangles-float.wav -o triangles-float.wv
wavpack -b256 --blocksize=4096 triangles-16.wav -o triangles-hybrid.wv
ffmpeg -i triangles-16.wv -t 0.1 -c copy -fflags +bitexact triangles-16.mka
```

Made with wavpack 5.6.0. The blocks are far shorter than the encoder's usual
half second, so a small file still has several to seek between. The Matroska
file holds the first two of them without their headers, which rox refuses.

## triangles-*.ape

The same waves for Monkey's Audio, with two longer ones, since most of its frames hold
73,728 blocks and a seek needs two of them, and with the depths and layouts that go
through code of their own:

```python
write("triangles-long.wav", 2, 16, 44100, 80000)
write("triangles-mono.wav", 1, 8, 8000, 160000)
write("triangles-4.wav", 4, 16, 44100, 1000)
write("triangles-8.wav", 8, 24, 48000, 800)
write("triangles-quiet.wav", 2, 16, 44100, 76000, quiet=73728)
```

The last one is a frame of silence, then one whose sides are the same. The encoder has a
flag for either.

```
mac triangles-long.wav triangles-16.ape -c2000
mac triangles-24-surround.wav triangles-24-surround.ape -c4000
mac triangles-float.wav triangles-float.ape -c5000
mac triangles-mono.wav triangles-mono.ape -c1000
mac triangles-32.wav triangles-32.ape -c3000
mac triangles-4.wav triangles-4.ape -c2000
mac triangles-8.wav triangles-8.ape -c3000
mac triangles-quiet.wav triangles-quiet.ape -c2000
```

Made with the Monkey's Audio 13.72 SDK, built from
https://monkeysaudio.com/files/MAC_1372_SDK.zip.

Two more hold what no program writes any more. They come from the test encoder in
`crates/rox-ape/src/tests/encoder.rs`, and a test there makes them again:

- `triangles-old.ape` is the first 6,000 blocks of the 16-bit wave as version 3.97,
  the one of 2002.
- `squares-24.ape` is a square wave near full scale, computed the way versions 5.01 to
  8.43 did for 24 bits.

The encoder leans on the decoder's own code, so what it writes was checked elsewhere.
Music in versions 3.93 to 3.99, at every level, in 8, 16 and 24 bits, decodes to its
source in both `mac` 13.72 and FFmpeg 6.1.1, and `mac` decodes the squares.

## *.mpc

Musepack, in stream versions 7 and 8. `triangles-sv8.mpc` is the first 22,050 frames of the
16-bit wave above. `noise-sv8.mpc` is loud noise, in which the encoder gives a first frame
of 32 bands 16 to mid and side, a count it writes in a way of its own:

```python
seed, noise = 10, []
for _ in range(1500 * 2):
    seed = (seed * 1664525 + 1013904223) % 2**32
    noise.append(((seed >> 16) - (seed >> 31 << 16)) >> 2)  # signed 16 bits, stereo, 44.1 kHz
```

```
mpcenc triangles-16.wav triangles-sv8.mpc
mpcenc --quality 10 noise.wav noise-sv8.mpc
```

`mpcenc` is that of the `musepack-tools` package in Debian, r495. It only writes version 8,
so `triangles-sv7.mpc`, the same wave, comes from `encode_sv7_from_pcm_s16` in
`oxideav-musepack` 0.0.5 with its default settings. `mpcdec` and FFmpeg 6.1.1 read all three.

## broadcast-localhost.cert.der and broadcast-localhost.key.der

A throwaway certificate for `localhost` and its key, for the in-memory Icecast
server in `src/broadcast.rs`'s TLS tests. It signs itself and nothing trusts
it, which is what the refusal tests need. The key guards nothing.

```
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -keyout k.pem -out c.pem -days 36500 -subj "/CN=localhost" -addext "subjectAltName=DNS:localhost" -addext "basicConstraints=critical,CA:FALSE"
openssl x509 -in c.pem -outform DER -out broadcast-localhost.cert.der
openssl pkcs8 -topk8 -nocrypt -in k.pem -outform DER -out broadcast-localhost.key.der
```
