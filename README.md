# FastRaw

A raw photo editor for macOS, Windows and Linux, written in Rust.

It is at an early stage. You can browse a folder of raw files, open one and adjust its exposure,
temperature, tint and contrast. Edits can't be saved or exported yet, and opening another photo
discards them.

Cmd (Ctrl on Windows and Linux) with `+` and `-` zooms the whole UI, with `0` it resets the zoom.

## Run

Install [Rust](https://rustup.rs), then:

```sh
cargo run --release
```

On Linux, install the packages listed in [`ci.yml`](.github/workflows/ci.yml) first.

## Cameras

Raw files are decoded by [rawler](https://github.com/dnglab/dnglab). FastRaw is tested with files from
Canon, Sony, Nikon and Leica (DNG). Nikon's High Efficiency format is not supported.

## Development

See [AGENTS.md](AGENTS.md).

## License

[GPL-3.0-or-later](LICENSE)
