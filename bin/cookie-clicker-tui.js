#!/usr/bin/env node
'use strict';

const { CookieClickerTUI } = require('../src/app');

function printHelp() {
  console.log(`
Cookie Clicker TUI — 1:1 Terminal Remake of Cookie Clicker

Usage:
  cookie-clicker-tui [options]

Options:
  --game-dir <path>      Path to Cookie Clicker's src/ folder (auto-detected from Steam by default)
  --save <path>          Path to TUI save file (default: ~/.cookie-clicker-tui/save.txt)
  --import-save <path>   Import a real Cookie Clicker .txt or .cki save file on startup
  --import-steam         Import your Steam save.cki (read-only copy) on startup
  --fresh                Start a brand-new bakery without loading existing TUI save
  --low-res              Use TrueColor half-block sprites
  --high-res             Force Sixel graphics (default auto-detect)
  --no-audio             Disable real Cookie Clicker sound effects & music
  --lang <code>          Language code (EN, FR, DE, ES, PT-BR, IT, JA, KO, ZH-CN, RU, PL, NL, CS, DA, NO)
  -h, --help             Show this help message

Controls:
  Mouse Left Click       Click Big Cookie, Golden/Wrath Cookies, Wrinklers, Upgrades, Buildings, Minigames, Menus
  Mouse Right Click      Quick-sell 1 building in Store / Unslot spirit in Pantheon
  Shift + Click          Buy 100 / Vault/Unvault upgrades / Multi-plant in Garden
  X / V / Z              Apply Shift / Ctrl / both to the hovered control
  F6                     Toggle high / low resolution
  [ / ]                  Scroll the current tooltip
  Mouse Wheel            Scroll panels & zoom Ascension constellation
  Space                  Click Big Cookie
  1 / 2 / 3 / 4          Toggle Garden / Stock Market / Pantheon / Grimoire
  O / T / I              Toggle Options / Stats / Info
  Ctrl+S / S             Save immediately
  Q / Ctrl+C             Save & quit
`);
}

function parseArgs(argv) {
  const opts = {};
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '-h' || a === '--help') {
      printHelp();
      process.exit(0);
    } else if (a === '--game-dir' && argv[i + 1]) {
      opts.gameDir = argv[++i];
    } else if (a === '--save' && argv[i + 1]) {
      opts.savePath = argv[++i];
    } else if (a === '--import-save' && argv[i + 1]) {
      opts.importSaveFile = argv[++i];
    } else if (a === '--import-steam') {
      opts.importSteam = true;
    } else if (a === '--fresh') {
      opts.fresh = true;
    } else if (a === '--low-res' || a === '--high-res') {
      opts.highRes = a === '--high-res';
    } else if (a === '--no-audio') {
      opts.noAudio = true;
    } else if (a === '--lang' && argv[i + 1]) {
      opts.lang = argv[++i].toUpperCase();
    }
  }
  return opts;
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  const app = new CookieClickerTUI(opts);
  try {
    await app.start();
  } catch (err) {
    app.stop();
    console.error('\nFailed to launch Cookie Clicker TUI:\n' + (err.message || err));
    process.exit(1);
  }
}

main();
