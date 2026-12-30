# Clipper

A small Windows app for cutting and compressing video clips on an NVIDIA graphics card.
Written entirely in Rust, with ffmpeg doing the decoding and encoding. It follows the
Windows 11 style, including Mica and your light or dark setting.

- **Compress**: cut and shrink to 8, 25, 50, 100, 200 or 500 MB.
- **Precise**: cut on the exact frame and re-encode at high quality.
- **Lossless**: cut instantly without re-encoding, starting at a keyframe.

## Install

Download `Clipper-<version>-setup.exe` from the [latest release](../../releases/latest) and
run it. It installs for your user only, so it doesn't need administrator rights, and it can
install FFmpeg for you if you don't have it.

The installer isn't signed, so Windows may show "Windows protected your PC". Choose
**More info**, then **Run anyway**. You can uninstall Clipper from Settings > Apps.

## Build it yourself

You need [Rust](https://rustup.rs) 1.93 or newer, the Visual Studio Build Tools with
"Desktop development with C++", and FFmpeg on your PATH (`winget install Gyan.FFmpeg`).

```powershell
cargo run --release
```

To build the installer, also install NSIS (`winget install NSIS.NSIS`), then run:

```powershell
powershell -ExecutionPolicy Bypass -File installer\build.ps1
```

## Shortcuts

| Key | Action |
|---|---|
| `Space` | Play or pause |
| `←` `→` | Move 0.5 seconds |
| `Shift` + `←` `→` | Move 5 seconds |
| `,` `.` | Previous or next frame |
| `I` | Start the clip at this frame |
| `O` | End the clip after this frame |
| `Ctrl` + `O` | Open a video |

Drag the ends of the timeline to trim, or click anywhere on it to seek.

## Good to know

- Compress and Precise need an NVIDIA card. Codecs your card can't encode are greyed out.
  AV1 needs an RTX 40 series or newer.
- Resolutions refer to the short side, so 720p means 1280×720, or 720×1280 for portrait video.
- If a compressed file comes out over its target, Clipper encodes it again with a lower
  bitrate or resolution, up to two more times.
- Lossless copies the video as is, so formats that MP4 can't hold will fail. Use Precise for those.
- Recordings with several audio tracks let you pick one, mix them, or keep them all.

## Code

| File | What it does |
|---|---|
| `src/app.rs` | Window, shortcuts and layout |
| `src/widgets.rs`, `src/theme.rs` | Windows 11 style controls, Mica, colours and fonts |
| `src/player.rs`, `src/sound.rs` | Preview: ffmpeg pipes frames and sound to the window and speakers |
| `src/plan.rs` | Settings, and the maths for bitrate and resolution |
| `src/export.rs` | ffmpeg command lines, progress, cancelling |
| `src/media.rs` | Reading video properties with ffprobe |
| `src/process.rs` | Starting ffmpeg and stopping it reliably |
| `installer/` | The Windows installer |

`cargo test` runs real exports, so it needs FFmpeg and an NVIDIA card with AV1 support.
