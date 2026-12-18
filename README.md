# Cookie Clicker TUI

A standalone, pure-Rust **Cookie Clicker v2.053** remake that runs directly inside your terminal — with real game textures, Sixel/Kitty graphics, C418 music & SFX, all 4 minigames, Classic TUI mode, and real save compatibility.

![Cookie Clicker TUI running in the terminal](docs/preview.png)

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
cookie-clicker-tui                  # Start or resume your bakery
cookie-clicker-tui --import-steam   # Import a read-only copy of Steam's save.cki
cookie-clicker-tui --minimal        # Pure-text Classic TUI (great over SSH)
```

## Highlights

- **1:1 v2.053 Engine (`cookie-engine`):** Zero-dependency Rust port of all 20 buildings, 875 upgrades, 643 achievements, 25 milks, 5 seasons, wrinklers, sugar lumps, Krumblor & Santa, Ascension constellation, 15 languages, and wire-compatible save import/export.
- **All 4 Minigames:** Garden, Stock Market, Pantheon, and Grimoire — fully interactive with mouse and keyboard.
- **Two Display Modes:** Full (Original) pixel mode over **Sixel / Kitty** (with automatic half-block fallback) + pure-text **Classic TUI** mode (`F7` anytime).
- **Freely Resizable:** Adapts cleanly to any terminal size, from ultrawide down to tiny single-pane windows.

<details>
<summary>More screenshots (Ascension Constellation &amp; Grimoire)</summary>

![Ascension Constellation](docs/ascension.png)

![Grimoire Minigame](docs/grimoire.png)

</details>

## Quick Controls

Press **`?`** in-game for the full keybinding list.

| Key | Action |
| --- | --- |
| Mouse / `Space` | Click Big Cookie, Golden Cookies, Reindeer, Store, Minigames, Menus |
| `Shift` / `Ctrl` + Click | Buy/sell 100 or 10 · Vault upgrades · Multi-plant/harvest in Garden |
| `1`–`4` | Open Garden · Stock Market · Pantheon · Grimoire |
| `O` / `T` / `I` / `A` | Options · Stats · Info · Legacy / Ascend |
| `F7` / `F6` | Toggle Full ↔ Classic TUI mode · Cycle resolution |
| `S` / `Q` | Save immediately · Save and quit |

## Contributing

This is an open community project — bug reports, PRs, parity fixes, and weird experiments are all welcome! Check out [CONTRIBUTING.md](CONTRIBUTING.md) to get started (includes `--render-preview` for headless screenshots).

## License & Credits

Code is licensed under the [MIT License](LICENSE). Unofficial fan remake of Cookie Clicker (original art, localization & SFX © Orteil / DashNet; soundtrack © C418; Merriweather font under SIL OFL).
