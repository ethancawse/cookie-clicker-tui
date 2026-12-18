'use strict';

const { labelGlyphs } = require('./label-font');
const native = require('./native');

// The terminal holds the text layer. Only cells covered by artwork are sent as
// Sixel graphics. Each run uses its own palette, computed from the colors present.
function encodeSixel(pixels, width, height, padTop = 0) {
  const indices = new Uint8Array(width * height);
  const sums = new Uint32Array(256 * 4);
  // Preserve fine shading in low-contrast art (milk, wood and night skies).
  // Allocate only the occupied bins. Very colorful runs fall back to a coarser
  // cube rather than losing colors beyond the terminal's 256 registers.
  const slots = new Uint16Array(4096);
  let count = 0;
  for (let i = 0; i < indices.length; i++) {
    const color = pixels[i], r = color >> 16, g = color >> 8 & 255, b = color & 255;
    const key = (r >> 4) * 256 + (g & 240) + (b >> 4);
    let slot = slots[key];
    if (!slot) {
      if (count === 256) { count++; break; }
      slots[key] = slot = ++count;
    }
    indices[i] = slot - 1;
  }
  const coarse = count > 256;
  for (let i = 0; i < indices.length; i++) {
    const color = pixels[i], r = color >> 16, g = color >> 8 & 255, b = color & 255;
    if (coarse) indices[i] = ((r * 7 >> 8) * 6 + (g * 6 >> 8)) * 6 + (b * 6 >> 8);
    const j = indices[i] * 4;
    sums[j] += r; sums[j + 1] += g; sums[j + 2] += b; sums[j + 3]++;
  }
  // P1=7 starts with square pixels. P2=1 leaves unpainted pixels transparent.
  let out = `\x1bP7;1;0q"1;1;${width};${height + padTop}`;
  for (let i = 0; i < Math.min(count, 256) * 4; i += 4) {
    if (!sums[i + 3]) continue;
    const k = 100 / (255 * sums[i + 3]);
    out += `#${i / 4};2;${Math.round(sums[i] * k)};${Math.round(sums[i+1] * k)};${Math.round(sums[i+2] * k)}`;
  }
  // Each byte carries six vertical pixels of a single color. Omit empty
  // trailing columns and run-length encode the gaps between strokes.
  const colorsUsed = Math.min(count, 256);
  const bits = new Uint8Array(colorsUsed * width);
  const ends = new Uint16Array(colorsUsed);
  // Empty bands and the high bits of a partial leading band leave existing
  // graphics and text above the requested run untouched.
  for (let y = -padTop; y < height; y += 6) {
    if (y > -padTop) out += '-';
    if (y + 6 <= 0) continue;
    for (let row = Math.max(0, -y); row < 6 && row + y < height; row++) {
      const offset = (row + y) * width;
      for (let x = 0; x < width; x++) {
        const id = indices[offset + x];
        bits[id * width + x] |= 1 << row;
        if (x >= ends[id]) ends[id] = x + 1;
      }
    }
    let first = true;
    for (let id = 0; id < ends.length; id++) {
      if (!ends[id]) continue;
      out += (first ? '#' : '$#') + id;
      first = false;
      const base = id * width, end = base + ends[id];
      for (let p = base; p < end;) {
        const n = bits[p], ch = String.fromCharCode(63 + n);
        let q = p + 1;
        while (q < end && bits[q] === n) q++;
        out += q - p > 3 ? '!' + (q - p) + ch : ch.repeat(q - p);
        p = q;
      }
      bits.fill(0, base, end);
      ends[id] = 0;
    }
  }
  return out + '\x1b\\';
}

// Cache at most two color variants per raster (front and back milk, normal
// and dimmed tiles). Opacity stays dynamic so a pulsing glow reuses its pixels.
function packedSprite(raster, brightness, tint, silhouette) {
  const key = `${brightness}/${tint || ''}/${silhouette ?? ''}`;
  if (raster.primary?.key === key) return raster.primary.pixels;
  if (raster.alternate?.key === key) return raster.alternate.pixels;
  const { data, width, height } = raster;
  const pixels = new Uint32Array(width * height);
  const mix = tint ? tint[3] : 0, light = brightness * (1 - mix);
  const tr = tint ? tint[0] * mix : 0, tg = tint ? tint[1] * mix : 0, tb = tint ? tint[2] * mix : 0;
  for (let i = 0; i < pixels.length; i++) {
    const j = i * 4;
    const rgb = silhouette ?? (Math.min(255, data[j] * light + tr) << 16 |
      Math.min(255, data[j+1] * light + tg) << 8 | Math.min(255, data[j+2] * light + tb));
    pixels[i] = data[j+3] << 24 | rgb;
  }
  raster.alternate = raster.primary;
  raster.primary = { key, pixels };
  return pixels;
}

function blend(fg, bg, opacity) {
  if (opacity >= 255) return fg & 0xffffff;
  const a = Math.round(opacity * (256 / 255)), inv = 256 - a;
  return ((fg & 0xff00ff) * a + (bg & 0xff00ff) * inv >>> 8 & 0xff00ff) |
         ((fg & 0x00ff00) * a + (bg & 0x00ff00) * inv >>> 8 & 0x00ff00);
}

// Block elements have no side bearings. A font outline would leave gaps
// between solid halves and between successive cells in a divider.
const blocks = {
  '▀': (x,y,w,h) => y < (h >> 1), '▄': (x,y,w,h) => y >= (h >> 1),
  '▌': (x,y,w) => x < (w >> 1), '▐': (x,y,w) => x >= (w >> 1),
  '█': () => true, '░': (x,y) => (x + (y & 1)*2) % 4 === 0,
  '─': (x,y,w,h) => y === (h >> 1), '│': (x,y,w) => x === (w >> 1),
  '═': (x,y,w,h) => Math.abs(y - (h >> 1)) === 1,
  '║': (x,y,w) => Math.abs(x - (w >> 1)) === 1,
};

class PixelLayer {
  constructor(cols, rows, cw, ch) {
    this.cw = cw;
    this.ch = ch;
    this.size = cw * ch;
    // Windows Terminal scrolls when even the unused bits of a six-pixel
    // band extend past the viewport. Align the last run to the bottom edge
    // by starting a few whole cells earlier (20px cells -> 40px of padding).
    this.bottomPadRows = 0;
    while ((this.bottomPadRows + 1) * ch % 6) this.bottomPadRows++;
    this.mask = new Uint8Array(cols * rows);
    this.last = this.mask.slice();
    // Cell-major order makes diffing and overlay clipping inexpensive.
    this.colors = new Uint32Array(cols * rows * this.size);
    this.previous = this.colors.slice();
    this.cache = new WeakMap();
    this.fonts = new Map();
    this.nativeFonts = new Map();
    if (native) {
      this.first = new Uint32Array(this.mask.length);
      this.commands = new Float64Array(11*2048);
      this.images = new Map();
    }
  }

  begin() {
    if (!native) return;
    this.batching = true;
    this.images.clear();
    this.commandCount = 0;
    this.first.fill(0);
    this.gpuUsed = false;
  }

  flush() {
    if (!this.batching || !this.commandCount) return;
    const gpu = process.env.CCTUI_DEVICE === 'gpu' && this.commandCount >= 8;
    const used = native.compose(this.colors,this.mask,this.first,Array.from(this.images.keys()),
      this.commands.subarray(0,this.commandCount*11),this.cols,this.cw,this.ch,gpu);
    this.gpuUsed ||= used;
    this.commandCount = 0;
    this.images.clear();
    this.first.fill(0);
  }

  end() {
    this.flush();
    this.batching = false;
  }

  // When the first nontransparent pixel enters an ANSI cell, preserve
  // the existing letter or divider underneath it, without a label shadow.
  seed(screen, cell, opts = {}) {
    const { cw, ch, size, colors } = this;
    const start = cell * size;
    const c = screen.chars[cell];
    const keep = opts.keepText ?? (opts.fallbackBg == null);
    // Do not split either side of a native double-width character.
    if (keep && (c === '' || (cell % screen.width !== screen.width-1 && screen.chars[cell+1] === ''))) return false;
    const bg = opts.fallbackBg ?? screen.bg[cell];
    colors.fill(bg, start, start + size);
    this.mask[cell] = 1;
    if (!keep || !c || c === ' ') return true;
    const attr = screen.attr[cell];
    const fg = attr & 2 ? blend(screen.fg[cell], bg, 128) : screen.fg[cell];
    const block = blocks[c];
    if (block) {
      for (let y = 0; y < ch; y++) for (let x = 0; x < cw; x++) {
        if (block(x,y,cw,ch)) colors[start+y*cw+x] = fg;
      }
      return true;
    }
    const style = (attr & 1) | ((attr & 4) >> 1);
    if (!this.nativeFonts.has(style)) this.nativeFonts.set(style, labelGlyphs(cw,ch,style));
    const glyph = this.nativeFonts.get(style)(c)?.ink.raster();
    if (!glyph) {
      this.mask[cell] = 0;
      return false;
    }
    for (let y = 0; y < ch; y++) for (let x = 0; x < cw; x++) {
      const alpha = glyph.data[((y+1)*glyph.width+x+1)*4+3];
      if (alpha) colors[start+y*cw+x] = blend(fg,bg,alpha);
    }
    if (attr & 8) colors.fill(fg,start+size-2*cw,start+size-cw);
    return true;
  }

  glyphFor(scale = 1, attr = 1) {
    const style = (attr & 1) | ((attr & 4) >> 1);
    const key = style === 1 ? scale : style + '/' + scale;
    if (!this.fonts.has(key)) {
      this.fonts.set(key, labelGlyphs(Math.round(this.cw*scale),Math.round(this.ch*scale),style));
    }
    return this.fonts.get(key);
  }

  // Composite both passes over the scene. Drawing every shadow before the
  // foreground keeps neighboring letters from darkening each other.
  label(screen, text, x, y, fg, alphaScale, scale = 1, attr = 1) {
    const width = Math.round(this.cw * scale), height = Math.round(this.ch * scale);
    const glyphFor = this.glyphFor(scale,attr);
    const letters = [];
    for (const c of text) {
      const glyph = c === ' ' ? null : glyphFor(c);
      if (!glyph && c !== ' ') return false;
      letters.push(glyph);
    }
    const left = Math.floor(x), top = Math.floor(y);
    screen.pushClip(left, top, Math.ceil(x + letters.length * width / this.cw) - left, Math.ceil(y + height / this.ch) - top);
    for (const pass of ['shadow', 'ink']) {
      const opts = { silhouette: pass === 'ink' ? fg : 0x100a06, alphaScale };
      for (let i = 0; i < letters.length; i++) {
        if (letters[i]) this.blit(screen, letters[i][pass], x + (i*width-1)/this.cw, y - 1/this.ch, opts);
      }
    }
    screen.popClip();
    return true;
  }

  // A translucent, rounded backing for controls placed over busy artwork.
  plate(screen, x, y, w, color, alphaScale) {
    this.plates ??= new Map();
    if (!this.plates.has(w)) {
      const width = w * this.cw, height = this.ch;
      const data = new Uint8ClampedArray(width * height * 4);
      const radius = Math.min(width / 2, height / 4);
      for (let v = 0; v < height; v++) for (let u = 0; u < width; u++) {
        const dx = Math.max(0, radius - Math.min(u, width - 1 - u));
        const dy = Math.max(0, radius - Math.min(v, height - 1 - v));
        data[(v * width + u) * 4 + 3] = 255 * (radius + 0.5 - Math.hypot(dx, dy));
      }
      this.plates.set(w, { raster: () => ({ width, height, data }) });
    }
    this.blit(screen, this.plates.get(w), x, y, { silhouette: color, alphaScale });
  }

  blit(screen, sprite, dx, dy, opts) {
    const { cw, ch, colors, size, mask } = this;
    let raster = this.cache.get(sprite);
    if (!raster) {
      raster = sprite.raster(cw, ch);
      this.cache.set(sprite, raster);
    }
    const { width, height } = raster;
    const clip = screen.getClip();
    const ox = Math.round(dx * cw), oy = Math.round(dy * ch);
    const x0 = Math.max(clip.x, Math.floor(ox / cw));
    const y0 = Math.max(clip.y, Math.floor(oy / ch));
    const x1 = Math.min(clip.x + clip.w, Math.ceil((ox + width) / cw));
    const y1 = Math.min(clip.y + clip.h, Math.ceil((oy + height) / ch));
    const { brightness = 1, tint, silhouette, alphaScale = 1, flipX } = opts;
    const packed = packedSprite(raster, brightness, tint, silhouette);
    if (this.batching) {
      if (alphaScale<=0 || x1<=x0 || y1<=y0) return;
      this.cols=screen.width;
      // Resolve coverage now so subsequent native text knows which cells
      // contain pixels. Rust performs the actual blending in one batch.
      for (let y=y0; y<y1; y++) {
        nextCell: for (let x=x0; x<x1; x++) {
          const cell=y*screen.width+x;
          if (mask[cell]) continue;
          const left=x*cw-ox,top=y*ch-oy;
          for (let v=Math.max(0,top); v<Math.min(height,top+ch); v++) {
            const row=v*width;
            for (let u=Math.max(0,left); u<Math.min(width,left+cw); u++) {
              if ((packed[row+(flipX?width-1-u:u)]>>>24)*alphaScale<4) continue;
              if (this.seed(screen,cell,opts)) this.first[cell]=this.commandCount;
              continue nextCell;
            }
          }
        }
      }
      if (!this.images.has(packed)) this.images.set(packed,this.images.size);
      const pos=this.commandCount++*11;
      if (pos>=this.commands.length) {
        const next=new Float64Array(this.commands.length*2);
        next.set(this.commands);
        this.commands=next;
      }
      this.commands.set([this.images.get(packed),width,height,ox,oy,x0,y0,x1,y1,alphaScale,flipX?1:0],pos);
      return;
    }
    for (let y = y0; y < y1; y++) {
      cells: for (let x = x0; x < x1; x++) {
        const cell = y * screen.width + x, start = cell * size;
        const left = x * cw - ox, top = y * ch - oy;
        for (let v = Math.max(0, -top); v < ch && top + v < height; v++) {
          const row = (top + v) * width;
          for (let u = Math.max(0, -left); u < cw && left + u < width; u++) {
            const fg = packed[row + (flipX ? width - 1 - left - u : left + u)];
            const opacity = (fg >>> 24) * alphaScale;
            if (opacity < 4) continue;
            if (!mask[cell] && !this.seed(screen, cell, opts)) continue cells;
            const p = start + v * cw + u;
            colors[p] = blend(fg, colors[p], opacity);
          }
        }
      }
    }
  }

  // Trace a line along its dominant axis, distributing coverage across the
  // adjacent pixels. Input coordinates are cell centers in the current clip.
  line(screen, x0, y0, x1, y1, color, glow) {
    this.flush();
    const { cw, ch, mask, size, colors } = this;
    const clip = screen.getClip();
    const minX = clip.x * cw, minY = clip.y * ch;
    const maxX = minX + clip.w * cw, maxY = minY + clip.h * ch;
    const dx = (x1-x0)*cw, dy = (y1-y0)*ch;
    const x = (x0 + 0.5)*cw, y = (y0 + 0.5)*ch;
    const steep = Math.abs(dy) > Math.abs(dx);
    const steps = Math.max(Math.abs(dx), Math.abs(dy), 1);
    const span = glow ? 4 : 1;
    for (let i = 0; i <= steps; i++) {
      const px = x + i * dx / steps, py = y + i * dy / steps;
      for (let k = -span; k <= span; k++) {
        const u = Math.round(px) + (steep ? k : 0), v = Math.round(py) + (steep ? 0 : k);
        if (u < minX || u >= maxX || v < minY || v >= maxY) continue;
        const dist = Math.abs(steep ? u - px : v - py);
        const weight = Math.max(0, Math.min(1, 1.25 - dist), glow ? 0.42 - dist * 0.1 : 0);
        if (!weight) continue;
        const idx = Math.floor(v/ch)*screen.width + Math.floor(u/cw), start = idx*size;
        if (!mask[idx] && !this.seed(screen, idx)) continue;
        const p = start + (v % ch)*cw + u % cw;
        const old = colors[p], inv = 1 - weight;
        colors[p] = ((color >> 16)*weight + (old >> 16)*inv) << 16 |
          ((color >> 8 & 255)*weight + (old >> 8 & 255)*inv) << 8 |
          ((color & 255)*weight + (old & 255)*inv) | 0;
      }
    }
  }

  diff(screen) {
    const { colors, previous, mask, last, size, cw, ch } = this;
    const width = screen.width;
    let out = '';
    for (let y = 0; y < screen.height; y++) {
      let start = -1;
      for (let x = 0; x <= width; x++) {
        const i = y * width + x;
        let dirty = false;
        if (x < width && mask[i]) {
          dirty = screen.forceFullRedraw || !last[i];
          for (let j = i * size; !dirty && j < (i + 1) * size; j++) {
            if (colors[j] !== previous[j]) dirty = true;
          }
          if (dirty && start < 0) start = x;
        }
        if (!dirty && start >= 0) {
          const w = (x - start) * cw, pixels = new Uint32Array(w * ch);
          for (let col = start; col < x; col++) {
            const offset = (y * width + col) * size;
            for (let v = 0; v < ch; v++) {
              const p = offset + v * cw;
              pixels.set(colors.subarray(p, p + cw), v * w + (col - start) * cw);
            }
          }
          const pad = y === screen.height - 1 ? this.bottomPadRows : 0;
          out += `\x1b[${y+1-pad};${start+1}H` + encodeSixel(pixels, w, ch, pad * ch);
          start = -1;
        }
      }
    }
    last.set(mask);
    previous.set(colors);
    return out;
  }
}

module.exports = { PixelLayer, encodeSixel };
