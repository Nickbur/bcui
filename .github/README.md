# bcui

A fork of [GPUI](https://github.com/zed-industries/gpui), the Rust UI framework by Zed Industries. It follows GPUI
releases and keeps a short set of patches on top of each one. My desktop apps draw their windows with it:
[Cronch](https://github.com/Nickbur/cronch), [Bitstream](https://github.com/Nickbur/bitstream),
[Pixelforge](https://github.com/Nickbur/pixelforge), [text\ncode](https://github.com/Nickbur/textncode) and
[Anticenter](https://github.com/Nickbur/anticenter).

If you don't need the patches below, use GPUI itself. bcui is a separate project, not made or endorsed by Zed
Industries.

## What it adds to GPUI 0.3.0

| Patch                                                                                   | Platforms             | Where it comes from                                                                  |
| --------------------------------------------------------------------------------------- | --------------------- | ------------------------------------------------------------------------------------ |
| `NativeView` shows a window of another toolkit under GPUI menus                         | Windows               | [Pull request 407](https://github.com/zed-industries/gpui/pull/407) by whydnxx, open |
| `App::on_quit_requested` answers a quit from the Dock or a log out                      | macOS                 | Mine                                                                                 |
| `Application::on_reopen` also runs when the app was hidden or stayed behind another one | macOS                 | Mine                                                                                 |
| `Styled::backdrop_blur` blurs what is painted behind an element                         | macOS, Windows, Linux | [Pull request 999](https://github.com/zed-industries/gpui/pull/999) by eknis, open   |
| `hover` styles stay in step with the pointer when content moves or a key is pressed     | All                   | Mine, like [pull request 1276](https://github.com/zed-industries/gpui/pull/1276)     |

Each patch is one commit with its tests, so it can be dropped when GPUI gets the same thing. [BCUI.md](../BCUI.md) has
the reason for every patch, when it goes away, and how I move to a new GPUI release.

## Using it

The crates keep the names and versions they have in GPUI, because Cargo replaces a dependency only by the same name and
version. An app keeps depending on `gpui` 0.3.0, or on something built on it such as GPUI Kit 1.2.0, and its workspace
`Cargo.toml` points every crate here:

```toml
[patch.crates-io]
gpui = { git = "https://github.com/Nickbur/bcui", tag = "v0.3.0-bcui.2" }
gpui-macros = { git = "https://github.com/Nickbur/bcui", tag = "v0.3.0-bcui.2" }
gpui_platform = { git = "https://github.com/Nickbur/bcui", tag = "v0.3.0-bcui.2" }
```

[BCUI.md](../BCUI.md#connecting-an-app) has the full list of 18 crates. A published tag never moves.

## Documentation

GPUI's own [README](../README.md) and [documentation](https://gpui.rs/docs/) apply here too. The patches are described
in the doc comments of the items they add, and two examples show them:

```sh
cargo run -p gpui --example backdrop_blur --features gpui_platform/runtime_shaders
cargo run -p gpui --example native_view --features gpui_platform/runtime_shaders
```

## License

Apache-2.0, like GPUI: see [LICENSE-APACHE](../LICENSE-APACHE). GPUI is copyright Zed Industries, Inc. and its
contributors. Files changed or added here say so in their first line.
