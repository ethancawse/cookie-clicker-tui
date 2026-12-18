'use strict';

/**
 * Cookie Clicker TrueColor Half-Block Sprite Cache & Compositor.
 * Decodes genuine original Cookie Clicker PNG sprites directly from the game's img/ folder,
 * performs premultiplied-alpha area downsampling, and blits them at 2x vertical resolution
 * using upper/lower half-block characters with smooth alpha compositing!
 */

const fs = require('fs');
const path = require('path');
const { decodePngFile } = require('./png');
const { rgb } = require('./screen');

function blendOver(fgR, fgG, fgB, alpha01, bgPacked) {
  if (alpha01 >= 0.995) return rgb(fgR, fgG, fgB);
  const bgR = (bgPacked >> 16) & 0xff;
  const bgG = (bgPacked >> 8) & 0xff;
  const bgB = bgPacked & 0xff;
  const inv = 1 - alpha01;
  return rgb(
    Math.round(fgR * alpha01 + bgR * inv),
    Math.round(fgG * alpha01 + bgG * inv),
    Math.round(fgB * alpha01 + bgB * inv)
  );
}

/**
 * Premultiplied-alpha box/area resampling of a rectangular region of a decoded PNG.
 * Prevents dark fringing on transparent edges and keeps pixel art crisp and vibrant!
 */
function resampleRegion(img, sx, sy, sw, sh, dstW, dstH) {
  const out = new Uint8Array(dstW * dstH * 4);
  if (!img || sw <= 0 || sh <= 0 || dstW <= 0 || dstH <= 0) return { width: dstW, height: dstH, data: out };

  const srcData = img.data;
  const imgW = img.width;
  const imgH = img.height;
  const scaleX = sw / dstW;
  const scaleY = sh / dstH;

  for (let dy = 0; dy < dstH; dy++) {
    const fy0 = sy + dy * scaleY;
    const fy1 = sy + (dy + 1) * scaleY;
    const iy0 = Math.max(0, Math.floor(fy0));
    const iy1 = Math.min(imgH - 1, Math.max(iy0, Math.ceil(fy1) - 1));

    for (let dx = 0; dx < dstW; dx++) {
      const fx0 = sx + dx * scaleX;
      const fx1 = sx + (dx + 1) * scaleX;
      const ix0 = Math.max(0, Math.floor(fx0));
      const ix1 = Math.min(imgW - 1, Math.max(ix0, Math.ceil(fx1) - 1));

      let sumR = 0, sumG = 0, sumB = 0, sumA = 0, count = 0;
      for (let py = iy0; py <= iy1; py++) {
        const rowOff = py * imgW;
        for (let px = ix0; px <= ix1; px++) {
          const idx = (rowOff + px) * 4;
          const weight = (Math.min(fx1, px + 1) - Math.max(fx0, px)) *
            (Math.min(fy1, py + 1) - Math.max(fy0, py));
          const a = (srcData[idx + 3] / 255) * weight;
          sumR += srcData[idx] * a;
          sumG += srcData[idx + 1] * a;
          sumB += srcData[idx + 2] * a;
          sumA += a;
          count += weight;
        }
      }

      const outIdx = (dy * dstW + dx) * 4;
      if (count > 0 && sumA > 0.001) {
        out[outIdx] = Math.min(255, Math.round(sumR / sumA));
        out[outIdx + 1] = Math.min(255, Math.round(sumG / sumA));
        out[outIdx + 2] = Math.min(255, Math.round(sumB / sumA));
        out[outIdx + 3] = Math.min(255, Math.round((sumA / count) * 255));
      }
    }
  }
  return { width: dstW, height: dstH, data: out };
}

/**
 * Blit an RGBA sprite onto a ScreenBuffer at (destX, destY) in half-block (2 vertical pixels per cell).
 * Smoothly alpha-blends against whatever background color is already in each cell!
 */
function blitHalfBlock(screen, sprite, destX, destY, opts = {}) {
  if (!sprite || !sprite.data) return;
  const {
    alphaScale = 1,
    brightness = 1,
    tint = null,       // [r, g, b, strength]
    silhouette = null, // packed rgb color for locked silhouettes
    fallbackBg = null,
    flipX = false,
  } = opts;

  if (screen.pixels && sprite.raster) {
    screen.pixels.blit(screen, sprite, destX, destY, opts);
    return;
  }
  destX = Math.round(destX);
  destY = Math.round(destY);
  const w = sprite.width;
  const h = sprite.height;
  const data = sprite.data;
  const rows = Math.ceil(h / 2);

  const transformRgb = (r, g, b) => {
    if (silhouette != null) {
      return [(silhouette >> 16) & 0xff, (silhouette >> 8) & 0xff, silhouette & 0xff];
    }
    let rr = r * brightness;
    let gg = g * brightness;
    let bb = b * brightness;
    if (tint) {
      const s = tint[3];
      rr = rr * (1 - s) + tint[0] * s;
      gg = gg * (1 - s) + tint[1] * s;
      bb = bb * (1 - s) + tint[2] * s;
    }
    return [
      Math.max(0, Math.min(255, Math.round(rr))),
      Math.max(0, Math.min(255, Math.round(gg))),
      Math.max(0, Math.min(255, Math.round(bb))),
    ];
  };

  for (let row = 0; row < rows; row++) {
    const sy = destY + row;
    const pyTop = row * 2;
    const pyBot = pyTop + 1;
    for (let col = 0; col < w; col++) {
      const sx = destX + col;
      const srcCol = flipX ? w - 1 - col : col;

      const idxTop = (pyTop * w + srcCol) * 4;
      const aTop = (data[idxTop + 3] / 255) * alphaScale;

      let aBot = 0;
      let idxBot = 0;
      if (pyBot < h) {
        idxBot = (pyBot * w + srcCol) * 4;
        aBot = (data[idxBot + 3] / 255) * alphaScale;
      }

      if (aTop < 0.08 && aBot < 0.08) continue;

      const curBg = fallbackBg != null ? fallbackBg : screen.getBg(sx, sy);

      const index = sy * screen.width + sx;
      const ch = fallbackBg == null ? screen.chars[index] : ' ';
      // In block mode leave lettering intact at the feathered edge of
      // moving sprites. Both halves of a wide glyph must stay together.
      if (fallbackBg == null && opts.keepText !== false) {
        if (ch === '' || (sx+1 < screen.width && screen.chars[index+1] === '')) continue;
        if (ch && !' ▀▄█'.includes(ch) && aTop + aBot < 0.85) continue;
      }
      const baseTop = ch === '▀' || ch === '█' ? screen.fg[index] : curBg;
      const baseBot = ch === '▄' || ch === '█' ? screen.fg[index] : curBg;
      let cTop = baseTop;
      if (aTop >= 0.08) {
        const [r, g, b] = transformRgb(data[idxTop], data[idxTop + 1], data[idxTop + 2]);
        cTop = blendOver(r, g, b, aTop, baseTop);
      }

      let cBot = baseBot;
      if (aBot >= 0.08) {
        const [r, g, b] = transformRgb(data[idxBot], data[idxBot + 1], data[idxBot + 2]);
        cBot = blendOver(r, g, b, aBot, baseBot);
      }

      screen.setCell(sx, sy, '▀', cTop, cBot, 0);
    }
  }
}

class SpriteAtlas {
  constructor(srcDir) {
    this.imgDir = path.join(srcDir, 'img');
    this._images = new Map();
    this._sprites = new Map();
  }

  loadImage(filename) {
    if (this._images.has(filename)) return this._images.get(filename);
    const full = path.join(this.imgDir, filename);
    if (!fs.existsSync(full)) {
      this._images.set(filename, null);
      return null;
    }
    try {
      const decoded = filename.endsWith('.jpg') ? require('./jpeg').decodeJpeg(fs.readFileSync(full)) : decodePngFile(full);
      this._images.set(filename, decoded);
      return decoded;
    } catch {
      this._images.set(filename, null);
      return null;
    }
  }

  getSprite(filename, sx, sy, sw, sh, cellsW, cellsH) {
    const key = `${filename}:${sx},${sy},${sw},${sh}->${cellsW}x${cellsH}`;
    if (this._sprites.has(key)) return this._sprites.get(key);
    const img = this.loadImage(filename);
    if (!img) return null;
    const rw = sw || img.width;
    const rh = sh || img.height;
    const sprite = resampleRegion(img, sx || 0, sy || 0, rw, rh, cellsW, cellsH * 2);
    // Keep cache bounded so memory stays tiny even after resizing
    sprite.raster = (cw, ch) => resampleRegion(img, sx || 0, sy || 0, rw, rh, Math.round(cellsW*cw), Math.round(cellsH*ch));
    if (this._sprites.size > 1200) this._sprites.clear();
    this._sprites.set(key, sprite);
    return sprite;
  }

  getFullSprite(filename, cellsW, cellsH) {
    return this.getSprite(filename, 0, 0, 0, 0, cellsW, cellsH);
  }

  // Keep the raster centered on a fixed pivot. Block mode uses a padded
  // canvas so changes smaller than a terminal row can still move the edge.
  getScaledDisc(filename, diameter, frame, pixels) {
    const key = `disc:${filename}:${diameter}:${pixels ? 'px' : frame}`;
    if (this._sprites.has(key)) return this._sprites.get(key);
    const img = this.loadImage(filename);
    if (!img) return null;
    let sprite;
    if (pixels) {
      sprite = { data: true, raster: () => resampleRegion(img, 0, 0, img.width, img.height, diameter, diameter) };
    } else {
      const zoom = frame / diameter;
      sprite = resampleRegion(img, (1-zoom)*img.width/2, (1-zoom)*img.height/2,
        img.width*zoom, img.height*zoom, frame, frame);
    }
    if (this._sprites.size > 1200) this._sprites.clear();
    this._sprites.set(key, sprite);
    return sprite;
  }

  /**
   * Slice a 48x48 icon from icons.png at [col, row].
   */
  getIcon(iconPair, cellsW = 4, cellsH = 2) {
    if (!Array.isArray(iconPair)) return null;
    const col = iconPair[0] || 0;
    const row = iconPair[1] || 0;
    return this.getSprite('icons.png', col * 48, row * 48, 48, 48, cellsW, cellsH);
  }

  /**
   * Slice a 64x64 building icon from buildings.png.
   * col 0 = unlocked color icon; col 1 = dark silhouette for locked buildings.
   */
  getClone(G, w, h) {
    const genes = G.YouCustomizer.save();
    if (this.cloneGenes !== genes) {
      const assets = ['you.png', 'youAddons.png?v=' + G.version];
      if (!assets.every(file => G.Loader.assetsLoaded.includes(file))) {
        G.Loader.Load(assets);
        return this.getFullSprite('you.png', w, h);
      }
      // The file:// canvas restriction is unnecessary for locally decoded PNGs.
      // Both assets are loaded, so the engine's compositor runs synchronously.
      const local = G.local;
      try {
        G.local = false;
        G.YouCustomizer.render();
      } finally {
        G.local = local;
      }
      const image = G.Objects.You.ctxAdd._image;
      if (!image) return this.getFullSprite('you.png', w, h);
      this._images.set('clone', image);
      for (const key of this._sprites.keys()) if (key.startsWith('clone:')) this._sprites.delete(key);
      this.cloneGenes = genes;
    }
    return this.getFullSprite('clone', w, h);
  }

  getBuildingIcon(buildingIconRow, locked = false, cellsW = 6, cellsH = 3, business = false) {
    const sx = (business ? 128 : 0) + (locked ? 64 : 0);
    const sy = (buildingIconRow || 0) * 64;
    return this.getSprite('buildings.png', sx, sy, 64, 64, cellsW, cellsH);
  }

  /**
   * Slice a 48x48 plant sprite from gardenPlants.png.
   * stageCol: 0 = seed, 1 = bud, 2 = sprout, 3 = bloom, 4 = mature.
   */
  getGardenPlant(plantRow, stageCol = 4, cellsW = 4, cellsH = 2) {
    return this.getSprite('gardenPlants.png', stageCol * 48, plantRow * 48, 48, 48, cellsW, cellsH);
  }

  /**
   * Slice a 96x96 frame from dragon.png or santa.png.
   */
  getDragonFrame(frame, cellsW = 8, cellsH = 4) {
    return this.getSprite('dragon.png', Math.max(0, Math.min(8, frame || 0)) * 96, 0, 96, 96, cellsW, cellsH);
  }

  getSantaFrame(frame, cellsW = 8, cellsH = 4) {
    return this.getSprite('santa.png', Math.max(0, Math.min(14, frame || 0)) * 96, 0, 96, 96, cellsW, cellsH);
  }

  /**
   * Rotate a sprite region by `angleRad` (quantized to 36 angles and cached) for orbiting cursors!
   */
  getRotatedSprite(filename, sx, sy, sw, sh, cellsW, cellsH, angleRad) {
    const steps = 36;
    const norm = ((angleRad % (Math.PI * 2)) + Math.PI * 2) % (Math.PI * 2);
    const step = Math.round((norm / (Math.PI * 2)) * steps) % steps;
    const key = `rot:${filename}:${sx},${sy},${sw},${sh}->${cellsW}x${cellsH}@${step}`;
    if (this._sprites.has(key)) return this._sprites.get(key);

    const img = this.loadImage(filename);
    if (!img) return null;
    const rw = sw || img.width;
    const rh = sh || img.height;
    const rotate = (dstW, dstH) => {
      const out = new Uint8Array(dstW * dstH * 4);

      const a = (step / steps) * Math.PI * 2;
      const cos = Math.cos(-a);
      const sin = Math.sin(-a);
      const cx = (dstW - 1) / 2;
      const cy = (dstH - 1) / 2;
      const scx = sx + rw / 2;
      const scy = sy + rh / 2;
      const scaleX = rw / dstW;
      const scaleY = rh / dstH;

      for (let dy = 0; dy < dstH; dy++) {
        for (let dx = 0; dx < dstW; dx++) {
          // Supersample 2x2 subpixels per output pixel for smooth crisp rotation!
          let sumR = 0, sumG = 0, sumB = 0, sumA = 0;
          for (let oy = -0.25; oy <= 0.25; oy += 0.5) {
            for (let ox = -0.25; ox <= 0.25; ox += 0.5) {
              const rx = (dx + ox - cx) * scaleX;
              const ry = (dy + oy - cy) * scaleY;
              const ux = Math.floor(scx + rx * cos - ry * sin);
              const uy = Math.floor(scy + rx * sin + ry * cos);
              if (ux >= sx && ux < sx + rw && uy >= sy && uy < sy + rh) {
                const idx = (uy * img.width + ux) * 4;
                const al = img.data[idx + 3] / 255;
                sumR += img.data[idx] * al;
                sumG += img.data[idx + 1] * al;
                sumB += img.data[idx + 2] * al;
                sumA += al;
              }
            }
          }
          const outIdx = (dy * dstW + dx) * 4;
          if (sumA > 0.01) {
            out[outIdx] = Math.min(255, Math.round(sumR / sumA));
            out[outIdx + 1] = Math.min(255, Math.round(sumG / sumA));
            out[outIdx + 2] = Math.min(255, Math.round(sumB / sumA));
            out[outIdx + 3] = Math.min(255, Math.round((sumA / 4) * 255));
          }
        }
      }

      return { width: dstW, height: dstH, data: out };
    };
    const sprite = rotate(Math.ceil(cellsW), Math.ceil(cellsH * 2));
    sprite.raster = (cw, ch) => rotate(Math.round(cellsW * cw), Math.round(cellsH * ch));
    if (this._sprites.size > 1400) this._sprites.clear();
    this._sprites.set(key, sprite);
    return sprite;
  }

  getBrokenCookieFrame(frame, cellsW = 24, cellsH = 12) {
    return this.getSprite('brokenCookie.png', Math.max(0, Math.min(9, frame || 0)) * 256, 0, 256, 256, cellsW, cellsH);
  }
}

module.exports = {
  SpriteAtlas,
  blitHalfBlock,
  resampleRegion,
  blendOver,
};
