# Packaging

The repository includes a workflow that builds an AppImage and an Arch-format archive on Linux and installer bundles on Windows. Windows CI validates the MSVC builder. Test installation and microphone capture on actual Windows 10 and Windows 11 hosts before release.

## Arch Linux

From the root, `makepkg -p packaging/arch/PKGBUILD` builds the native executable using the installed toolchain and packages its desktop entry and icon. The PKGBUILD builds from this checkout and is suitable for local packaging. An AUR submission would require a published source archive and corresponding source and checksum fields.

After `cargo tauri build --no-bundle`, run `bash packaging/arch/archive.sh` for a Linux binary archive. The unpacked binary uses system WebKitGTK, D-Bus and the system credential service. The AppImage is generated separately by Tauri.

## Windows

Tauri creates `.msi` and NSIS setup `.exe` files under `src-tauri/target/release/bundle`. Code signing and installer publication require release credentials supplied outside Git. The workflow also collects the Windows binary for portability testing with an installed WebView2 runtime.

## Smoke checks

1. Launch the installed app and switch theme and snowfall, then restart and confirm preferences persist.
2. Import a project, search for a known line, and open and save a Markdown file. Change the file externally and verify the editor reports a conflict.
3. Connect a Models-only Console key and send a request with the selected DeepSeek ID. Confirm streaming, cancellation, and saved history.
4. Review a proposed edit and verify cancelling approval preserves the original file.
5. Test microphone permission, recording, transcription, and editable dictation results.
6. Check startup and window behavior with reduced motion enabled. On Linux, exercise both Wayland and X11.
