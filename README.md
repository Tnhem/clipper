# Clipper

A Windows desktop app for cutting and compressing video clips, with NVIDIA GPU encoding (NVENC).
Tauri 2 + React + TypeScript on the frontend, Rust + ffmpeg on the backend.

Three export modes:
- **Lossless cut** — `-c copy`, near-instant, keyframe-aligned.
- **Precise cut** — frame-accurate, NVENC quality-based re-encode, no size target.
- **Compress** — frame-accurate, NVENC VBR with multipass targeting 8 / 25 / 50 / 100 / 200 / 500 MB.

Plus a "Keep audio" toggle for muting clips, draggable in/out handles, frame-step controls, and live progress.

---

## Prerequisites

Install once:

1. **Rust** — https://www.rust-lang.org/tools/install (the `rustup` installer)
2. **Node.js 18+** — https://nodejs.org/
3. **Visual Studio Build Tools** with the "Desktop development with C++" workload — required by Rust on Windows
4. **WebView2 Runtime** — already on Windows 11; download for Win 10 from Microsoft
5. **FFmpeg on PATH** — easiest install:
   ```powershell
   winget install Gyan.FFmpeg
   ```
   Verify with `ffmpeg -version` in a new terminal.

Then in this folder:

```bash
npm install
```

## Run in dev mode

```bash
npm run tauri dev
```

First build downloads and compiles a lot of Rust crates (5–15 min). Subsequent runs are fast.

## Build the .exe

```bash
npm run tauri build
```

Output:
- Installer (`.msi` / `.exe`): `src-tauri/target/release/bundle/`
- Standalone binary: `src-tauri/target/release/clipper.exe`

Strip the installer if you just want the exe — Clipper is fully portable as long as ffmpeg is on PATH.

---

## Keyboard shortcuts

| Key | Action |
|---|---|
| `Space` | Play / pause |
| `←` / `→` | Seek ±0.5s |
| `Shift+←` / `Shift+→` | Seek ±5s |
| `,` / `.` | Previous / next frame |
| `I` | Set in-point at playhead |
| `O` | Set out-point at playhead |

You can also click anywhere on the timeline to seek, or drag the colored handles to set in/out.

---

## Architecture

```
src/                    React frontend
├── App.tsx             State + glue + keyboard shortcuts
├── components/
│   ├── DropZone.tsx
│   ├── VideoPlayer.tsx
│   ├── Timeline.tsx
│   ├── TransportControls.tsx
│   ├── SettingsBar.tsx
│   └── ProgressOverlay.tsx
├── types.ts            Shared types matching Rust structs
├── utils.ts            Time/bitrate/quality formatters
└── styles.css

src-tauri/              Rust backend
├── src/
│   ├── main.rs         Tauri builder + command registration
│   ├── commands.rs     Tauri command surface
│   └── ffmpeg.rs       ffprobe + ffmpeg spawning, progress streaming
├── tauri.conf.json     Window config, asset protocol scope, bundle
└── capabilities/default.json   Tauri 2 permissions
```

The backend spawns `ffmpeg` with `-progress pipe:1`, parses the key=value progress
stream, and emits `export-progress` events to the frontend. The current child
process is held in a `OnceCell<Mutex<Option<Child>>>` so `cancel_export` can kill it.

## Customizing the compression

All bitrate math lives in `src-tauri/src/ffmpeg.rs::build_args`. Switch presets there:

- `p1` (fastest, lowest quality) → `p7` (slowest, highest quality). `p6` is the current default.
- Audio bitrate ladder by target size is in the `Compress` branch.
- The 95% safety factor lives in `let safety = 0.95;` — raise it (e.g. 0.98) to use more of the budget at the risk of overshooting.

## Customizing the UI palette

All design tokens are CSS variables at the top of `src/styles.css`. The accent color
is `--accent: #ff3366`. Change it and the entire app retints.

---

## Known limitations

- The HTML5 `<video>` element won't preview some MKV/AVI codecs even though ffmpeg can transcode them. Preview goes black; export still works.
- NVENC requires an NVIDIA GPU. To support AMD/Intel/CPU, edit `build_args` to use `h264_amf`, `h264_qsv`, or `libx264`.
- Lossless cuts snap to the nearest keyframe before the in-point — that's how `-c copy` works. Use Precise mode for frame accuracy.
