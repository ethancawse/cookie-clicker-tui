# Cookie Clicker TUI

A standalone, pure-Rust **Cookie Clicker v2.053** remake that runs directly inside your terminal — with real game textures, Sixel/Kitty graphics, C418 music & SFX, all 4 minigames, three display modes, and real save compatibility.

![Cookie Clicker TUI launching inside Windows Terminal](docs/demo.gif)

## Install & Play

### Download a prebuilt binary (easiest)

Grab the latest standalone binary for **Windows, macOS, or Linux** from **[Releases](https://github.com/ethancawse/cookie-clicker-tui/releases/latest)** — no Rust or Steam install needed.

### Or build from source

Requires [Rust](https://rustup.rs/):

```sh
git clone https://github.com/ethancawse/cookie-clicker-tui.git
cd cookie-clicker-tui
cargo install --path . --locked
```

*(Or run `.\install.ps1` on Windows / `./install.sh` on macOS & Linux. See [INSTALL.md](INSTALL.md) for platform prerequisites and troubleshooting.)*

Then launch from any terminal:

```sh
cookie-clicker-tui                  # Start or resume your bakery (defaults to Full if supported)
cookie-clicker-tui --import-steam   # Import a read-only copy of Steam's save.cki
cookie-clicker-tui --classic        # Graphical layout with TrueColor half-blocks
cookie-clicker-tui --minimal        # Pure-text TUI layout (great over SSH)
```

## Display Modes

Switch modes live anytime with **`F7`** or **Options → Display** (without closing menus or resetting progress):

| Mode | Flag | Description |
| --- | --- | --- |
| **Full** | `--full` | Real game textures, sprites, and custom fonts over **Sixel / Kitty** (auto-detected; falls back to Classic if unsupported) |
| **Classic** | `--classic` | Graphical layout rendered with TrueColor Unicode half-blocks — works in any TrueColor terminal |
| **Minimal** | `--minimal` | Terminal-cell art, live production meters, and a compact store. No sprites or image protocol required. |

> **macOS note:** Apple's built-in `Terminal.app` does not support Sixel or Kitty graphics, so it automatically falls back to **Classic** half-blocks. For **Full** pixel graphics on macOS, use **Ghostty, Kitty, WezTerm, or iTerm2**.

## Highlights

- **1:1 v2.053 Engine (`cookie-engine`):** Zero-dependency Rust port of all 20 buildings, 875 upgrades, 643 achievements, 25 milks, 5 seasons, wrinklers, sugar lumps, Krumblor & Santa, Ascension constellation, 15 languages, and wire-compatible save import/export.
- **All 4 Minigames:** Garden, Stock Market, Pantheon, and Grimoire — fully interactive with mouse and keyboard.
- **Built-In Updater:** Quietly checks GitHub Releases on startup and offers a one-click in-game update prompt (verifies SHA-256, replaces the binary, and restarts straight back into your saved bakery). Also runnable anytime via `cookie-clicker-tui --update` or disabled with `--no-update-check`.
- **Frame rate:** All modes target 30 FPS. The first Space press redraws immediately; held repeats share animation frames. Pass `--eco` or toggle **Eco mode** in Options to cap rendering at 8 FPS without slowing the game.
- **Switching windows:** Visible windows keep animating without keyboard focus. **Music in background** controls playback separately. Terminals with visibility reports can pause drawing for hidden tabs. On Windows, the game also checks for a minimized or fully covered terminal and estimates tab switches when Windows Terminal stays active. An inactive split pane can look like a hidden tab until you move the pointer over it. Production and autosaves continue either way.
- **Options:** Dimmed or N/A settings are unavailable in the current mode. Use your terminal's fullscreen shortcut (Alt+Enter in Windows Terminal).
- **Freely Resizable:** Adapts cleanly to any terminal size, from ultrawide down to tiny single-pane windows.

<details>
<summary>More screenshots (Full, Minimal, Classic, Ascension &amp; Grimoire)</summary>

**Full (`--full`)**
![Full Sixel Pixel Mode in Windows Terminal](docs/preview.png)

**Minimal (`--minimal`)**
![Minimal TUI Mode in Windows Terminal](docs/minimal.png)

**Classic (`--classic`)**
![Classic Half-Block Mode in Windows Terminal](docs/classic.png)

**Ascension Constellation**
![Ascension Constellation](docs/ascension.png)

**Grimoire Minigame**
![Grimoire Minigame](docs/grimoire.png)

</details>

## Quick Controls

Press **`?`** in-game for the full keybinding list.

| Key | Action |
| --- | --- |
| Mouse / `Space` | Click Big Cookie, Golden Cookies, Reindeer, Store, Minigames, Menus |
| `Shift` / `Ctrl` + Click | Buy/sell 100 or 10 · Vault upgrades · Multi-plant in Garden |
| `Shift+Ctrl` + Click | On a seed, harvest all mature plants of that type |
| `1`–`4` | Open Garden · Stock Market · Pantheon · Grimoire |
| `Tab` / `Shift+Tab` | Move between visible minigame controls · `Enter` activates · `Esc` clears focus |
| `X` / `V` / `Z` | Apply Shift / Ctrl / both to the focused or hovered control |
| `Up` / `Down` | Scroll the active list to reveal more controls |
| `C` / `B` | Switch store detail level / toggle buy and sell |
| `Left` / `Right` | Switch between bakery, production and store below 36 columns |
| `O` / `T` / `I` / `A` | Options · Stats · Info · Legacy / Ascend |
| `F7` | Cycle available display modes (`Minimal` · `Classic` · `Full`) |
| `Ctrl+L` | Force full screen redraw |
| `S` / `Q` | Save immediately · Save and quit |

## Contributing

This is an open community project — bug reports, PRs, parity fixes, and weird experiments are all welcome! Check out [CONTRIBUTING.md](CONTRIBUTING.md) to get started (includes `--render-preview` for headless screenshots).

## License & Credits

Code is licensed under the [MIT License](LICENSE). Unofficial fan remake of Cookie Clicker (original art, localization & SFX © Orteil / DashNet; soundtrack © C418; Merriweather font under SIL OFL).
