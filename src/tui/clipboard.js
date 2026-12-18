'use strict';

const { execFileSync } = require('child_process');

function copyToClipboard(text, stdout) {
  const str = String(text || '');
  // Emit OSC 52 as universal terminal clipboard helper
  if (stdout && stdout.isTTY) {
    try {
      const b64 = Buffer.from(str, 'utf8').toString('base64');
      stdout.write(`\x1b]52;c;${b64}\x07`);
    } catch {
      // ignore
    }
  }
  try {
    if (process.platform === 'win32') {
      execFileSync('clip.exe', [], { input: str, stdio: ['pipe', 'ignore', 'ignore'], timeout: 2500 });
      return true;
    }
    if (process.platform === 'darwin') {
      execFileSync('pbcopy', [], { input: str, stdio: ['pipe', 'ignore', 'ignore'], timeout: 2500 });
      return true;
    }
    for (const [cmd, args] of [['wl-copy', []], ['xclip', ['-selection', 'clipboard']], ['xsel', ['--clipboard', '--input']]]) {
      try {
        execFileSync(cmd, args, { input: str, stdio: ['pipe', 'ignore', 'ignore'], timeout: 2500 });
        return true;
      } catch {
        // try next
      }
    }
  } catch {
    // fallback already attempted via OSC 52
  }
  return false;
}

function readFromClipboard() {
  try {
    if (process.platform === 'win32') {
      const out = execFileSync(
        'powershell.exe',
        ['-NoProfile', '-Command', 'Get-Clipboard -Raw'],
        { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'], timeout: 3000 }
      );
      return out.trim();
    }
    if (process.platform === 'darwin') {
      return execFileSync('pbpaste', [], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'], timeout: 2500 }).trim();
    }
    for (const [cmd, args] of [['wl-paste', ['-n']], ['xclip', ['-selection', 'clipboard', '-o']], ['xsel', ['--clipboard', '--output']]]) {
      try {
        return execFileSync(cmd, args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'], timeout: 2500 }).trim();
      } catch {
        // try next
      }
    }
  } catch {
    // ignore
  }
  return '';
}

module.exports = { copyToClipboard, readFromClipboard };
