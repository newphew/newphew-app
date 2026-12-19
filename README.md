# Newphew

A tiny single-window app that does the do

| Input | What it does |
|---|---|
| `Space` / `Enter` / left click | SMACK NEPHEW |
| `C` | Add one falling, randomly coloured circle |
| `Shift` + `C` | Add nine falling, randomly coloured circles |
| `R` | Add one tiny light (a full-brightness random colour) |
| `Shift` + `R` | Add nine tiny lights (up to 64 alive at once) |
| Drag a circle | Pick it up and throw it |
| `F` | Toggle FPS, frametime, movement count, system info, and render size |
| `P` | Clear all circles and lights |
| `Escape` | Pause and open the menu |

## Lights

Lights are small physics circles that you can drag and throw like any other. Each one is
ray traced per pixel against every normal circle.

## Run from source

    cargo run --release

## Building

| Platform | Output | Build command |
|---|---|---|
| Windows | `newphew.exe` | `cargo build --release` on Windows |
| macOS | `Newphew.app` (universal) | `bash packaging/make-macos-app.sh` on a Mac |
| Linux | `newphew-linux-x64.tar.gz` & `newphew-linux-x64.AppImage` | `cargo build --release`, then `bash packaging/make-linux-packages.sh` |

Linux build deps: `curl libasound2-dev libx11-dev libxkbcommon-dev libwayland-dev`.
Linux runtime: ALSA (`libasound.so.2`), plus X11 or Wayland.

### Notes
- Runs at 30 FPS while the window is unfocused.
- Keeps the window square while resizing.
- Uses logical window sizing and renders at the display's physical resolution for sharp high-DPI output.
- Windows binary and macOS app are unsigned, so SmartScreen or Gatekeeper may warn on first launch.
- uses a bundled Comic Relief font (SIL Open Font License, see `assets/ComicRelief-OFL.txt`).
