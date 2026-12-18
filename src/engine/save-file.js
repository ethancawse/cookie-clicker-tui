'use strict';

const fs = require('node:fs');
const path = require('node:path');
const { randomUUID } = require('node:crypto');

// Deny the reserved Steam filename (even with a different --game-dir), NTFS
// alternate streams, and existing aliases such as junctions and hard links.
function writablePath(filename, steamSave) {
  const dest = path.resolve(filename);
  const reserved = file => /^save\.cki[ .]*(?::.*)?$/i.test(path.basename(file));
  const deny = () => { throw new Error('Steam save.cki is read-only. Choose a separate TUI file.'); };
  if (reserved(dest)) deny();
  if (process.platform === 'win32' && dest.slice(path.parse(dest).root.length).includes(':')) deny();
  const stat = fs.statSync(dest, { bigint: true, throwIfNoEntry: false });
  if (stat) {
    if (reserved(fs.realpathSync.native(dest))) deny();
    const real = steamSave && fs.statSync(steamSave, { bigint: true, throwIfNoEntry: false });
    if (real && real.dev === stat.dev && real.ino === stat.ino) deny();
    if (!stat.isFile()) throw new Error('Expected a regular file for TUI data.');
  }
  return dest;
}

function writeAtomic(filename, data, steamSave) {
  const dest = writablePath(filename, steamSave);
  const dir = path.dirname(dest);
  fs.mkdirSync(dir, { recursive: true });
  const tmp = path.join(dir, '.tui-' + randomUUID() + '.tmp');
  const fd = fs.openSync(tmp, 'wx', 0o600);
  try {
    try {
      fs.writeFileSync(fd, data, 'utf8');
    } finally {
      fs.closeSync(fd);
    }
    fs.renameSync(tmp, dest);
    return dest;
  } catch (error) {
    fs.rmSync(tmp, { force: true });
    throw error;
  }
}

module.exports = { writablePath, writeAtomic };
