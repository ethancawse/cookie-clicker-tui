'use strict';

/**
 * Full Terminal Input Parser:
 * - SGR 1006 Mouse (press, release, drag, hover/move, wheel up/down, Shift/Alt/Ctrl modifiers)
 * - X10 legacy mouse fallback
 * - Bracketed Paste (\x1b[200~ ... \x1b[201~) for pasting long Cookie Clicker save strings cleanly!
 * - Full Keyboard (Arrows, Home/End, PgUp/PgDn, Tab/Shift+Tab, Enter, Space, Backspace, Delete, Esc, Ctrl+Key, UTF-8 text)
 */

const EventEmitter = require('events');

const ENTER_SEQ =
  '\x1b[?1049h' + // Alternate screen buffer
  '\x1b[?25l' +   // Hide cursor
  '\x1b[?1000h' + // Basic mouse click reporting
  '\x1b[?1002h' + // Button-event drag reporting
  '\x1b[?1003h' + // Any-event hover reporting (for live tooltips!)
  '\x1b[?1006h' + // SGR extended mouse coordinates (>223 cols!)
  '\x1b[?2004h';  // Bracketed paste mode

const EXIT_SEQ =
  '\x1b[?2004l' +
  '\x1b[?1006l' +
  '\x1b[?1003l' +
  '\x1b[?1002l' +
  '\x1b[?1000l' +
  '\x1b[?25h' +
  '\x1b[0m' +
  '\x1b[?1049l';

class TerminalInput extends EventEmitter {
  constructor(stdin = process.stdin, stdout = process.stdout) {
    super();
    this.stdin = stdin;
    this.stdout = stdout;
    this._buf = '';
    this._inPaste = false;
    this._pasteBuf = '';
    this._active = false;
    this._decoder = new (require('node:string_decoder').StringDecoder)('utf8');
    this._onData = (chunk) => this._feed(typeof chunk === 'string' ? chunk : this._decoder.write(chunk));
    this._onResize = () => {
      this.emit('resize', {
        cols: this.stdout.columns || 120,
        rows: this.stdout.rows || 36,
      });
    };
  }

  start() {
    if (this._active) return;
    this._active = true;
    if (this.stdin.isTTY && typeof this.stdin.setRawMode === 'function') {
      this.stdin.setRawMode(true);
    }
    this.stdin.resume();
    this.stdin.on('data', this._onData);
    this.stdout.on('resize', this._onResize);
    this.stdout.write(ENTER_SEQ);
    if (this.stdin.isTTY && this.stdout.isTTY) this.stdout.write('\x1b[c\x1b[16t');
  }

  stop() {
    clearTimeout(this._escapeTimer);
    if (!this._active) return;
    this._active = false;
    this.stdin.off('data', this._onData);
    this.stdout.off('resize', this._onResize);
    try {
      this.stdout.write(EXIT_SEQ);
    } catch {
      // ignore closed stream
    }
    if (this.stdin.isTTY && typeof this.stdin.setRawMode === 'function') {
      try {
        this.stdin.setRawMode(false);
      } catch {
        // ignore
      }
    }
    this.stdin.pause();
  }

  /**
   * Public feed method (also directly testable in unit tests!).
   */
  feed(str) {
    this._feed(String(str || ''));
  }

  _feed(chunk) {
    clearTimeout(this._escapeTimer);
    this._buf += chunk;
    this._parse();
  }

  _parse() {
    while (this._buf.length > 0) {
      // Handle ongoing bracketed paste
      if (this._inPaste) {
        const endIdx = this._buf.indexOf('\x1b[201~');
        if (endIdx === -1) {
          // Keep tail in case \x1b[201~ is split across chunks
          if (this._buf.length > 6) {
            this._pasteBuf += this._buf.slice(0, this._buf.length - 6);
            this._buf = this._buf.slice(this._buf.length - 6);
          }
          return;
        }
        this._pasteBuf += this._buf.slice(0, endIdx);
        this._buf = this._buf.slice(endIdx + 6);
        this._inPaste = false;
        const pasted = this._pasteBuf;
        this._pasteBuf = '';
        this.emit('paste', pasted);
        continue;
      }

      // Check for ESC sequences
      if (this._buf[0] === '\x1b') {
        if (this._buf.length === 1) {
          // Terminals can split mouse and paste sequences after the ESC byte.
          this._escapeTimer = setTimeout(() => {
            this._buf = '';
            this.emit('key', { name: 'escape', ctrl: false, shift: false, alt: false, char: '' });
          }, 30);
          return;
        }
        if (this._buf === '\x1bO') return;

        // Bracketed paste start
        if (this._buf.startsWith('\x1b[200~')) {
          this._buf = this._buf.slice(6);
          this._inPaste = true;
          this._pasteBuf = '';
          continue;
        }

        // SGR 1006 Mouse: \x1b[<btn;x;yM or m
        if (this._buf.startsWith('\x1b[<')) {
          const m = this._buf.match(/^\x1b\[<(\d+);(\d+);(\d+)([Mm])/);
          if (m) {
            this._buf = this._buf.slice(m[0].length);
            this._emitSgrMouse(parseInt(m[1], 10), parseInt(m[2], 10) - 1, parseInt(m[3], 10) - 1, m[4] === 'M');
            continue;
          }
          // Wait for rest of incomplete SGR sequence (up to reasonable length)
          if (this._buf.length < 24 && /^\x1b\[<[\d;]*$/.test(this._buf)) return;
        }

        // X10 Mouse fallback: \x1b[M <cb> <cx> <cy>
        if (this._buf.startsWith('\x1b[M')) {
          if (this._buf.length < 6) return;
          const cb = this._buf.charCodeAt(3) - 32;
          const cx = this._buf.charCodeAt(4) - 33;
          const cy = this._buf.charCodeAt(5) - 33;
          this._buf = this._buf.slice(6);
          const isRelease = (cb & 3) === 3;
          this._emitSgrMouse(cb, cx, cy, !isRelease);
          continue;
        }

        // CSI sequences: \x1b[ ...
        if (this._buf[1] === '[') {
          const csi = this._buf.match(/^\x1b\[([0-9;?]*)([A-Za-z~])/);
          if (csi) {
            this._buf = this._buf.slice(csi[0].length);
            this._emitCsiKey(csi[1], csi[2]);
            continue;
          }
          if (this._buf.length < 128 && /^\x1b\[[0-9;?]*$/.test(this._buf)) return;
        }

        // SS3 sequences: \x1bO <char> (Home/End/F1-F4 in some terminals)
        if (this._buf[1] === 'O' && this._buf.length >= 3) {
          const code = this._buf[2];
          this._buf = this._buf.slice(3);
          const map = { A: 'up', B: 'down', C: 'right', D: 'left', H: 'home', F: 'end', P: 'f1', Q: 'f2', R: 'f3', S: 'f4' };
          if (map[code]) {
            this.emit('key', { name: map[code], ctrl: false, shift: false, alt: false, char: '' });
          }
          continue;
        }

        // Alt + printable character
        const altCh = this._buf[1];
        this._buf = this._buf.slice(2);
        this.emit('key', { name: altCh.toLowerCase(), ctrl: false, shift: false, alt: true, char: altCh });
        continue;
      }

      // Single-byte control / printable UTF-8 character
      const cp = this._buf.codePointAt(0);
      const ch = String.fromCodePoint(cp);
      this._buf = this._buf.slice(ch.length);

      if (cp === 3) {
        this.emit('key', { name: 'c', ctrl: true, shift: false, alt: false, char: '' });
      } else if (cp === 13 || cp === 10) {
        this.emit('key', { name: 'enter', ctrl: false, shift: false, alt: false, char: '\n' });
      } else if (cp === 9) {
        this.emit('key', { name: 'tab', ctrl: false, shift: false, alt: false, char: '\t' });
      } else if (cp === 127 || cp === 8) {
        this.emit('key', { name: 'backspace', ctrl: false, shift: false, alt: false, char: '' });
      } else if (cp === 32) {
        this.emit('key', { name: 'space', ctrl: false, shift: false, alt: false, char: ' ' });
      } else if (cp >= 1 && cp <= 26) {
        const letter = String.fromCharCode(cp + 96);
        this.emit('key', { name: letter, ctrl: true, shift: false, alt: false, char: '' });
      } else if (cp >= 32) {
        this.emit('key', { name: ch.toLowerCase(), ctrl: false, shift: ch !== ch.toLowerCase(), alt: false, char: ch });
      }
    }
  }

  _emitSgrMouse(btn, x, y, isPress) {
    const shift = !!(btn & 4);
    const alt = !!(btn & 8);
    const ctrl = !!(btn & 16);
    const isMove = !!(btn & 32);
    const isWheel = !!(btn & 64);
    const baseBtn = btn & 3;

    if (isWheel) {
      const dir = baseBtn === 0 ? 'wheelup' : 'wheeldown';
      this.emit('mouse', { type: dir, button: baseBtn, x, y, shift, alt, ctrl });
      return;
    }

    if (isMove) {
      const dragging = baseBtn !== 3;
      this.emit('mouse', {
        type: dragging ? 'drag' : 'move',
        button: dragging ? baseBtn : -1,
        x,
        y,
        shift,
        alt,
        ctrl,
      });
      return;
    }

    this.emit('mouse', {
      type: isPress ? 'down' : 'up',
      button: baseBtn,
      x,
      y,
      shift,
      alt,
      ctrl,
    });
  }

  _emitCsiKey(params, final) {
    if (final === 'c' && params.startsWith('?')) {
      this.emit('graphics', { sixel: params.slice(1).split(';').slice(1).includes('4') });
      return;
    }
    if (final === 't' && /^6;\d+;\d+$/.test(params)) {
      const [, height, width] = params.split(';').map(Number);
      if (width >= 4 && width <= 32 && height >= 6 && height <= 64)
        this.emit('graphics', { width, height });
      return;
    }
    // Ignore Focus In (\x1b[I) and Focus Out (\x1b[O)
    if (!params && (final === 'I' || final === 'O')) return;

    const parts = params ? params.split(';').map((n) => parseInt(n, 10)) : [];
    const mod = parts.length >= 2 ? parts[1] - 1 : 0;
    const shift = !!(mod & 1);
    const alt = !!(mod & 2);
    const ctrl = !!(mod & 4);

    // CSI u / Kitty keyboard protocol: \x1b[<codepoint>;<mod>u
    if (final === 'u' && parts.length >= 1 && !isNaN(parts[0])) {
      const cp = parts[0];
      if (cp === 27) { this.emit('key', { name: 'escape', ctrl, shift, alt, char: '' }); return; }
      if (cp === 13) { this.emit('key', { name: 'enter', ctrl, shift, alt, char: '\n' }); return; }
      if (cp === 9) { this.emit('key', { name: 'tab', ctrl, shift, alt, char: '\t' }); return; }
      if (cp === 127 || cp === 8) { this.emit('key', { name: 'backspace', ctrl, shift, alt, char: '' }); return; }
      if (cp === 32) { this.emit('key', { name: 'space', ctrl, shift, alt, char: ' ' }); return; }
      if (cp >= 32 && cp <= 0x10ffff) {
        const ch = String.fromCodePoint(cp);
        this.emit('key', { name: ch.toLowerCase(), ctrl, shift: shift || ch !== ch.toLowerCase(), alt, char: ctrl || alt ? '' : ch });
      }
      return;
    }

    // XTerm modifyOtherKeys: \x1b[27;<mod>;<codepoint>~
    if (final === '~' && parts.length === 3 && parts[0] === 27) {
      const m2 = parts[1] - 1;
      const cp = parts[2];
      const sh2 = !!(m2 & 1), al2 = !!(m2 & 2), ct2 = !!(m2 & 4);
      if (cp === 13) { this.emit('key', { name: 'enter', ctrl: ct2, shift: sh2, alt: al2, char: '\n' }); return; }
      if (cp === 9) { this.emit('key', { name: 'tab', ctrl: ct2, shift: sh2, alt: al2, char: '\t' }); return; }
      if (cp === 27) { this.emit('key', { name: 'escape', ctrl: ct2, shift: sh2, alt: al2, char: '' }); return; }
      if (cp === 32) { this.emit('key', { name: 'space', ctrl: ct2, shift: sh2, alt: al2, char: ' ' }); return; }
      if (cp >= 32 && cp <= 0x10ffff) {
        const ch = String.fromCodePoint(cp);
        this.emit('key', { name: ch.toLowerCase(), ctrl: ct2, shift: sh2, alt: al2, char: ct2 || al2 ? '' : ch });
      }
      return;
    }

    if (final === 'Z') {
      this.emit('key', { name: 'tab', ctrl: false, shift: true, alt: false, char: '' });
      return;
    }

    const alphaMap = {
      A: 'up',
      B: 'down',
      C: 'right',
      D: 'left',
      H: 'home',
      F: 'end',
      P: 'f1',
      Q: 'f2',
      R: 'f3',
      S: 'f4',
    };
    if (alphaMap[final]) {
      this.emit('key', { name: alphaMap[final], ctrl, shift, alt, char: '' });
      return;
    }

    if (final === '~') {
      const tildeMap = {
        1: 'home',
        2: 'insert',
        3: 'delete',
        4: 'end',
        5: 'pageup',
        6: 'pagedown',
        7: 'home',
        8: 'end',
        15: 'f5',
        17: 'f6',
        18: 'f7',
        19: 'f8',
        20: 'f9',
        21: 'f10',
        23: 'f11',
        24: 'f12',
      };
      const name = tildeMap[parts[0]];
      if (name) {
        this.emit('key', { name, ctrl, shift, alt, char: '' });
      }
    }
  }
}

module.exports = { TerminalInput, ENTER_SEQ, EXIT_SEQ };
