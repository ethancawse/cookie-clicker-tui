'use strict';

const { PixelLayer } = require('./sixel');
const native = require('./native');

/**
 * High-performance Double-Buffered 2D TrueColor ANSI Screen & Z-Ordered HitMap.
 * Zero external dependencies, flicker-free synchronized terminal rendering.
 */

// Color helpers: store colors as packed 24-bit int (0xRRGGBB) or -1 for terminal default
function rgb(r, g, b) {
  return ((r & 0xff) << 16) | ((g & 0xff) << 8) | (b & 0xff);
}

function hex(str) {
  const s = str.replace(/^#/, '');
  if (s.length === 3) {
    return rgb(parseInt(s[0] + s[0], 16), parseInt(s[1] + s[1], 16), parseInt(s[2] + s[2], 16));
  }
  return parseInt(s.slice(0, 6), 16) & 0xffffff;
}

function lerpColor(c1, c2, t) {
  const k = Math.max(0, Math.min(1, t));
  const r = Math.round(((c1 >> 16) & 0xff) + (((c2 >> 16) & 0xff) - ((c1 >> 16) & 0xff)) * k);
  const g = Math.round(((c1 >> 8) & 0xff) + (((c2 >> 8) & 0xff) - ((c1 >> 8) & 0xff)) * k);
  const b = Math.round((c1 & 0xff) + ((c2 & 0xff) - (c1 & 0xff)) * k);
  return rgb(r, g, b);
}

// Style bitflags
const ATTR_BOLD = 1;
const ATTR_DIM = 2;
const ATTR_ITALIC = 4;
const ATTR_UNDERLINE = 8;

// Signature Cookie Clicker TUI palette
const THEME = {
  bgDeep: hex('#0b1622'),
  bgLeft: hex('#0f2438'),
  bgMid: hex('#0c1724'),
  bgRight: hex('#131b26'),
  bgPanel: hex('#142233'),
  bgPanelAlt: hex('#192a3d'),
  bgHover: hex('#233a54'),
  bgActive: hex('#2b4b6e'),
  bgHeader: hex('#1a2c42'),
  bgButton: hex('#1c324a'),
  bgButtonHover: hex('#2c4d70'),
  bgButtonActive: hex('#3b648f'),
  bgButtonDisabled: hex('#131b24'),
  bgModal: hex('#19120e'),
  bgTooltip: hex('#0a121c'),
  bgAscend: hex('#060916'),

  border: hex('#3b5570'),
  borderBright: hex('#6c95bd'),
  borderGold: hex('#d4a64a'),
  borderWood: hex('#6e4b2a'),
  borderBeam: hex('#4f3823'),

  text: hex('#e8edf2'),
  textBright: hex('#ffffff'),
  textMuted: hex('#8fa3b8'),
  textDim: hex('#56687a'),
  gold: hex('#ffd55a'),
  goldDark: hex('#b88928'),
  amber: hex('#f0a830'),
  green: hex('#5ce66c'),
  greenDark: hex('#215c2c'),
  red: hex('#ff5c5c'),
  redDark: hex('#5c1f1f'),
  cyan: hex('#5ce1ff'),
  purple: hex('#c78cff'),
  pink: hex('#ff7ac6'),
  orange: hex('#ff9944'),
  wrath: hex('#d93838'),
  fortune: hex('#59ff6e'),
  heavenly: hex('#73e8ff'),
  lump: hex('#fff0d1'),
};

// Game news, names and imported messages can also contain non-console glyphs.
function safeText(value) {
  return String(value ?? '').normalize('NFC').replace(/[\u2581-\u2583\u2585-\u2587\u2605\u2726\u{1f000}-\u{1faff}]/gu, '*')
    .replace(/[\ufe0e\ufe0f\u200d]/g, '');
}

function isWideCodePoint(cp) {
  if (cp < 0x1100) return false;
  return (
    (cp >= 0x1100 && cp <= 0x115f) ||
    cp === 0x2329 || cp === 0x232a ||
    (cp >= 0x2e80 && cp <= 0x303e) ||
    (cp >= 0x3040 && cp <= 0xa4cf) ||
    (cp >= 0xac00 && cp <= 0xd7a3) ||
    (cp >= 0xf900 && cp <= 0xfaff) ||
    (cp >= 0xfe10 && cp <= 0xfe19) ||
    (cp >= 0xfe30 && cp <= 0xfe6f) ||
    (cp >= 0xff00 && cp <= 0xff60) ||
    (cp >= 0xffe0 && cp <= 0xffe6) ||
    (cp >= 0x1f300 && cp <= 0x1f9ff) ||
    (cp >= 0x20000 && cp <= 0x2fffd)
  );
}

function stringDisplayWidth(str) {
  let w = 0;
  for (const ch of safeText(str)) {
    const cp = ch.codePointAt(0);
    if (cp < 32 || (cp >= 0x7f && cp < 0xa0)) continue;
    w += isWideCodePoint(cp) ? 2 : 1;
  }
  return w;
}

function truncateText(str, maxW) {
  if (maxW <= 0) return '';
  const s = safeText(str);
  if (stringDisplayWidth(s) <= maxW) return s;
  let out = '';
  let w = 0;
  const limit = Math.max(0, maxW - 1);
  for (const ch of s) {
    const cw = isWideCodePoint(ch.codePointAt(0)) ? 2 : 1;
    if (w + cw > limit) break;
    out += ch;
    w += cw;
  }
  return maxW >= 2 ? out + '…' : out;
}

class HitMap {
  constructor(clip) {
    this.clip = clip;
    this.regions = [];
    this._order = 0;
  }
  clear() {
    this.regions.length = 0;
    this._order = 0;
  }
  add(region) {
    if (!region || region.w <= 0 || region.h <= 0) return;
    if (this.clip) {
      const c = this.clip();
      const right = Math.min(c.x + c.w, region.x + region.w);
      const bottom = Math.min(c.y + c.h, region.y + region.h);
      region.x = Math.max(c.x, region.x);
      region.y = Math.max(c.y, region.y);
      region.w = right - region.x;
      region.h = bottom - region.y;
      if (region.w <= 0 || region.h <= 0) return;
    }
    region._order = this._order++;
    if (region.z == null) region.z = 10;
    this.regions.push(region);
  }
  hitTest(x, y, predicate) {
    let best = null;
    let floor = -1;
    for (let i = 0; i < this.regions.length; i++) {
      const r = this.regions[i];
      if (x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h) {
        if (r.barrier) floor = Math.max(floor, r.z);
        if (predicate && !predicate(r)) continue;
        if (!best || r.z > best.z || (r.z === best.z && r._order > best._order)) {
          best = r;
        }
      }
    }
    return best && best.z >= floor ? best : null;
  }
}

class ScreenBuffer {
  constructor(width = 120, height = 36) {
    this.width = 0;
    this.height = 0;
    this.chars = [];
    this.fg = null;
    this.bg = null;
    this.attr = null;
    this.prevChars = [];
    this.prevFg = null;
    this.prevBg = null;
    this.prevAttr = null;
    this.hits = new HitMap(() => this.getClip());
    this.clipStack = [];
    this.forceFullRedraw = true;
    this.resize(width, height);
  }

  setPixelSize(cw = 0, ch = 0, protocol = 'sixel') {
    if ((this.pixels?.cw || 0) === cw && (this.pixels?.ch || 0) === ch && this.protocol===protocol) return;
    this.resetEncoder();
    this.protocol=protocol;
    this.pixels = cw && ch ? new PixelLayer(this.width, this.height, cw, ch) : null;
    this.forceFullRedraw = true;
  }

  resize(width, height) {
    const w = Math.max(40, Math.floor(width || 80));
    const h = Math.max(16, Math.floor(height || 24));
    if (w === this.width && h === this.height) return;
    this.resetEncoder();
    this.width = w;
    this.height = h;
    if (this.pixels) this.pixels = new PixelLayer(w, h, this.pixels.cw, this.pixels.ch);
    const len = w * h;
    if (native) this.codes = new Uint32Array(len);
    this.emptyMask = new Uint8Array(len);
    this.emptyPixels = new Uint32Array(0);
    this.chars = new Array(len).fill(' ');
    this.fg = new Int32Array(len).fill(THEME.text);
    this.bg = new Int32Array(len).fill(THEME.bgDeep);
    this.attr = new Uint8Array(len);
    this.prevChars = new Array(len).fill('\0');
    this.prevFg = new Int32Array(len).fill(-2);
    this.prevBg = new Int32Array(len).fill(-2);
    this.prevAttr = new Uint8Array(len).fill(255);
    this.forceFullRedraw = true;
  }

  clear(bg = THEME.bgDeep, fg = THEME.text) {
    this.chars.fill(' ');
    this.fg.fill(fg);
    this.bg.fill(bg);
    this.attr.fill(0);
    this.pixels?.mask.fill(0);
    this.hits.clear();
    this.clipStack.length = 0;
  }

  dimBackdrop() {
    this.pixels?.flush();
    const dim = color => color < 0 ? color : (color >>> 1) & 0x7f7f7f;
    for (let i = 0; i < this.chars.length; i++) {
      this.fg[i] = dim(this.fg[i]);
      this.bg[i] = dim(this.bg[i]);
    }
    if (this.pixels) {
      const { colors, mask, size } = this.pixels;
      for (let i = 0; i < mask.length; i++) if (mask[i]) {
        for (let j = i*size; j < (i+1)*size; j++) colors[j] = dim(colors[j]);
      }
    }
  }

  pushClip(x, y, w, h) {
    const cur = this.getClip();
    const nx = Math.max(cur.x, x);
    const ny = Math.max(cur.y, y);
    const nr = Math.min(cur.x + cur.w, x + w);
    const nb = Math.min(cur.y + cur.h, y + h);
    this.clipStack.push({ x: nx, y: ny, w: Math.max(0, nr - nx), h: Math.max(0, nb - ny) });
  }

  popClip() {
    this.clipStack.pop();
  }

  getClip() {
    if (this.clipStack.length === 0) return { x: 0, y: 0, w: this.width, h: this.height };
    return this.clipStack[this.clipStack.length - 1];
  }

  setCell(x, y, ch, fg = null, bg = null, attr = 0) {
    const ix = x | 0;
    const iy = y | 0;
    const clip = this.getClip();
    if (ix < clip.x || ix >= clip.x + clip.w || iy < clip.y || iy >= clip.y + clip.h) return;
    if (ix < 0 || ix >= this.width || iy < 0 || iy >= this.height) return;
    const idx = iy * this.width + ix;
    if (bg == null && this.pixels?.mask[idx]) {
      this.drawOverlayText(ix, iy, ch, fg ?? this.fg[idx], 1, 1, attr);
      return;
    }
    if (this.pixels) this.pixels.mask[idx] = 0;
    this.chars[idx] = ch;
    if (fg !== null && fg !== undefined) this.fg[idx] = fg;
    if (bg !== null && bg !== undefined) this.bg[idx] = bg;
    if (attr !== null && attr !== undefined) this.attr[idx] = attr;
  }

  getBg(x, y) {
    const ix = x | 0;
    const iy = y | 0;
    if (ix < 0 || ix >= this.width || iy < 0 || iy >= this.height) return THEME.bgDeep;
    return this.bg[iy * this.width + ix];
  }

  /**
   * Iconic Cookie Clicker shaded wooden vertical beam (2 cells wide with highlight + shadow grain).
   */
  drawWoodBeamV(x, y, h) {
    const woodDark = hex('#301c0e');
    const woodMid = hex('#5c381e');
    const woodLight = hex('#7d4f2c');
    const woodBolt = hex('#9e886c');
    for (let cy = y; cy < y + h; cy++) {
      const grain = ((cy * 7) % 5 === 0) ? woodLight : woodMid;
      const isJoint = cy % 11 === 5;
      this.setCell(x, cy, isJoint ? '.' : '▐', isJoint ? woodBolt : grain, woodDark);
      this.setCell(x + 1, cy, isJoint ? '*' : '▌', isJoint ? woodBolt : woodLight, woodDark);
    }
  }

  /**
   * Iconic Cookie Clicker horizontal carved wooden divider bar.
   */
  drawWoodBarH(x, y, w, label = '') {
    const woodDark = hex('#2e1a0d');
    const woodMid = hex('#5c371c');
    const woodLight = hex('#855530');
    for (let cx = x; cx < x + w; cx++) {
      const ch = cx % 9 === 0 ? '═' : '─';
      this.setCell(cx, y, ch, cx % 3 === 0 ? woodLight : woodMid, woodDark);
    }
    if (label && w > 6) {
      const txt = ' ' + truncateText(label, w - 6) + ' ';
      const ox = x + Math.max(1, Math.floor((w - stringDisplayWidth(txt)) / 2));
      this.drawText(ox, y, txt, THEME.gold, woodDark, ATTR_BOLD);
    }
  }

  fillRect(x, y, w, h, ch = ' ', fg = null, bg = null, attr = 0) {
    const clip = this.getClip();
    const x0 = Math.max(clip.x, x | 0);
    const y0 = Math.max(clip.y, y | 0);
    const x1 = Math.min(clip.x + clip.w, (x + w) | 0);
    const y1 = Math.min(clip.y + clip.h, (y + h) | 0);
    for (let row = y0; row < y1; row++) {
      let idx = row * this.width + x0;
      for (let col = x0; col < x1; col++, idx++) {
        if (bg == null && this.pixels?.mask[idx]) {
          if (ch !== ' ') this.setCell(col,row,ch,fg,null,attr);
          continue;
        }
        if (this.pixels) this.pixels.mask[idx] = 0;
        this.chars[idx] = ch;
        if (fg !== null && fg !== undefined) this.fg[idx] = fg;
        if (bg !== null && bg !== undefined) this.bg[idx] = bg;
        if (attr !== null && attr !== undefined) this.attr[idx] = attr;
      }
    }
  }

  drawText(x, y, text, fg = THEME.text, bg = null, attr = 0, maxW = null) {
    const clip = this.getClip();
    const iy = y | 0;
    if (iy < clip.y || iy >= clip.y + clip.h || iy < 0 || iy >= this.height) return 0;
    const str = maxW != null ? truncateText(text, maxW) : safeText(text);
    let col = x | 0;
    const limitX = maxW != null ? Math.min(clip.x + clip.w, (x | 0) + maxW) : clip.x + clip.w;
    // A null background means retain the scene. Explicit backgrounds
    // (including modal windows) still replace the entire cell.
    if (bg == null && this.pixels) {
      const from = iy*this.width + Math.max(col,clip.x);
      const end = iy*this.width + Math.min(limitX,col+stringDisplayWidth(str));
      if (end > from && this.pixels.mask.subarray(from,end).some(Boolean)) {
        this.drawOverlayText(col,iy,str,fg ?? THEME.text,null,1,attr);
        return end - iy*this.width - col;
      }
    }
    for (const ch of str) {
      const cp = ch.codePointAt(0);
      if (cp < 32 || (cp >= 0x7f && cp < 0xa0)) continue;
      const cw = isWideCodePoint(cp) ? 2 : 1;
      if (col + cw > limitX) break;
      if (col >= clip.x && col < this.width) {
        const idx = iy * this.width + col;
        if (this.pixels) this.pixels.mask[idx] = 0;
        this.chars[idx] = ch;
        if (fg !== null && fg !== undefined) this.fg[idx] = fg;
        if (bg !== null && bg !== undefined) this.bg[idx] = bg;
        this.attr[idx] = attr;
        if (cw === 2 && col + 1 < limitX && col + 1 < this.width) {
          if (this.pixels) this.pixels.mask[idx + 1] = 0;
          this.chars[idx + 1] = ''; // continuation cell for wide character
          if (fg !== null && fg !== undefined) this.fg[idx + 1] = fg;
          if (bg !== null && bg !== undefined) this.bg[idx + 1] = bg;
          this.attr[idx + 1] = attr;
        }
      }
      col += cw;
    }
    return col - (x | 0);
  }

  drawCentered(x, y, w, text, fg = THEME.text, bg = null, attr = 0) {
    const t = truncateText(text, w);
    const tw = stringDisplayWidth(t);
    const ox = x + Math.max(0, Math.floor((w - tw) / 2));
    this.drawText(ox, y, t, fg, bg, attr, w);
  }

  // Floating labels may cross between the ANSI and pixel portions of a row.
  drawOverlayText(x, y, text, fg, maxW = null, opacity = 1, attr = ATTR_BOLD) {
    if (opacity <= 0) return;
    const clean = safeText(text).replace(/[\x00-\x1f\x7f-\x9f]/g, '');
    const str = maxW == null ? clean : truncateText(clean, maxW);
    if (!str) return;
    if (this.pixels) {
      const glyph = this.pixels.glyphFor(1,attr);
      let col = x, run = '';
      const flush = () => {
        if (run) this.pixels.label(this, run, col, y, fg, opacity,1,attr);
        col += run.length;
        run = '';
      };
      for (const c of str) {
        const wide = isWideCodePoint(c.codePointAt(0));
        if (c === ' ' || (!wide && c.length === 1 && glyph(c))) run += c;
        else {
          flush();
          this.drawNativeOverlay(Math.round(col),Math.round(y),c,fg,opacity,attr);
          col += wide ? 2 : 1;
        }
      }
      flush();
    } else this.drawNativeOverlay(Math.round(x),Math.round(y),str,fg,opacity,attr);
  }

  drawNativeOverlay(col, row, str, fg, opacity, attr) {
    this.pixels?.flush();
    // A character terminal needs one solid background per glyph. Sample
    // each cell independently and leave the gaps between words untouched.
    const clip = this.getClip();
    if (row < clip.y || row >= clip.y + clip.h) return;
    for (const c of str) {
      const width = isWideCodePoint(c.codePointAt(0)) ? 2 : 1;
      if (c !== ' ' && col >= clip.x && col + width <= clip.x + clip.w) {
        const i = row * this.width + col;
        let bg = this.bg[i];
        if (this.pixels?.mask[i]) {
          const { size, colors } = this.pixels;
          let r = 0, g = 0, b = 0;
          for (let j = i * size; j < (i+1) * size; j++) {
            r += colors[j] >> 16; g += colors[j] >> 8 & 255; b += colors[j] & 255;
          }
          bg = rgb(r/size, g/size, b/size);
        } else if (this.chars[i] === '▀' || this.chars[i] === '▄') {
          bg = lerpColor(this.fg[i], bg, 0.5);
        }
        // Keep darker backgrounds intact and limit bright highlights under
        // the text so white and pale green remain readable in block mode.
        const light = ((bg >> 16) * 3 + (bg >> 8 & 255) * 6 + (bg & 255)) / 10;
        if (light > 90) bg = lerpColor(bg, 0, 1 - 90 / light);
        this.drawText(col, row, c, lerpColor(bg, fg, opacity), bg, attr);
      }
      col += width;
    }
  }

  drawPlate(x, y, w, bg, opacity = 0.7) {
    if (w <= 0) return;
    if (this.pixels) this.pixels.plate(this, x, y, w, bg, opacity);
    else this.fillRect(x, y, w, 1, ' ', THEME.text, bg);
  }

  drawRight(x, y, w, text, fg = THEME.text, bg = null, attr = 0) {
    const t = truncateText(text, w);
    const tw = stringDisplayWidth(t);
    const ox = x + Math.max(0, w - tw);
    this.drawText(ox, y, t, fg, bg, attr, w);
  }

  drawBox(x, y, w, h, opts = {}) {
    if (w < 2 || h < 2) return;
    const {
      fg = THEME.border,
      bg = THEME.bgPanel,
      title = '',
      titleFg = THEME.gold,
      double = false,
      rounded = false,
      fill = true,
    } = opts;
    if (fill && bg !== null) {
      this.fillRect(x + 1, y + 1, w - 2, h - 2, ' ', THEME.text, bg, 0);
    }
    const tl = double ? '╔' : rounded ? '┌' : '┌';
    const tr = double ? '╗' : rounded ? '┐' : '┐';
    const bl = double ? '╚' : rounded ? '└' : '└';
    const br = double ? '╝' : rounded ? '┘' : '┘';
    const hz = double ? '═' : '─';
    const vt = double ? '║' : '│';

    this.setCell(x, y, tl, fg, bg);
    this.setCell(x + w - 1, y, tr, fg, bg);
    this.setCell(x, y + h - 1, bl, fg, bg);
    this.setCell(x + w - 1, y + h - 1, br, fg, bg);
    for (let cx = x + 1; cx < x + w - 1; cx++) {
      this.setCell(cx, y, hz, fg, bg);
      this.setCell(cx, y + h - 1, hz, fg, bg);
    }
    for (let cy = y + 1; cy < y + h - 1; cy++) {
      this.setCell(x, cy, vt, fg, bg);
      this.setCell(x + w - 1, cy, vt, fg, bg);
    }
    if (title && w > 6) {
      const label = ' ' + truncateText(title, w - 6) + ' ';
      this.drawText(x + 2, y, label, titleFg, bg, ATTR_BOLD);
    }
  }

  drawHLine(x, y, w, fg = THEME.border, bg = null, ch = '─') {
    for (let cx = x; cx < x + w; cx++) {
      this.setCell(cx, y, ch, fg, bg);
    }
  }

  drawVLine(x, y, h, fg = THEME.border, bg = null, ch = '│') {
    for (let cy = y; cy < y + h; cy++) {
      this.setCell(x, cy, ch, fg, bg);
    }
  }

  drawProgressBar(x, y, w, ratio, fillColor = THEME.green, emptyColor = THEME.bgPanelAlt, label = '', labelFg = THEME.textBright) {
    if (w <= 0) return;
    const r = Math.max(0, Math.min(1, ratio || 0));
    const filled = Math.round(r * w);
    for (let i = 0; i < w; i++) {
      this.setCell(x + i, y, ' ', labelFg, i < filled ? fillColor : emptyColor);
    }
    if (label) {
      const t = truncateText(label, w);
      const tw = stringDisplayWidth(t);
      const ox = x + Math.max(0, Math.floor((w - tw) / 2));
      let col = ox;
      for (const ch of t) {
        const bgc = (col - x) < filled ? fillColor : emptyColor;
        this.setCell(col, y, ch, labelFg, bgc, ATTR_BOLD);
        col += isWideCodePoint(ch.codePointAt(0)) ? 2 : 1;
      }
    }
  }

  drawScrollbar(x, y, h, scrollOffset, totalItems, visibleItems) {
    if (h <= 0 || totalItems <= visibleItems) return;
    const thumbH = Math.max(1, Math.round((visibleItems / totalItems) * h));
    const maxScroll = Math.max(1, totalItems - visibleItems);
    const thumbTop = Math.round((Math.min(scrollOffset, maxScroll) / maxScroll) * (h - thumbH));
    for (let i = 0; i < h; i++) {
      const isThumb = i >= thumbTop && i < thumbTop + thumbH;
      this.setCell(x, y + i, isThumb ? '█' : '░', isThumb ? THEME.borderBright : THEME.textDim, null);
    }
  }

  /**
   * Draw a clickable button and register it in the HitMap.
   */
  drawButton(x, y, w, label, opts = {}) {
    if (w <= 0) return;
    const {
      id = '',
      z = 10,
      hover = false,
      active = false,
      disabled = false,
      fg = null,
      bg = null,
      onClick = null,
      onRightClick = null,
      tooltip = null,
      align = 'center',
      bold = true,
    } = opts;

    const btnBg =
      bg != null
        ? bg
        : disabled
        ? THEME.bgButtonDisabled
        : active
        ? THEME.bgButtonActive
        : hover
        ? THEME.bgButtonHover
        : THEME.bgButton;
    const btnFg =
      fg != null
        ? fg
        : disabled
        ? THEME.textDim
        : active
        ? THEME.gold
        : hover
        ? THEME.textBright
        : THEME.text;

    const attr = (bold && !disabled ? ATTR_BOLD : 0) | (disabled ? ATTR_DIM : 0);
    if (opts.overlay && this.pixels) {
      this.drawPlate(x, y, w, btnBg, hover || active ? 0.86 : 0.54);
      const text = truncateText(label, w);
      const offset = Math.floor((w - stringDisplayWidth(text)) / 2);
      this.drawOverlayText(x + offset, y, text, btnFg);
    } else {
      this.fillRect(x, y, w, 1, ' ', btnFg, btnBg, bold ? ATTR_BOLD : 0);
      if (align === 'left') {
        this.drawText(x + 1, y, label, btnFg, btnBg, attr, Math.max(1, w - 2));
      } else if (align === 'right') {
        this.drawRight(x, y, w - 1, label, btnFg, btnBg, attr);
      } else {
        this.drawCentered(x, y, w, label, btnFg, btnBg, attr);
      }
    }

    if (onClick || onRightClick || tooltip) {
      this.hits.add({
        x,
        y,
        w,
        h: 1,
        z,
        id,
        barrier: disabled,
        onClick: disabled ? null : onClick,
        onRightClick: disabled ? null : onRightClick,
        tooltip,
      });
    }
  }

  /**
   * Emit minimal ANSI diff string using synchronized updates.
   */
  resetEncoder() {
    if (this.encoder) this.pendingDelete = (this.pendingDelete || '') + this.encoder.clearImages();
    this.encoder = null;
  }

  releaseGraphics() {
    this.resetEncoder();
    const remove = this.pendingDelete || '';
    this.pendingDelete = '';
    return remove;
  }

  renderDiff() {
    if (native && this.width*this.height <= 2000000 && this.width<=16384 && this.height<=16384) {
      const p = this.pixels;
      this.encoder ??= new native.Terminal(this.width,this.height,p?.cw||0,p?.ch||0,
        this.protocol==='kitty' && p ? 0x43000000+(process.pid%4096)*65536 : 0);
      for (let i=0;i<this.codes.length;i++) this.codes[i] = this.chars[i].codePointAt(0) || 0;
      const frame = this.encoder.frame(this.codes,this.fg,this.bg,this.attr,p?.mask ?? this.emptyMask,
        p?.colors ?? this.emptyPixels,this.forceFullRedraw);
      this.forceFullRedraw = false;
      const remove = this.pendingDelete || '';
      this.pendingDelete = '';
      return remove+frame;
    }
    const w = this.width;
    const h = this.height;
    let out = '\x1b[?2026h'; // Begin synchronized output
    if (this.forceFullRedraw) out += '\x1b[0m\x1b[2J\x1b[H';
    let curFg = -2;
    let curBg = -2;
    let curAttr = -1;
    let curX = -1;
    let curY = -1;

    for (let y = 0; y < h; y++) {
      const rowOff = y * w;
      for (let x = 0; x < w; x++) {
        const i = rowOff + x;
        if (this.pixels?.mask[i]) {
          this.prevChars[i] = null; // force erasure when this cell returns to text
          continue;
        }
        const ch = this.chars[i];
        const fg = this.fg[i];
        const bg = this.bg[i];
        const attr = this.attr[i];

        if (
          !this.forceFullRedraw &&
          ch === this.prevChars[i] &&
          fg === this.prevFg[i] &&
          bg === this.prevBg[i] &&
          attr === this.prevAttr[i]
        ) {
          continue;
        }

        this.prevChars[i] = ch;
        this.prevFg[i] = fg;
        this.prevBg[i] = bg;
        this.prevAttr[i] = attr;

        // Skip continuation cell of wide character
        if (ch === '') continue;

        if (y !== curY || x !== curX) {
          out += `\x1b[${y + 1};${x + 1}H`;
          curY = y;
          curX = x;
        }

        if (attr !== curAttr) {
          out += '\x1b[0m';
          if (attr & ATTR_BOLD) out += '\x1b[1m';
          if (attr & ATTR_DIM) out += '\x1b[2m';
          if (attr & ATTR_ITALIC) out += '\x1b[3m';
          if (attr & ATTR_UNDERLINE) out += '\x1b[4m';
          curAttr = attr;
          curFg = -2;
          curBg = -2;
        }

        if (fg !== curFg) {
          if (fg < 0) out += '\x1b[39m';
          else out += `\x1b[38;2;${(fg >> 16) & 0xff};${(fg >> 8) & 0xff};${fg & 0xff}m`;
          curFg = fg;
        }

        if (bg !== curBg) {
          if (bg < 0) out += '\x1b[49m';
          else out += `\x1b[48;2;${(bg >> 16) & 0xff};${(bg >> 8) & 0xff};${bg & 0xff}m`;
          curBg = bg;
        }

        out += ch;
        curX += isWideCodePoint(ch.codePointAt(0)) ? 2 : 1;
      }
    }

    const graphics = this.pixels ? this.pixels.diff(this) : '';
    this.forceFullRedraw = false;
    if (!graphics && curY < 0) return '';
    out += graphics;
    out += '\x1b[0m\x1b[?2026l'; // End synchronized output
    return out;
  }
}

module.exports = {
  ScreenBuffer,
  HitMap,
  THEME,
  rgb,
  hex,
  lerpColor,
  ATTR_BOLD,
  ATTR_DIM,
  ATTR_ITALIC,
  ATTR_UNDERLINE,
  stringDisplayWidth,
  truncateText,
};
