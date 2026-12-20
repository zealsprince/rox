# Test fixtures

The scanner tests build their audio in Rust where they can. An Ogg Vorbis
stream needs an encoder, so its file is checked in, with the command that made
it.

## silence.ogg

A tenth of a second of silence, 8 kHz mono, untagged. The tests copy it and
write the tags they read back.

```
ffmpeg -f lavfi -i anullsrc=r=8000:cl=mono -t 0.1 -c:a libvorbis -q:a 0 -map_metadata -1 -fflags +bitexact -flags:a +bitexact silence.ogg
```

## library-1.36.4-schema.json

The library schema 1.36.4 left at step 31, as the store tests record a schema.
