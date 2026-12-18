'use strict';

const fs = require('fs');
const path = require('path');
const os = require('os');
const { execFileSync } = require('child_process');

const COOKIE_CLICKER_APP_ID = '1454400';

function isValidSrcDir(dir) {
  if (!dir) return false;
  try {
    return (
      fs.existsSync(path.join(dir, 'main.js')) &&
      fs.existsSync(path.join(dir, 'base64.js')) &&
      fs.existsSync(path.join(dir, 'index.html'))
    );
  } catch {
    return false;
  }
}

function resolveCandidate(candidate) {
  if (!candidate) return null;
  const tries = [
    candidate,
    path.join(candidate, 'src'),
    path.join(candidate, 'resources', 'app', 'src'),
    path.join(candidate, 'app', 'src'),
  ];
  for (const t of tries) {
    if (isValidSrcDir(t)) return path.resolve(t);
  }
  return null;
}

function parseLibraryFoldersVdf(vdfPath) {
  const libs = [];
  if (!fs.existsSync(vdfPath)) return libs;
  try {
    const content = fs.readFileSync(vdfPath, 'utf8');
    const re = /"path"\s+"([^"]+)"/g;
    let m;
    while ((m = re.exec(content)) !== null) {
      libs.push(m[1].replace(/\\\\/g, '\\'));
    }
  } catch {
    // ignore malformed or unreadable VDF
  }
  return libs;
}

function getWindowsSteamPathFromRegistry() {
  if (process.platform !== 'win32') return null;
  const regKeys = [
    ['HKCU\\Software\\Valve\\Steam', 'SteamPath'],
    ['HKLM\\SOFTWARE\\WOW6432Node\\Valve\\Steam', 'InstallPath'],
    ['HKLM\\SOFTWARE\\Valve\\Steam', 'InstallPath'],
  ];
  for (const [key, val] of regKeys) {
    try {
      const out = execFileSync('reg', ['query', key, '/v', val], {
        encoding: 'utf8',
        stdio: ['ignore', 'pipe', 'ignore'],
        timeout: 2000,
      });
      const m = out.match(/REG_SZ\s+(.+)/i);
      if (m && m[1]) {
        const p = m[1].trim();
        if (fs.existsSync(p)) return p;
      }
    } catch {
      // ignore missing key
    }
  }
  return null;
}

function discoverSteamRoots() {
  const roots = new Set();
  const regRoot = getWindowsSteamPathFromRegistry();
  if (regRoot) roots.add(regRoot);

  if (process.platform === 'win32') {
    const drives = ['C:', 'D:', 'E:', 'F:', 'G:', 'H:'];
    const subdirs = [
      'Program Files (x86)\\Steam',
      'Program Files\\Steam',
      'Steam',
      'SteamLibrary',
      'PC Games\\Steam',
      'Games\\Steam',
      'Games\\SteamLibrary',
    ];
    for (const d of drives) {
      for (const s of subdirs) {
        const p = `${d}\\${s}`;
        try {
          if (fs.existsSync(p)) roots.add(p);
        } catch {
          // ignore unmounted drive
        }
      }
    }
  } else if (process.platform === 'darwin') {
    const home = os.homedir();
    const p = path.join(home, 'Library', 'Application Support', 'Steam');
    if (fs.existsSync(p)) roots.add(p);
  } else {
    const home = os.homedir();
    for (const p of [
      path.join(home, '.steam', 'steam'),
      path.join(home, '.local', 'share', 'Steam'),
      path.join(home, '.var', 'app', 'com.valvesoftware.Steam', '.local', 'share', 'Steam'),
    ]) {
      if (fs.existsSync(p)) roots.add(p);
    }
  }

  const expanded = new Set(roots);
  for (const r of roots) {
    const vdf = path.join(r, 'steamapps', 'libraryfolders.vdf');
    for (const lib of parseLibraryFoldersVdf(vdf)) {
      expanded.add(lib);
    }
  }
  return Array.from(expanded);
}

/**
 * Locate Cookie Clicker's `src/` directory and optional Steam `save.cki` path.
 */
function locateCookieClicker(explicitDir) {
  const candidates = [];
  if (explicitDir) candidates.push(explicitDir);
  if (process.env.COOKIE_CLICKER_DIR) candidates.push(process.env.COOKIE_CLICKER_DIR);
  candidates.push(path.join(process.cwd(), 'game-src'));
  candidates.push(path.join(__dirname, '..', '..', 'game-src'));

  for (const c of candidates) {
    const found = resolveCandidate(c);
    if (found) {
      return buildResult(found);
    }
  }

  const steamRoots = discoverSteamRoots();
  for (const root of steamRoots) {
    const ccDir = path.join(root, 'steamapps', 'common', 'Cookie Clicker');
    const found = resolveCandidate(ccDir);
    if (found) {
      return buildResult(found);
    }
  }

  throw new Error(
    'Could not locate Cookie Clicker game files (main.js, base64.js, index.html).\n' +
    'Install Cookie Clicker on Steam or pass --game-dir <path/to/Cookie Clicker/resources/app/src>.'
  );
}

function buildResult(srcDir) {
  const appDir = path.dirname(srcDir);
  const steamSavePath = path.join(appDir, 'save', 'save.cki');
  const hasSteamSave = fs.existsSync(steamSavePath);
  const tuiDataDir = path.join(os.homedir(), '.cookie-clicker-tui');
  return {
    srcDir,
    appDir,
    steamSavePath: hasSteamSave ? steamSavePath : null,
    tuiDataDir,
    defaultSavePath: path.join(tuiDataDir, 'save.txt'),
    storagePath: path.join(tuiDataDir, 'storage.json'),
  };
}

module.exports = {
  COOKIE_CLICKER_APP_ID,
  locateCookieClicker,
  isValidSrcDir,
};
