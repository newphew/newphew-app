# Newphew

A tiny single-window app that does the do

| Input | What it does |
|---|---|
| `Space` / `Enter` / left click | SMACK NEPHEW |
| `C` | Add a falling, randomly coloured circle |
| Drag a circle | Pick it up and throw it |
| `F` | Toggle the FPS & frametime display |
| `P` | Clear all circles |

## Run from source

    cargo run --release

## Building

| Platform | Output | Build command |
|---|---|---|
| Windows | `newphew.exe` | `cargo build --release` on Windows |
| macOS | `Newphew.app` (universal) | `bash packaging/make-macos-app.sh` on a Mac |
| Linux | `newphew-linux-x64.tar.gz` & `newphew-linux-x64.AppImage` | `cargo build --release`, then `bash packaging/make-linux-packages.sh` |

### macOS release workflow

The release workflow builds the universal Mac app on a self-hosted Mac runner. To set it up, open the repository's **Settings → Actions → Runners → New self-hosted runner**, select macOS, and follow GitHub's [runner setup instructions](https://docs.github.com/en/actions/hosting-your-own-runners/managing-self-hosted-runners/adding-self-hosted-runners). Keep the default `self-hosted` and `macOS` labels so the workflow can find it. The runner user needs Rustup and Xcode Command Line Tools available on its `PATH`.

To keep the runner available while this Mac is on, install and start it as a service from the runner directory:

    ./svc.sh install
    ./svc.sh start

Only register a runner with repositories and workflows you trust; workflow code will execute on this Mac.

If the Mac runner is unavailable, you can build and upload the Mac ZIP yourself, then dispatch the workflow using that ZIP:

    TAG=v2.1.0
    bash packaging/make-macos-app.sh
    gh release create "$TAG" dist/newphew-macos-universal.zip --draft --title "$TAG" --notes "Mac build uploaded for release workflow"
    gh workflow run release.yml --ref "$TAG" -f tag="$TAG" -f use_uploaded_macos_zip=true

If a draft release for the tag already exists, upload or replace its ZIP with `gh release upload "$TAG" dist/newphew-macos-universal.zip --clobber` instead of `gh release create`. The ZIP must be attached to that draft release before dispatching. Cancel any tag-triggered run that is still queued for the unavailable Mac runner.

Linux build deps: `curl libasound2-dev libx11-dev libxkbcommon-dev libwayland-dev`.
Linux runtime: ALSA (`libasound.so.2`), plus X11 or Wayland.

### Notes
- Runs at 30 FPS while the window is unfocused.
- Windows binary and macOS app are unsigned, so SmartScreen or Gatekeeper may warn on first launch.
- uses a bundled Comic Relief font (SIL Open Font License, see `assets/ComicRelief-OFL.txt`).
