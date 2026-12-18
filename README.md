# Cookie Clicker TUI

A zero-dependency Node.js terminal frontend for the local Steam game. It loads the engine, language files, minigames, images and audio in place. Use Node.js 18 or newer in a TrueColor terminal. At least 120 columns by 36 rows leaves room for the store and minigames. The compact layout is tested at 80 by 24.

```powershell
Set-Location C:\Users\ethan\cookie-clicker-tui
npm start
```

Close an older instance with **Q** before starting another one on the same save.

## High resolution

**High is the default.** The app asks the terminal about Sixel support and cell dimensions. At 10 by 20 pixels per cell the renderer samples 200 pixels in the space previously used for two color blocks. Each image strip can use up to 256 colors. The app leaves font size, window geometry and terminal settings alone.

In High mode, [floating rewards](previews/reward.png), store labels and building controls blend directly into the artwork. On Windows, the renderer uses installed Consolas regular, bold and italic faces for graphics. Ordinary text uses the terminal font. [Moving sprites](previews/reindeer-text.png) preserve the text underneath their transparent areas. Low mode needs one solid background per character. In High, a missing glyph falls back to native text in just its own cell or pair of cells.

Building rows keep the scenery clear. Hover over a building for its count and share of production. Hover over [an upgrade](previews/upgrade-tip.png) or [an achievement](previews/achievement-tip.png) for its details. Use **[** and **]** to scroll a long tooltip.

Press **Ctrl+L** to clear and redraw the entire screen if the display gets scrambled. Press **F6** to switch resolution or click **Options > Display > Resolution**. This stores your preference in `~/.cookie-clicker-tui/storage.json`. Low uses TrueColor half-blocks and sends much less data. High automatically uses blocks if the terminal does not report support or the viewport exceeds 12 million pixels.

[Compare High and Low](previews/comparison.png) · [Full high-resolution screen](previews/steam.png) · [Full low-resolution screen](previews/blocks.png)

If a known Sixel-capable terminal suppresses the capability reply, try `npm start -- --high-res`. A missing cell-size reply uses 10 by 20. Use `npm start -- --low-res` if graphics are misaligned or drawing is slow. Both flags override the initial preference for that launch.

## Menus

In [Options](previews/options.png), click a section or use **Tab** and **Shift+Tab** to jump between sections. Hover over a setting for its description. Click or drag a volume slider, use the wheel in 5% steps or use the buttons in 10% steps. Enable **Confirm quit** to get a prompt on **Q**. Ctrl+C still exits directly.

[Stats](previews/stats.png) includes general figures and two collections. On narrow screens, the Achievements tab is called Awards. In Info, use About, Updates and Oldest to navigate the installed release notes. Press **F1** to open Help and use the wheel or Page Up and Page Down to scroll.

## Saves

The default TUI bakery is `~/.cookie-clicker-tui/save.txt`. **Steam's `save.cki` is read-only.** Importing a save loads its contents into the active TUI profile. That profile can be overwritten by a successful import, autosave or exit. To preserve your default TUI bakery, use a separate path.

```powershell
npm start -- --import-steam --save "$HOME\.cookie-clicker-tui\steam-copy.txt"
```

On later launches of the copy use just `--save` and the same path. `--fresh` skips the initial save load. Choose a separate `--save` with it if you want to preserve the previous bakery.

| Switch | Effect |
| --- | --- |
| `--game-dir <path>` | Select the installed game directory or `resources/app/src` |
| `--save <path>` | Use a separate TUI profile |
| `--import-save <path>` | Read a .txt or .cki file into that profile |
| `--import-steam` | Read the detected Steam save into that profile |
| `--fresh` | Start without loading a previous TUI save |
| `--lang <code>` | Select the engine language, such as EN or FR |
| `--high-res` / `--low-res` | Force Sixel or start with blocks |
| `--no-audio` | Disable sound effects and music |
| `--help` | Print launch options |

## Controls

| Input | Action |
| --- | --- |
| Left click, hover, wheel | Activate, inspect a tooltip, scroll panels |
| Space or Enter | Click the big cookie or confirm a prompt |
| Shift + click | Store x100, vault an upgrade, multi-plant, or solo a stock |
| Ctrl + click | Store x10 or harvest mature plants of a species |
| Ctrl + Shift + click | Harvest mature plants of a selected seed or use Harvest All to keep young and immortal plants |
| Hover and press X, V or Z | Apply Shift, Ctrl, or both when the terminal captures modified clicks |
| Right click | Sell one building or remove a spirit |
| Drag | Move a spirit or pan the ascension map |
| [ and ] | Scroll a long tooltip up or down |
| 1, 2, 3, 4 | Garden, Stock Market, Pantheon, Grimoire |
| O, T, I, A | Options, Stats, Info, Legacy |
| Tab, Shift + Tab | Cycle prompt focus, Options sections or Stats tabs. Tab also switches ascension views |
| Arrows, Page Up, Page Down | Scroll the active panel or move around ascension |
| Mouse wheel or +/- on the map | Zoom the ascension map |
| B, C, M | Toggle Buy/Sell, compact store or SFX mute |
| N, G, U | Rename bakery, pop a shimmer or harvest a sugar lump |
| E, Ctrl + O | Export or import a save code |
| S or Ctrl + S | Save |
| F6, Ctrl + L, F1 | Toggle resolution, redraw the screen or view help |
| Esc | Cancel, close a menu or skip the ascension animation |
| Q or Ctrl + C | Save and quit during normal play |

The Windows worker uses PowerShell and MediaPlayer for sound effects and music. macOS has an `afplay` effects path. Other platforms can run silently.

## Verification

- `npm test` runs engine, save, input, gameplay and rendering regressions. The Steam import check uses the detected late-game profile when present. Persistence tests use temporary files.
- `npm run preview` writes local PNGs under `previews/`. This optional Windows helper requires Python with Pillow, Consolas and the late-game Steam save. It decodes the Sixel output before compositing text. Preview images can contain your bakery name and stats.
- `npm run benchmark -- 40` measures each renderer for 40 seconds with the engine running and terminal writes disabled.

See [the audit](AUDIT.md) for priorities, coverage and remaining limitations.
