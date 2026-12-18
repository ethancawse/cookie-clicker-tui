# Cookie Clicker TUI

A standalone, pure-Rust **Cookie Clicker v2.053** remake that runs directly inside your terminal — complete with pixel-accurate Sixel / Kitty graphics, embedded `Merriweather-Black` typography, real game textures, C418 music & SFX, all 4 minigames, real save compatibility, and a pure-text Classic TUI mode.

Zero Node.js, zero Electron, and no Steam installation required to play.

**[Installation Guide](INSTALL.md)** · [Quick Start](#quick-start) · [Display Modes](#display-modes) · [Features](#features) · [Controls](#controls) · [Saves](#saves) · [Contributing](#contributing)

## Quick Start

### 1. Clone & Install (one command)

```sh
git clone https://github.com/ethancawse/cookie-clicker-tui.git
cd cookie-clicker-tui
```

- **Windows (PowerShell):**
  ```powershell
  .\install.ps1
  ```
- **macOS / Linux:**
  ```sh
  ./install.sh
  ```
- **Or directly via Cargo on any OS:**
  ```sh
  cargo install --path . --locked
  ```

### 2. Launch

```sh
cookie-clicker-tui
```

To run directly from source without installing, use `cargo run --release --locked`. For remote SSH or low-power terminals, try `cookie-clicker-tui --minimal --eco --no-audio`.

## Display Modes

- **Full (Original) Mode** *(default)* — Renders Cookie Clicker's actual textures, wood divider beams, `panelMenu3` header planks, `upgradeFrame` crates, 9-slice `frameBorder` tooltips/prompts, `Merriweather-Black` typography, animated orbiting cursors, rotated wrinklers, scrolling milk waves, golden sparkles, floating click numbers & popping cookie sprites, and the full starfield Ascension constellation directly inside your terminal via **Sixel** or **Kitty** graphics (with automatic TrueColor half-block fallback).
- **Classic TUI (Minimal) Mode** — Pure terminal text with single-line borders, a clickable `[ Bake cookie ]` panel, and named lists. Works over any TrueColor terminal or SSH session with zero image protocol required.

Press **`F7`** or use **Options → Display** at any time to toggle between Full and Classic TUI modes without leaving your bakery. Press **`F6`** to toggle Full mode resolution.

### Fully Resizable Window

Just like the original game, the terminal can be resized freely to any window dimensions:
- **Standard / Wide (`>= 68` cols):** Full 3-column layout (Bakery · Empire/Menus/Minigames · Store).
- **Compact (`36–67` cols):** Proportional 3-column layout keeping all three panes live simultaneously.
- **Ultra-narrow (`< 36` cols):** Automatic 1-row `[Cookie | Empire | Store]` pane switcher so the entire game stays playable even in tiny windows (and shrinking vertically with milk active lets you earn **Cookie-dunker**!).

## Features

- **Full v2.053 Engine (`cookie-engine`):** All 20 buildings (`Cursor` → `You`), 875 upgrades, 643 achievements (including Shadow achievements, `Cookie-dunker`, `Tiny cookie`, `Olden days`, `Uncanny clicker`, `God complex`), 27 buff types, 25 milk flavors, 18 tiers, 5 seasons, Grandmapocalypse stages & wrinklers (including Shiny & `Eye of the wrinkler`), Sugar Lumps (with offline catch-up & lump confirmation prompts), Krumblor the Cookie Dragon (all 28 levels & 22 auras including `Dragon Orbs`), Santa (all 15 stages), Fortunes, Gift wrapping/redeeming, You clone customizer, and Open Sesame dev tools.
- **All 4 Minigames:**
  - **Garden:** 34 plants, 5 soils, 6×6 tilled soil plot, mutations, weeds, freeze, harvest all, lump tick boost, and sugar hornet sacrifice.
  - **Stock Market:** 18 goods with icons, live Dough Jones chart (Bars/Line & Light/Dark modes), brokers, 6 office tiers, and 3 bank loans.
  - **Pantheon:** 11 spirits, Diamond / Ruby / Jade sockets, drag-and-drop or click slotting, and 16h / 4h / 1h worship swap refill timers.
  - **Grimoire:** 9 spells on arcane spell cards, shimmering magic bar with regen tooltip, seeded ARC4 backfire RNG, and lump magic refill.
- **Ascension & Prestige:** Interactive pan/zoom celestial constellation (`starbg`, counter-rotating `heavenRing` nebula, circular `ascendSlot` rings, `ascendBox` & `ascendInfo` HUD), Heavenly Upgrade list view, Permanent Upgrade Slots I–V, Born Again challenge mode, and Reincarnation.
- **15 Languages & Native Audio:** Pure-Rust localization loader for all 15 Cookie Clicker language files plus embedded SFX & C418 soundtrack via `rodio` (with Jukebox).
- **Wire-Compatible v2.053 Saves:** Import/export standard Cookie Clicker save strings or load a **read-only copy** of Steam's `save.cki`.

## Common Launch Options

Run `cookie-clicker-tui --help` for the complete flag reference:

| Flag | Description |
| --- | --- |
| *(none)* | Launch and resume `~/.cookie-clicker-tui/save.txt` |
| `--import-steam` | Import a **read-only copy** of your Steam `save.cki` on startup |
| `--import-save <path>` | Import a Cookie Clicker `.txt` or `.cki` save file |
| `--save <path>` | Use a custom TUI save file path |
| `--fresh` | Start a new bakery without loading the existing TUI save |
| `--minimal` / `--full` | Override the saved display mode for this launch |
| `--low-res` / `--high-res` | Use TrueColor half-blocks or Sixel/Kitty pixels in Full mode (default: auto-detect) |
| `--eco` | Render at 8 FPS while keeping simulation at 30 FPS |
| `--no-audio` | Disable sound effects and C418 music |
| `--lang <code>` | Launch in any of 15 languages (`EN`, `FR`, `DE`, `ES`, `JA`, `ZH-CN`, …) |
| `--render-preview <dir>` | Headlessly render PNG screenshots of every screen for visual testing |

## Controls

Press **`?`** or **`F1`** anytime for the in-game Controls overlay. If your terminal intercepts modified clicks, hover and press **`X`** (Shift), **`V`** (Ctrl), or **`Z`** (Shift+Ctrl).

| Input | Action |
| --- | --- |
| Left click / hover / wheel | Click Big Cookie, Golden/Wrath Cookies, Reindeer, Wrinklers, Store, Menus, Minigames; hover for tooltips; scroll lists |
| `Space` / `Enter` | Click Big Cookie / confirm focused prompt button |
| `Shift` / `Ctrl` + Click | Buy or sell 100 / 10 · Vault upgrades · Multi-plant / harvest species in Garden |
| Right click | Quick-sell building (supports Shift/Ctrl bulk) · Unslot Pantheon spirit |
| Drag | Drag Pantheon spirits to sockets · Pan Ascension constellation · Drag volume sliders |
| `1` / `2` / `3` / `4` | Toggle Garden / Stock Market / Pantheon / Grimoire (when Lv.1+) |
| `O` / `T` / `I` / `A` | Options · Stats · Info · Legacy / Ascend |
| `B` / `C` / `M` | Toggle Buy/Sell · Toggle compact Store · Mute SFX |
| `N` / `G` / `U` | Rename bakery · Click active Golden Cookie / Reindeer · Harvest Sugar Lump |
| `S` / `Ctrl+S` | Save immediately (autosaves every 60s) |
| `E` / `Ctrl+O` | Export / Import save code |
| `[` / `]` | Scroll long tooltips |
| `F7` | Switch between Full (Original) and Classic TUI (Minimal) modes |
| `F6` / `Ctrl+L` | Cycle Full resolution · Force full redraw |
| `Q` / `Ctrl+C` | Save and quit |

## Saves

- Default TUI save: `~/.cookie-clicker-tui/save.txt`
- Preferences (display mode, resolution, language): `~/.cookie-clicker-tui/storage.json`
- Steam imports are strictly **read-only** — autosaves and quits write only to the TUI save path and never touch Steam's `save.cki`.
- Atomic temp-file + rename writes prevent save corruption; invalid/damaged profiles halt startup before autosave so you never lose progress.

## Architecture & Testing

- [`engine/`](engine/src/lib.rs) — Zero-dependency (`std`-only) hand-ported Cookie Clicker v2.053 simulation engine (`cookie-engine`), including bit-exact David Bau ARC4 `Math.seedrandom`.
- [`rust/`](rust/lib.rs) — Incremental CPU pixel compositor + Sixel / Kitty / TrueColor terminal renderer (`cookie_terminal`).
- [`src/`](src/main.rs) — Standalone TUI application, panels, minigames, TrueType font rasterizer, overlays, input parser, native `rodio` audio, and embedded asset loader (`cookie-clicker-tui`).
- [`build.rs`](build.rs) — Embeds all game assets from `assets/{img,font,loc,snd,music}` into the standalone binary at compile time.

Run the entire pure-Rust test suite (47 unit & integration tests across both crates):

```sh
cargo test --release --locked
cargo test --manifest-path engine/Cargo.toml --release
```

## Contributing

This is an open community project — pull requests, bug reports, visual tweaks, terminal compatibility fixes, and fun experiments are all welcome!

See **[CONTRIBUTING.md](CONTRIBUTING.md)** for dev setup, headless PNG preview rendering (`--render-preview`), and PR guidelines, or jump straight into opening an [issue](https://github.com/ethancawse/cookie-clicker-tui/issues) or [pull request](https://github.com/ethancawse/cookie-clicker-tui/pulls).

## License & Credits

- Code is licensed under the **[MIT License](LICENSE)**.
- Unofficial fan remake of **Cookie Clicker** (artwork, localization, SFX, and game design © Orteil / DashNet; soundtrack © C418; Merriweather font under SIL OFL). Check asset permissions before redistributing compiled binaries containing third-party game art or audio.
