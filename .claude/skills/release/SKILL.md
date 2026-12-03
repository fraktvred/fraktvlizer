---
name: release
description: How Fraktvlizer releases are built and cut (CI workflow, version bump, pinned ffmpeg and AppImage tools) and how the app icon files were made. Use only when the user asks for a release, when changing .github/workflows/build.yml or the bundled ffmpeg, or when remaking the app icon.
---

# Releases

`.github/workflows/build.yml` builds macOS (arm64), Windows x64 and Linux x64 on a pushed `v*` tag and makes a GitHub Release (manual runs build artifacts only). Only when the user asks for a release. To release: bump `version` in root `Cargo.toml` `[workspace.package]`, build so `Cargo.lock` follows (CI uses `--locked`), commit, push, tag `v<version>`. ffmpeg is pinned by URL + SHA-256 in the workflow (Martin Riedl for macOS, BtbN month-end builds for Windows/Linux, never a daily); update all entries and `FFMPEG_VERSION` together. No signing or notarisation. Linux also gets an AppImage (same files, ffmpeg in `usr/bin` beside the app); appimagetool and the type2 runtime are pinned by URL + SHA-256 the same way. The bundling workflow first ran green on CI for v0.4.0 (2026-11-15).

## The app icon

The app icon is one file per system (user, 2026-11-23; `start.rs` `ICON`): `crates/ui/icon.png` fills the square, for the window on Linux and the AppImage; `crates/ui/icon-windows.png` is that picture cut to a squircle (superellipse n = 5, 2% margin, see-through corners; user, 2026-11-25, shaped like the Orca app's icon), for the window on Windows; `crates/ui/icon-macos.png` sits in Apple's template (an 824 px rounded square in 1024, with a shadow), for the Dock. Both 512 px RGBA, the user's pick: a glowing Russo One "F" over the Blob generator in a violet gradient map. It was composed in a throwaway "Icon Lab" page from engine renders (its 768 px Blob JPEG; both files from the Lab's own drawing code, `square` and `mac` shapes, 1024 drawn and halved); the settings, should it need remaking (user, 2026-11-24): Blob rendered square at its defaults (Kick 0, beat 8.02), zoom 4, X +0.11 and Y +0.10 of the picture's 35%, turned −163°, map #07040f / #470ff4 / #e4dcff, contrast 2.41, brightness +0.41, vignette 0.42, F at 0.49 of the height in #fbffff with glow 0.45, rim light 0.47 (macOS only).
