'use strict';

// Terminal glyphs erase the graphics in their cells. For labels on artwork
// we only need coverage masks for a small set of monospaced bold glyphs.
// Read TrueType outlines from a local system font. Unsupported characters
// are left to the terminal's own text renderer.
const fs = require('node:fs');
const path = require('node:path');

function readFont(data) {
  const u16 = p => data.readUInt16BE(p);
  const s16 = p => data.readInt16BE(p);
  const u32 = p => data.readUInt32BE(p);
  const tables = {};
  for (let i = 0; i < u16(4); i++) {
    const p = 12 + 16 * i;
    tables[data.toString('ascii', p, p + 4)] = u32(p + 8);
  }
  const { head, cmap, glyf, loca, hhea, hmtx } = tables;
  if (!head || !cmap || !glyf || !loca || !hhea || !hmtx) return null;
  const offset = s16(head + 50) ? id => u32(loca + 4 * id) : id => 2 * u16(loca + 2 * id);

  // Unicode BMP character map (format 4).
  let map;
  for (let i = 0; i < u16(cmap + 2); i++) {
    const record = cmap + 4 + 8 * i;
    const sub = cmap + u32(record + 4);
    if ((u16(record) === 0 || u16(record) === 3) && u16(sub) === 4) {
      map = sub;
      break;
    }
  }
  if (!map) return null;
  function glyphId(code) {
    const bytes = u16(map + 6);
    for (let end = map + 14; end < map + 14 + bytes; end += 2) {
      if (code > u16(end)) continue;
      const start = end + bytes + 2;
      if (code < u16(start)) return 0;
      const range = start + 2 * bytes;
      const id = u16(range) ? u16(range + u16(range) + 2 * (code - u16(start))) : code;
      return id ? (id + s16(start + bytes)) & 65535 : 0;
    }
    return 0;
  }
  const zero = glyphId(48);
  const advance = u16(hmtx + 4 * Math.min(zero, u16(hhea + 34) - 1));
  const em = u16(head + 18);
  const cap = s16(glyf + offset(glyphId(72)) + 8);
  if (!advance || !em || !zero || !cap) return null;

  function outline(id, budget) {
    if (--budget.left < 0) return null;
    if (!id || offset(id) === offset(id + 1)) return null;
    const base = glyf + offset(id), count = s16(base);
    // Accents and many symbols are composed of several translated outlines.
    // Point-matched components still need a native font shaper.
    if (count < 0) {
      let p = base + 10, flags;
      const paths = [];
      const factor = () => { p += 2; return s16(p-2) / 16384; };
      do {
        flags = u16(p);
        const part = outline(u16(p+2), budget);
        if (!part || !(flags & 2)) return null;
        p += 4;
        const words = flags & 1;
        const dx = words ? s16(p) : data.readInt8(p);
        const dy = words ? s16(p+2) : data.readInt8(p+1);
        p += words ? 4 : 2;
        let a = 1, b = 0, c = 0, d = 1;
        if (flags & 8) a = d = factor();
        else if (flags & 64) { a = factor(); d = factor(); }
        else if (flags & 128) { a = factor(); b = factor(); c = factor(); d = factor(); }
        for (const path of part) paths.push(path.map(({x,y,on}) => ({
          x: a*x + c*y + dx, y: b*x + d*y + dy, on,
        })));
      } while (flags & 32);
      return paths;
    }
    if (count < 1 || count > 128) return null;
    const ends = Array.from({length: count}, (_, i) => u16(base + 10 + 2 * i));
    const points = ends[count - 1] + 1;
    if (points > 4096) return null;
    let p = base + 10 + count * 2;
    p += 2 + u16(p); // skip hinting instructions
    const flags = [];
    while (flags.length < points) {
      const f = data.readUInt8(p++);
      const repeat = f & 8 ? data.readUInt8(p++) : 0;
      for (let i = 0; i <= repeat; i++) flags.push(f);
    }
    function coordinates(short, same) {
      let position = 0;
      return flags.map(f => {
        if (f & short) position += (f & same ? 1 : -1) * data.readUInt8(p++);
        else if (!(f & same)) { position += s16(p); p += 2; }
        return position;
      });
    }
    const x = coordinates(2, 16), y = coordinates(4, 32);
    let first = 0;
    return ends.map(end => {
      const contour = [];
      for (let i = first; i <= end; i++) {
        const j = i === end ? first : i + 1;
        contour.push({ x: x[i], y: y[i], on: flags[i] & 1 });
        // TrueType implies an on-curve midpoint between consecutive controls.
        if (!(flags[i] & 1) && !(flags[j] & 1)) {
          contour.push({ x: (x[i]+x[j])/2, y: (y[i]+y[j])/2, on: true });
        }
      }
      first = end + 1;
      if (!contour[0].on) contour.push(contour.shift());
      return contour;
    });
  }
  return { advance, em, cap, contours: code => outline(glyphId(code), { left: 24 }) };
}

function loadFont(style) {
  const suffix = ['', 'b', 'i', 'z'][style];
  const weight = ['Book','Bold','Oblique','BoldOblique'][style];
  const files = process.platform === 'win32' ? [
    path.join(process.env.WINDIR || 'C:/Windows', 'Fonts', 'consola'+suffix+'.ttf'),
    path.join(process.env.WINDIR || 'C:/Windows', 'Fonts', 'courbd.ttf'),
  ] : [
    '/usr/share/fonts/truetype/dejavu/DejaVuSansMono'+(style ? '-'+weight : '')+'.ttf',
    '/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf',
    '/usr/share/fonts/truetype/liberation2/LiberationMono-Bold.ttf',
    '/System/Library/Fonts/Supplemental/Courier New Bold.ttf',
  ];
  for (const file of files) {
    try {
      const font = readFont(fs.readFileSync(file));
      if (font) return font;
    } catch { /* Optional system font. */ }
  }
  return null;
}

// Flatten quadratic curves, then integrate horizontal coverage on four
// scanlines per pixel. Keep a one-pixel margin for the outline.
function rasterize(font, contours, cw, ch) {
  const scale = Math.min(cw / font.advance, ch / font.em);
  const baseline = Math.round((ch + font.cap * scale) / 2);
  const edges = [];
  for (const contour of contours) {
    const points = contour.map(p => ({
      x: (cw - font.advance * scale) / 2 + p.x * scale, y: baseline - p.y * scale, on: p.on,
    }));
    points.push(points[0]);
    for (let i = 1; i < points.length; i++) {
      const a = points[i-1], b = points[i];
      if (b.on) { edges.push([a,b]); continue; }
      const c = points[++i];
      let last = a;
      for (let step = 1; step <= 6; step++) {
        const t = step / 6, u = 1 - t;
        const at = axis => u*u*a[axis] + 2*u*t*b[axis] + t*t*c[axis];
        const next = { x: at('x'), y: at('y') };
        edges.push([last,next]);
        last = next;
      }
    }
  }
  const width = cw + 2, height = ch + 2;
  const ink = new Uint8ClampedArray(width * height * 4);
  for (let row = 0; row < ch * 4; row++) {
    const y = (row + 0.5) / 4;
    const cross = [];
    for (const [a,b] of edges) {
      if ((a.y > y) !== (b.y > y)) cross.push(a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y));
    }
    cross.sort((a,b) => a-b);
    for (let i = 1; i < cross.length; i += 2) {
      const left = Math.max(0, cross[i-1]), right = Math.min(cw, cross[i]);
      for (let x = Math.floor(left); x < right; x++) {
        const index = ((1 + (row >> 2)) * width + x + 1) * 4 + 3;
        ink[index] += 68 * (Math.min(right, x + 1) - Math.max(left, x));
      }
    }
  }
  const shadow = new Uint8Array(ink.length);
  for (let i = 3; i < ink.length; i += 4) {
    if (!ink[i]) continue;
    for (let dy = -1; dy <= 1; dy++) for (let dx = -1; dx <= 1; dx++) {
      const j = i + (dy * width + dx) * 4;
      shadow[j] = Math.max(shadow[j], ink[i] * (dy === 1 ? 0.95 : 0.66));
    }
  }
  const sprite = data => ({ raster: () => ({ width, height, data }) });
  return { ink: sprite(ink), shadow: sprite(shadow) };
}

const systemFonts = [];
function labelGlyphs(cw, ch, style = 1) {
  if (systemFonts[style] === undefined) systemFonts[style] = loadFont(style);
  const systemFont = systemFonts[style];
  const cache = new Map();
  return character => {
    if (!systemFont) return null;
    if (!cache.has(character)) {
      let glyph = null;
      try {
        const curves = systemFont.contours(character.codePointAt(0));
        if (curves) glyph = rasterize(systemFont, curves, cw, ch);
      } catch { /* Fall back to terminal text for unsupported outlines. */ }
      if (cache.size >= 512) cache.clear();
      cache.set(character, glyph);
    }
    return cache.get(character);
  };
}

module.exports = { labelGlyphs };
