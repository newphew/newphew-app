# Newphew

A tiny single-window app that does the do

| Input | What it does |
|---|---|
| `Space` / `Enter` / left click | SMACK NEPHEW |
| `C` | Add one falling, randomly coloured circle |
| `Shift` + `C` | Add nine falling, randomly coloured circles |
| `R` | Add one tiny light (a full-brightness random colour) |
| `Shift` + `R` | Add nine tiny lights (up to 32 alive at once) |
| Drag a circle | Pick it up and throw it |
| `F` | Toggle FPS, frametime, movement count, system info, and render size |
| `P` | Clear all circles and lights |
| `Escape` | Pause and open the menu |
| `M` | Show or hide the on-screen controls bar |
| Touch | Tap to smack, drag to throw; the controls bar has the buttons (Android Back = `Escape`) |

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

| Android | `newphew-android-arm64.apk` | `bash packaging/make-android-apk.sh` (see below) |
| iOS | `newphew-ios-arm64.ipa` (unsigned) | `bash packaging/make-ios-ipa.sh` on a Mac with Xcode (see below) |

Linux build deps: `curl libasound2-dev libx11-dev libxkbcommon-dev libwayland-dev`.
Linux runtime: ALSA (`libasound.so.2`), plus X11 or Wayland.

### Android (sideloaded APK)

One-time setup: install the Android SDK (build-tools + a platform), the NDK, a JDK, then
`rustup target add aarch64-linux-android`. Set `ANDROID_HOME` if the SDK isn't in
`~/Android/Sdk` (or `~/Library/Android/sdk` on macOS), then:

    bash packaging/make-android-apk.sh
    adb install -r newphew-android-arm64.apk

The first run creates a signing key in `~/.config/newphew/` (with its password beside it).
**Keep that key**: Android only installs an update over an existing copy if it is signed
with the same key. Use `NEWPHEW_ABIS="arm64-v8a x86_64"` for an APK that also runs on an
emulator. The app is a pure-native `NativeActivity` (no Java), min Android 7.

### iOS (sideloaded IPA)

One-time setup on a Mac: install Xcode (the iPhoneOS SDK is needed, the command line tools
alone are not enough) and Rust. Then:

    bash packaging/make-ios-ipa.sh

This writes `dist-ios/newphew-ios-arm64.ipa` (iOS 14+, override with `NEWPHEW_MIN_IOS`). The IPA is
**unsigned on purpose**: install it with AltStore, Sideloadly or TrollStore, which sign it with your
own Apple ID. The touch controls are the same as on Android (the controls bar has the buttons).
The render-scale setting is stored in the app's `Documents` folder.

### HDR

On displays with HDR headroom the scene is presented as extended-range HDR (a 16-bit float
surface in linear extended sRGB, where 1.0 is SDR white). Lights then get a real punch: direct
light and glow are brighter, shadows deeper, and the light bodies are drawn several times
brighter than white, with a smooth highlight roll-off up to what the screen can show. Everything
up to SDR white, including the menu, looks the same as in SDR.

- **iPhone / iPad**: on by default when the screen has EDR headroom (iOS 16+). The headroom is
  re-read twice a second, since it follows screen brightness.
- **macOS**: on by default on an XDR / HDR display; otherwise SDR.
- **Windows / Linux**: untested, so opt in with `NEWPHEW_HDR=1`.
- `NEWPHEW_NO_HDR=1` forces SDR everywhere. On a desktop, `F` shows `(HDR 3.2x)` after the GPU
  name when HDR is active (the number is the headroom in use). The FPS panel has no touch
  shortcut, so on iOS HDR is checked by eye.

### Notes
- Runs at 30 FPS while the window is unfocused.
- Keeps the window square while resizing.
- The pause menu and FPS panel are drawn at native resolution on top of the scene, so the render scale never affects them; the menu scales with the window size.
- Uses logical window sizing and renders at the display's physical resolution for sharp high-DPI output.
- Windows binary and macOS app are unsigned, so SmartScreen or Gatekeeper may warn on first launch.
- uses a bundled Comic Relief font (SIL Open Font License, see `assets/ComicRelief-OFL.txt`).
