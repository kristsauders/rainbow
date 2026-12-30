# Fixture media

Project-owned assets, generated 2026-12-30 with ffmpeg on the build machine
(no third-party content, no copyrighted material):

- `still.png`: 1024x576 `testsrc2` test pattern, single frame.
- `clip.mp4`: 2 s, 320x180, 10 fps `testsrc2` pattern with a 440 Hz tone,
  H.264/AAC, faststart.

They exist so the media pipeline (import, re-encode, serve) can be exercised
end to end with licensed, owned fixtures. The pipeline re-encodes them to its
fixed dimensions (stills 800 px wide, video 960 px wide) before serving; the
originals are never served as-is.
