# FastRaw

A desktop app for macOS, Windows and Linux, built with Rust and
[GPUI Kit](https://gpui-kit.com) on top of Zed's GPUI.

## Layout

- `src/main.rs` starts the app and opens the window. Nothing else belongs here.
- `src/shell.rs` is the window's content: the sidebar, the `Screen` enum and the chosen screen.
- `src/editor.rs` is the editor screen: it opens a raw photo, shows it and edits it.
- `src/settings.rs` is the settings screen.
- `src/raw.rs` loads a raw file into a `Photo`, linear pixels without any look applied.
- `src/develop.rs` applies the edits and the standard look to a `Photo`, and converts it to the
  pixels on screen.
- `src/sample_tests.rs` runs real raw files through both.

A new screen is a variant of `Screen` plus a module of its own.

## Commands

```sh
cargo run
cargo fmt
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

Real raw files are tested separately, because they are 209 MB to download:

```sh
samples/fetch.sh                      # once
cargo test --locked -- --ignored
```

This compares each sample with its image in `samples/reference`. After an intended change of the
look, run the test with `UPDATE_REFERENCES=1` and check the new images before you commit them.

## Look at your change

The `driver` feature reads commands from standard input, clicks and types in the real window
without taking over the pointer, and quits when the input ends:

```sh
printf 'click role:tree-item label:Settings\nscreenshot /tmp/settings.png\n' \
  | GPUI_KIT_DRIVER=stdin cargo run --features driver
```

`find <selector>` lists matching elements and `appearance dark` switches the theme. All commands
are at <https://gpui-kit.com/docs/driver.md>. Never publish a build with this feature.

## Hot reload

```sh
dx serve --hot-patch --features hot-reload
```

Saving a file patches the running app in about a second and keeps its state. A changed struct needs a
restart, `r` in the dx console.

- Never combine it with the `driver` feature: the first patch crashes the app, because the driver's
  element tracking lives in a thread-local that patched code can't see.
- macOS doesn't redraw a fully covered window, so keep it visible.
- The `dx` version has to match `subsecond` in `Cargo.lock`, currently 0.7.10. Without `openssl@3`
  from Homebrew, install it with `OPENSSL_DIR=$(brew --prefix openssl@4) OPENSSL_STATIC=1
  cargo install dioxus-cli --version 0.7.10 --locked`.

## Rules

- **Never guess an API.** Read the source under `~/.cargo/registry/src/*/gpui-component-*` or the
  docs at `https://gpui-kit.com/component/<name>.md`.
- **Use the kit's components** before building one. `gpui-kit` is the only UI dependency and
  re-exports GPUI, so never add `gpui` itself. Ask before adding any dependency.
- **Keep logic out of the UI.** Code that needs no `cx` goes into a module that doesn't import
  `gpui_kit`, with ordinary unit tests.
- **Don't store what can be derived.** A view holds state only when nothing else already does.
- **Colors come from `cx.theme()`**, so both themes keep working.
- **Every interactive element has a stable id and an accessible label.** Icon-only buttons need
  `accessibility_label`. Ids in lists come from the item, never from its index.
- **Never block the main thread.** Slow work goes through `cx.background_spawn`.
- **Every UI change has a test** that clicks or types through `TestWindowExt`, and a driver
  screenshot in both themes. Tests sit in `#[cfg(test)] mod tests` at the bottom of the file.
- **Keep one crate** until there is a reason to split it.

## Package

```sh
cargo packager --release --formats dmg       # on macOS
cargo packager --release --formats nsis      # on Windows
cargo packager --release --formats appimage  # on Linux
```

Installers land in `dist/`, unsigned. Each one has to be built on its own system.
