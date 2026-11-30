# Pick Default App

Pick an app, check the file types (MIME types) it handles, click Set default. Linux, per the [FreeDesktop MIME Applications spec](https://specifications.freedesktop.org/mime-apps-spec/mime-apps-latest.html). Writes `~/.config/mimeapps.list`, or the desktop-specific user file (e.g. `gnome-mimeapps.list`) that already sets the type.

## Features

- Search apps, filter by category chips
- Check any of an app's file types and set it as default for all at once
- Writes only the keys you change; the rest of `mimeapps.list` is untouched
- GNOME or KDE layout, chosen from the running desktop

## Build

Built with [GPUI](https://gpui.rs) and [gpui-linux-look-and-feel](https://github.com/ARKye03/gpui-linux-look-and-feel). Needs Rust >= 1.95.

- The crate repo is private: `cargo` needs GitHub access (SSH agent or `git config` credentials; set `CARGO_NET_GIT_FETCH_WITH_CLI=true` if the built-in git fails).
- Runtime libraries: Vulkan loader, Wayland, libxkbcommon, libX11, libxcb, fontconfig, freetype.

```bash
cargo build --release
./target/release/pick_def_app
```

## Nix

```bash
nix develop   # dev shell with the runtime libraries
nix build     # needs credentials for the private crate
```

`cargoLock.outputHashes` in `flake.nix` holds `fakeHash` placeholders: run `nix build` once and paste the reported hash.

## Dependencies

- `gpui-linux-look-and-feel` (GPUI, gpui-component, native theme)
- `freedesktop-desktop-entry`
- `fuzzy-matcher`

## License

MIT, see [LICENSE](LICENSE).
