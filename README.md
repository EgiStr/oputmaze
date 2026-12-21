<p align="center">
  <img src="assets/brand/oputmaze-lockup.png" alt="oputmaze" width="420">
</p>

<p align="center">
  <b>An AI-first video editor where videos are code.</b><br>
  Point at what you want changed, say how, and your own Claude Code does the edit.
</p>

<p align="center">
  <a href="https://github.com/EgiStr/oputmaze/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/EgiStr/oputmaze?color=ff8048"></a>
  <a href="LICENSE"><img alt="License: GPL-3.0-or-later" src="https://img.shields.io/badge/license-GPL--3.0--or--later-ff8048"></a>
  <img alt="Platform: Windows x64" src="https://img.shields.io/badge/platform-Windows%20x64-0d0e12">
  <img alt="Built with Rust" src="https://img.shields.io/badge/built%20with-Rust-0d0e12">
</p>

<p align="center">
  <b>English</b> · <a href="README.id.md">Bahasa Indonesia</a>
</p>

<p align="center">
  <img src="docs/media/app.gif" alt="oputmaze playing the demo episode: preview, per-layer timeline and Claude panel" width="100%">
</p>

## Why

Timeline editors make you push pixels by hand. Code-based video is precise and versionable, but you end up
describing "the cloud on the left, around second four" to an AI in words.

oputmaze closes that gap. It is a desktop app (Rust + egui) that renders your scene scripts, lets you click
objects and layers, and hands Claude the exact function, file, line, time range and narration words you meant.

## Demo

A 20-second vertical video made entirely from [`examples/demo-episode`](examples/demo-episode): 2D scenes in
Python + pycairo, one 3D layer, narration synced by word. ([MP4 with audio](docs/media/demo.mp4))

<p align="center">
  <img src="docs/media/demo.gif" alt="Rendered demo video" width="270">
</p>

## Features

- **Click to target.** Hover the preview to see objects; click one and the function that draws it goes into Claude's context.
- **Per-layer timeline.** Every layer's visibility and motion, grouped by scene, next to camera, overlays, narration and waveform.
- **Chat that edits code.** "Swap the sea illustration for an undersea cable." You see the reply, the tools used, the cost and a diff summary.
- **Checkpoints.** Every Claude turn is saved. Roll back with one click.
- **2D and 3D.** pycairo scenes, plus `.sculta`, `.bd` and `.glb` models as layers inside them.
- **Reference matching.** Measure the cut rhythm, camera motion, color and loudness of a reference video and score yours against it.
- **Parallel render** to 1080x1920, 30 fps MP4 with audio.
- **Your account stays yours.** oputmaze only runs the `claude` CLI you installed and logged into. It never reads your credentials.

## Quick start (Windows)

1. Download `setup.exe` (no admin rights needed) or the portable `.zip` from [Releases](https://github.com/EgiStr/oputmaze/releases/latest).
   The files are not code-signed yet, so SmartScreen warns you: **More info → Run anyway**.
2. Run **Pasang kebutuhan** ("install requirements") from the Start Menu, or `scripts\setup-windows.ps1`.
   It installs Python 3.12 (pycairo, Pillow, numpy), ffmpeg, Git, Node.js and Claude Code with winget.
3. In a new terminal, run `claude` and log in once.
4. Open oputmaze, click **Health check**, then open `examples\demo-episode`.

Claude usage is billed to your own Claude Code subscription or API account.

## How it works

```mermaid
flowchart LR
  You -->|click + direction| App[oputmaze<br>Rust + egui]
  App -->|context block| Claude[claude CLI<br>headless]
  Claude -->|edits| Scripts[scene scripts<br>Python]
  Scripts --> Worker[Python worker]
  Worker -->|frames, layers| App
  App -->|render| MP4
```

oputmaze runs `claude -p` with streaming JSON, `--permission-mode acceptEdits`, an explicit tool allow-list,
and the skills in [`plugin/`](plugin). Claude can edit files in your episode folder without asking each time,
so open only episodes you trust: scene scripts are Python and run on your machine.

## Episode folder

```
episode/
  oputmaze.json        # created automatically if missing
  pipeline/*.py        # scenes: sc_xxx(c, t, a), SCENES, Clock, Cam
  audio/narasi.wav     # narration
  audio/words.json     # per-word timing
  3d/*.sculta          # 3D models
```

## Command line

```
oputmaze [episode]                                 open the app
oputmaze doctor                                    check Python, pycairo, Claude Code, ffmpeg, 3D tools
oputmaze check <episode> [--png out.png]           test an episode without the GUI (JSON output)
oputmaze render <episode> [--out x.mp4] [--workers N]
oputmaze render3d --in model.sculta --out x.png [--t seconds --az --el ...]
oputmaze ask <episode> "request"                   one Claude turn without the GUI
```

## Build from source

```
git clone https://github.com/EgiStr/oputmaze.git
cd oputmaze
cargo build --release
```

Windows needs the MSVC build tools. Linux needs `libxkbcommon`, `libgtk-3` and `libasound2`.
For 3D, put [Jolteon](https://github.com/wrong-nebula/jolteon), [BoneDry](https://github.com/wrong-nebula/bonedry)
and [Sculta](https://github.com/wrong-nebula/sculta) in `bin/` or on your `PATH`.

## Status and limits

Early (v0.1). Known limits:

- Release packages are Windows x64 only. Linux builds from source; macOS is untested.
- The app UI is English, but the CLI help, the setup script, the bundled Claude skills and the demo episode are still in Indonesian.
- 3D preview uses Jolteon's fast path; path-traced rendering is slow.
- Audio playback needs an audio device.

## Contributing

Issues and pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[GPL-3.0-or-later](LICENSE). Bundled components keep their own licenses, listed in [THIRD_PARTY.md](THIRD_PARTY.md).
