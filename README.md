# Pick Default App

Pick which application opens each file type on Linux. Choose an app, check the file types (MIME types) you want it to handle, and click **Set default**. The current default for every type shows next to it, so you see what changes before you apply.

It edits the user-level [MIME applications](https://specifications.freedesktop.org/mime-apps-spec/mime-apps-latest.html) config. Defaults go to `~/.config/mimeapps.list`, or to the desktop-specific user file (for example `gnome-mimeapps.list`) when that file already sets the type, so your choice isn't overridden. Only the keys you change are written; every other line of the file stays as it was.

## Features

- Fuzzy search over installed apps, and category checkboxes (audio, image, text, …) to narrow the list
- Set one app as the default for several file types in one click
- Follows your system: light or dark, and a GNOME-style or KDE-style window depending on the desktop

## Build

The UI uses [GPUI](https://gpui.rs) with [gpui-linux-look-and-feel](https://github.com/ARKye03/gpui-linux-look-and-feel), which needs Rust 1.95 or newer. That crate's repository is private, so `cargo` needs GitHub access (an SSH agent or git credentials; set `CARGO_NET_GIT_FETCH_WITH_CLI=true` if the built-in git client fails).

At runtime you need the Vulkan loader, Wayland, libxkbcommon, libX11, libxcb, fontconfig and freetype.

```bash
cargo build --release
./target/release/pick_def_app
```

## License

MIT, see [LICENSE](LICENSE).
