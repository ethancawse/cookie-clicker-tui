# Contributing to Cookie Clicker TUI

Contributions, bug fixes, visual polish, parity improvements, terminal compatibility fixes, and wild experiments are all super welcome!

## Quick Dev Setup

You only need Rust (stable) installed:

```sh
git clone https://github.com/ethancawse/cookie-clicker-tui.git
cd cookie-clicker-tui
cargo run --release --locked
```

> **Linux note:** Native audio via `rodio` needs ALSA headers at build time:
> `sudo apt install pkg-config libasound2-dev` (Debian/Ubuntu) or `sudo dnf install pkgconf-pkg-config alsa-lib-devel` (Fedora).

## Project Layout

- [`engine/`](engine/src/lib.rs) — Standalone, zero-dependency (`std`-only) Rust port of the Cookie Clicker v2.053 simulation (`cookie-engine`): buildings, upgrades, achievements, buffs, shimmers, wrinklers, sugar lumps, dragon/santa, save import/export, bit-exact ARC4 `Math.seedrandom`, localization parser, and all 4 minigames.
- [`rust/`](rust/lib.rs) — Incremental CPU pixel compositor and Sixel / Kitty / TrueColor terminal output backend (`cookie_terminal`).
- [`src/`](src/main.rs) — TUI application loop, input parser, panels, minigame UIs, overlays, TrueType font rasterizer, native audio, and embedded asset loader (`cookie-clicker-tui`).
- [`tests/`](tests/render.rs) — Terminal renderer integration tests.

## Running Tests & Visual Previews

Before opening a pull request, run both test suites:

```sh
cargo test --locked --release
cargo test --manifest-path engine/Cargo.toml --release
```

Working on visuals or layout? You can render headless PNG screenshots of every screen (buildings, store, options, stats, info, ascension, and all 4 minigames) without even opening a terminal session:

```sh
cargo run --release --locked -- --render-preview previews
```

To test against a save file without risking it, pass `--import-save <path>` or `--import-steam` — both are strictly read-only.

## Guidelines

- **Real Cookie Clicker parity in Full mode:** Match Cookie Clicker v2.053 mechanics, save format, textures, and CSS layout as closely as possible.
- **Keep Classic TUI (`F7` / `--minimal`) working:** Any new UI feature should stay usable in pure-text minimal mode too.
- **Keep the window freely resizable:** No hardcoded minimum-size lockouts — every panel, minigame, and modal should degrade cleanly even in tiny terminal windows.
- **Never write to Steam's `save.cki`:** Steam imports must remain strictly read-only.
- **Keep `engine/` dependency-free:** `cookie-engine` uses pure Rust `std` with zero external crates.

## Opening a Pull Request

1. Fork the repo and create a branch from `main`.
2. Make your changes and add/update tests if you're fixing a bug or adding behavior.
3. Verify `cargo test --locked --release` and `cargo test --manifest-path engine/Cargo.toml --release` pass with zero warnings.
4. Open a PR describing what you changed — screenshots (from your terminal or `--render-preview`) are always appreciated for visual changes!

Have fun and happy baking!
