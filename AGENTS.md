# FastRaw

A raw photo editor for macOS, Windows and Linux, built with Rust,
[GPUI Kit](https://gpui-kit.com) on top of Zed's GPUI, and
[rawler](https://github.com/dnglab/dnglab) for decoding.

## Layout

- `src/main.rs` starts the app and opens the window. Nothing else belongs here.
- `src/app/` holds the features together:
  - `shell.rs` is the window's content: the sidebar, the `Screen` enum and the chosen screen.
  - `menu.rs` is the app's menu and its keyboard shortcuts.
  - `debug_menu.rs` is the Debug menu. Release builds contain it only with the `performance` feature.
- `src/features/` has a module for each screen, and a folder once it gets too long for one file:
  - `browser/` shows the raw photos of a folder as thumbnails. `mod.rs` is the screen, `grid.rs` its
    state while a folder is open, `layout.rs` the sizes of the tiles, `thumbnail.rs` loads the images,
    `tile.rs` draws one photo, `search.rs` finds the photos and `selection.rs` holds which ones are
    selected and how clicks and arrow keys change that.
  - `editor.rs` opens a raw photo, shows it and edits it.
  - `settings.rs` is the settings screen.
  - `performance/` is the window that shows how fast the app is, only with the `performance` feature.
    `mod.rs` is the window, `history.rs` holds its samples and `process.rs` reads CPU, memory and GPU.
- `src/core/` works with photos and files and never imports `gpui_kit`:
  - `raw.rs` loads a raw file into a `Photo`, linear pixels without any look applied. It also loads
    the preview that the camera embedded.
  - `develop.rs` applies the edits and the standard look to a `Photo`, and converts it to the pixels
    on screen.
  - `size.rs` fits a photo into the space there is for it.
  - `timing.rs` measures how long the slow steps take. Wrap a new one in `timed` where a feature
    calls it.
  - `folder.rs` lists the raw photos and subfolders of a folder.
  - `sample_tests.rs` runs real raw files through `raw.rs` and `develop.rs`.
- `src/ui/` is what several features share:
  - `status.rs` is what a screen shows while it is empty, loading or failed.
  - `path_prompt.rs` asks for a file or folder with the system's dialog.
  - `zoom.rs` scales the whole UI with Cmd or Ctrl and `+`, `-` or `0`.

Imports go one way: `app` uses `features`, and these use `ui` and `core`, which don't know each other.
Features never import each other. They emit events that the shell connects, like `OpenPhoto`. Code that
only one feature uses stays with it, and moves to `ui` or `core` when a second one needs it.

A photo stays in linear ProPhoto RGB until the last step of `develop`, which converts it to 8-bit
sRGB. Only a preview of the size on screen is developed and handed to GPUI, never the whole photo:
GPUI uploads images on the main thread.

A new screen is a variant of `Screen` plus a module in `src/features/`.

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

On macOS, Debug > Open demo in the menu bar opens the same files in a debug build.

## Look at your change

The `driver` feature reads commands from standard input, clicks and types in the real window
without taking over the pointer, and quits when the input ends:

```sh
printf 'click role:tree-item label:Settings\nscreenshot /tmp/settings.png\n' \
  | GPUI_KIT_DRIVER=stdin cargo run --features driver
```

`find <selector>` lists matching elements and `appearance dark` switches the theme. All commands
are at <https://gpui-kit.com/docs/driver.md>. Never publish a build with this feature.

The driver can't use the system's file dialog. To look at an open photo, make `choose_file` in a
copy of the repository open a file from `samples/raw` directly. `choose_folder` does the same for
the browse screen.

## Measure performance

```sh
cargo run --release --features performance
```

Debug > Performance opens a window with the frame times, CPU, memory and GPU of the last two minutes,
and how long loading and developing took. Debug builds have it too with this feature, but they run
our code at `opt-level = 1`, so compare only release builds. Click back into the main window before
you measure, because GPUI may draw windows without focus less often. Never publish a build with this
feature.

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
- **rawler has no stable API.** It is pinned to a commit, so read the source of that commit under
  `~/.cargo/git/checkouts/dnglab-*`, not docs.rs. After moving the pin, run the sample tests.
- **rawler can panic on damaged files.** Decode only through `raw::load` and `raw::load_preview`,
  which turn a panic into an error.
- **The license is GPL-3.0-or-later.** Don't copy code from AGPL projects such as RapidRAW.
- **Colors come from `cx.theme()`**, so both themes keep working.
- **Sizes are in `rem`**, for example `gap_4` or `w(rems(8.))`, so they follow the zoom. Multiply
  sizes that have to be in points by `zoom::factor`.
- **Every interactive element has a stable id and an accessible label.** Icon-only buttons need
  `accessibility_label`. Ids in lists come from the item, never from its index.
- **Never block the main thread.** Slow work goes through `cx.background_spawn`.
- **Every UI change has a test** that clicks or types through `TestWindowExt`, and a driver
  screenshot in both themes. Tests sit in `#[cfg(test)] mod tests` at the bottom of the file. Only
  when a feature is a folder, the tests that drive its window go to its `tests.rs`.
- **Keep one crate** until there is a reason to split it.
- **A new feature gets its own branch**, named `#<issue>-<short-description>`, for example
  `#16-ui-scale-settings`. Quote it in the shell, where `#` starts a comment:
  `git switch -c '#16-ui-scale-settings'`.
- **Nothing on GitHub names Claude.** No `Co-Authored-By` line and no "Generated with Claude
  Code" line, in commits, pull requests, issues or comments.

## Package

```sh
cargo packager --release --formats dmg       # on macOS
cargo packager --release --formats nsis      # on Windows
cargo packager --release --formats appimage  # on Linux
```

Installers land in `dist/`, unsigned. Each one has to be built on its own system.
