# Contributing

Thanks for helping. Issues and pull requests can be in English or Indonesian.

## Reporting a bug

Include your OS, `oputmaze --version`, the output of `oputmaze doctor`, and steps to reproduce.
Remove anything private from logs and episode files first.

## Making a change

1. Fork and create a branch.
2. Keep the change focused.
3. Check it:
   ```
   cargo build --release --locked
   cargo run --release -- check examples/demo-episode
   ```
4. For UI changes, add a screenshot to the pull request.

## Layout

| Path | What |
|---|---|
| `src/` | the desktop app (Rust, egui) |
| `worker/` | Python worker that renders frames and layers |
| `plugin/` | Claude Code skills loaded by the app |
| `examples/demo-episode/` | sample episode used by CI |
| `assets/brand/` | logo and icons, see [BRAND.md](assets/brand/BRAND.md) |

By contributing you agree your work is licensed under GPL-3.0-or-later.
