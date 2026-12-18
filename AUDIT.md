# Base game audit against Steam v2.053

The review covered the engine bridge, storage, terminal I/O, graphics, audio, main panels, overlays, ascension and four minigame adapters. The local references were `index.html`, `style.css`, `main.js` and `minigame*.js` under `D:\PC Games\Steam\steamapps\common\Cookie Clicker\resources\app\src`.

## Findings by priority

| Priority | Observation | Change |
| --- | --- | --- |
| Critical | Custom output paths could point to the Steam file. Shared settings could carry game data between profiles. | Reject reserved names, streams and existing aliases. Write to an exclusive temporary file before replacing the TUI destination. Keep game data separate from settings. |
| High | Half-block sprites lost detail and dense hands overlapped. | High is the default. Sixel-capable terminals get pixel art. Low keeps TrueColor blocks. Preview verification decodes the actual Sixel output and checks its position against the screen mask. |
| High | Text and moving sprites could erase each other's backgrounds. One missing character could make a full label opaque. | Composite each supported glyph over the scene. Reconstruct native letters and dividers under incoming artwork. Keep explicit panel backgrounds opaque. Compare [reindeer crossings](previews/crossing.png) against the sprite alpha mask and check [floating rewards](previews/reward.png). |
| Medium | Permanent production labels covered building artwork. Revealed buildings could still have hidden hover descriptions. | Keep row controls at the bottom and use the store's visibility decision for [production details](previews/tooltip.png). Do not mutate the live building for a tooltip. |
| Medium | Flat header buttons, upgrades and achievement cards lacked depth, and notifications cut off useful text. | Draw bevels, inlaid frames and a pixel-width prestige meter. Reflow [cards](previews/upgrade-tip.png) below the icon and wrap [notification text](previews/notifications.png) into the available space. |
| High | Clipped or covered controls could stay active. Starting a drag could activate a node or unslot a spirit. | Clip hit regions, isolate modals and defer activation until release. Test cancel, drag, drop, wheel and prompt transitions. |
| High | A successful Pantheon placement can return undefined. Checking for truthiness skipped the swap cost. Garden modifiers and spell percentages differed from the engine. | Charge a swap on placement, keep unslotting free and display the 16, 4 and 1 hour timers. Forward temporary Garden key state to native handlers. Show Grimoire failure chances only for spells with a failure path. |
| High | A single stock graph hid comparisons and narrow rows lost trade buttons. | Render all unhidden active series on one scale. Use per-stock colors in line view. Show interest separately and fit eight trades at 80 by 24. |
| Medium | The header, milk, building variants, grandma backgrounds, seasonal names, clones and sugar lump growth were approximated or static. | Use installed imagery, engine-selected frames and clone genes. Follow `main.js` lines 15504-15543 for cursor geometry and the lump growth code for seven phases and five types. Test every selectable milk and background. |
| Medium | The upgrade shelf, counts, badges, tooltips and map connections were hard to read. | Animate shelf expansion, gate Buy all on Inspired checklist, emboss counts, separate prices and allow tooltip scrolling. Highlight available paths on the map. |
| Medium | Input packets could split UTF-8 or escape sequences. Modified clicks may be intercepted. | Buffer fragmented input and support X, V and Z on hover. Deduplicate music commands and support repeat changes. |

## Behavior to preserve in a port

- Pin the cookie center and cursor orbit independently of the animated diameter. Use elapsed time for press and release. In block mode, resample inside a fixed frame. For collectible overlays, apply live opacity and transform values without advancing simulation time. The [fade preview](previews/events.png) shows four points in a single lifetime.
- Keep section links, scroll positions and hit regions synchronized across window sizes. Regression checks exercise drag and wheel volume controls, quit cancellation, narrow collection filters and Help navigation. See the [menu previews](previews/menus.png), [compact layouts](previews/compact.png) and [store cards](previews/cards.png).
- Check the physical height of each Sixel band. A 20-pixel strip occupies four 6-pixel bands, so an image placed on the final row can scroll the entire screen. The renderer starts that strip two cells higher with 40 transparent pixels of leading space. The resulting 60-pixel image ends at the viewport boundary. The [Windows Terminal 1.25 parser](https://github.com/microsoft/terminal/blob/v1.25.3131.0/src/terminal/adapter/SixelParser.cpp#L851-L875) counts the full band even when its bottom pixels are clear. Tests now cover animated updates, resizing and clean bottom-row placement at multiple cell heights. See the [91 by 70 preview](previews/tall.png).
- Keep the Steam save strictly read-only, including imports, exit and custom export paths. The tests compare selected fields after a round trip and exercise offline production with two overdue lumps.
- Preserve native confirmation costs and callbacks. The suite covers both wipe stages through cancellation, spending a lump, research confirmation, naming, imports, exports, the gift stages, language selection, mod data, clone customization and gene codes, permanent slots, auras, challenge selection, ascension and reincarnation. It cancels and confirms Garden sacrifice in disposable state.
- Exercise Hand of Fate shimmer hit testing, the delayed Gambler cast, both dynamic spirit descriptions and achievement triggers. The lucky test controls the particular random draw in a temporary VM.
- Treat the current screen buffer, encoded graphics and hit map as separate test outputs. Check both resolutions after resizing and preserve the visual target under the pointer.

[High and low comparison](previews/comparison.png) · [Minigames and menus](previews/panels.png) · [Game screens](previews/screens.png) · [Business Day and Zebra milk](previews/business.png) · [Ascension](previews/ascension.png)

## Verification limits

The Windows Terminal [device reports](https://github.com/microsoft/terminal/blob/main/src/terminal/adapter/adaptDispatch.cpp) and [Sixel parser](https://github.com/microsoft/terminal/blob/main/src/terminal/adapter/SixelParser.cpp) informed capability detection. The previews use Pillow and Consolas with reconstructed image strips. Actual terminal paint, physical mouse interception and flicker remain unverified. A muted Windows worker check exercised track changes, loop commands, volume and stop. Audible playback, full-track repeat and other platforms remain unverified.

The screen uses bounded cursor rings, fewer hands in block mode, local image palettes, a limited graph history and grid-based text. Long labels can truncate. Some shading bands remain. Browser animation, CSS and every language, mod and random outcome have not been reproduced or exhaustively tested. TUI controls are primarily English.

The preview helper uses an in-memory copy. It also stages unmuted rows, extra market ticks, a frozen plot and a season and milk change for inspection.

A 40-second sample per mode at 144 by 44 averaged 21.54 ms per high frame and 2.27 ms per low frame, with 30.2 and 30.0 engine ticks per second and zero engine errors. The test excludes terminal writes, painting and audio. It does not establish long-session memory stability.
