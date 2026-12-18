'use strict';

/**
 * Zero-dependency Pure-JS PNG Decoder (uses Node built-in zlib).
 * Supports 1/2/4/8-bit grayscale, RGB, indexed palette (PLTE + tRNS),
 * grayscale+alpha, RGBA, and all 5 PNG scanline filters (None/Sub/Up/Avg/Paeth).
 */

const fs = require('fs');
const zlib = require('zlib');

const PNG_SIG = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);

function paethPredictor(a, b, c) {
  const p = a + b - c;
  const pa = Math.abs(p - a);
  const pb = Math.abs(p - b);
  const pc = Math.abs(p - c);
  if (pa <= pb && pa <= pc) return a;
  if (pb <= pc) return b;
  return c;
}

function decodePngBuffer(buf) {
  if (!buf || buf.length < 33 || !buf.subarray(0, 8).equals(PNG_SIG)) {
    throw new Error('Invalid PNG header');
  }

  let width = 0;
  let height = 0;
  let bitDepth = 8;
  let colorType = 6;
  let interlace = 0;
  let palette = null;
  let trns = null;
  const idatChunks = [];

  let offset = 8;
  while (offset + 12 <= buf.length) {
    const len = buf.readUInt32BE(offset);
    const type = buf.toString('ascii', offset + 4, offset + 8);
    const dataStart = offset + 8;
    const dataEnd = dataStart + len;
    if (dataEnd > buf.length) break;

    if (type === 'IHDR') {
      width = buf.readUInt32BE(dataStart);
      height = buf.readUInt32BE(dataStart + 4);
      bitDepth = buf[dataStart + 8];
      colorType = buf[dataStart + 9];
      interlace = buf[dataStart + 12];
    } else if (type === 'PLTE') {
      palette = buf.subarray(dataStart, dataEnd);
    } else if (type === 'tRNS') {
      trns = buf.subarray(dataStart, dataEnd);
    } else if (type === 'IDAT') {
      idatChunks.push(buf.subarray(dataStart, dataEnd));
    } else if (type === 'IEND') {
      break;
    }
    offset = dataEnd + 4; // skip CRC
  }

  if (width <= 0 || height <= 0 || interlace !== 0) {
    throw new Error(`Unsupported PNG (${width}x${height}, interlace=${interlace})`);
  }

  const channelsMap = { 0: 1, 2: 3, 3: 1, 4: 2, 6: 4 };
  const channels = channelsMap[colorType];
  if (!channels) throw new Error(`Unsupported PNG colorType=${colorType}`);

  const raw = zlib.inflateSync(Buffer.concat(idatChunks));
  const bitsPerPixel = channels * bitDepth;
  const bpp = Math.max(1, Math.ceil(bitsPerPixel / 8));
  const stride = Math.ceil((width * bitsPerPixel) / 8);

  const recon = new Uint8Array(height * stride);
  let srcOff = 0;
  for (let y = 0; y < height; y++) {
    const filter = raw[srcOff++];
    const rowOff = y * stride;
    const prevOff = (y - 1) * stride;
    for (let x = 0; x < stride; x++) {
      const val = raw[srcOff++];
      const a = x >= bpp ? recon[rowOff + x - bpp] : 0;
      const b = y > 0 ? recon[prevOff + x] : 0;
      const c = x >= bpp && y > 0 ? recon[prevOff + x - bpp] : 0;
      let out;
      if (filter === 0) out = val;
      else if (filter === 1) out = (val + a) & 0xff;
      else if (filter === 2) out = (val + b) & 0xff;
      else if (filter === 3) out = (val + ((a + b) >> 1)) & 0xff;
      else if (filter === 4) out = (val + paethPredictor(a, b, c)) & 0xff;
      else out = val;
      recon[rowOff + x] = out;
    }
  }

  const rgba = new Uint8Array(width * height * 4);
  const trnsGray = colorType === 0 && trns && trns.length >= 2 ? trns.readUInt16BE(0) : -1;
  const trnsR = colorType === 2 && trns && trns.length >= 6 ? trns.readUInt16BE(0) : -1;
  const trnsG = colorType === 2 && trns && trns.length >= 6 ? trns.readUInt16BE(2) : -1;
  const trnsB = colorType === 2 && trns && trns.length >= 6 ? trns.readUInt16BE(4) : -1;

  for (let y = 0; y < height; y++) {
    const rowOff = y * stride;
    for (let x = 0; x < width; x++) {
      const dst = (y * width + x) * 4;
      if (colorType === 3) {
        // Indexed palette (1, 2, 4, or 8 bit)
        let idx = 0;
        if (bitDepth === 8) {
          idx = recon[rowOff + x];
        } else {
          const ppb = 8 / bitDepth;
          const byte = recon[rowOff + Math.floor(x / ppb)];
          const shift = 8 - bitDepth * ((x % ppb) + 1);
          idx = (byte >> shift) & ((1 << bitDepth) - 1);
        }
        const pOff = idx * 3;
        rgba[dst] = palette && pOff + 2 < palette.length ? palette[pOff] : 0;
        rgba[dst + 1] = palette && pOff + 2 < palette.length ? palette[pOff + 1] : 0;
        rgba[dst + 2] = palette && pOff + 2 < palette.length ? palette[pOff + 2] : 0;
        rgba[dst + 3] = trns && idx < trns.length ? trns[idx] : 255;
      } else if (colorType === 6) {
        const s = rowOff + x * 4;
        rgba[dst] = recon[s];
        rgba[dst + 1] = recon[s + 1];
        rgba[dst + 2] = recon[s + 2];
        rgba[dst + 3] = recon[s + 3];
      } else if (colorType === 2) {
        const s = rowOff + x * 3;
        const r = recon[s], g = recon[s + 1], b = recon[s + 2];
        rgba[dst] = r;
        rgba[dst + 1] = g;
        rgba[dst + 2] = b;
        rgba[dst + 3] = r === trnsR && g === trnsG && b === trnsB ? 0 : 255;
      } else if (colorType === 4) {
        const s = rowOff + x * 2;
        const v = recon[s];
        rgba[dst] = v;
        rgba[dst + 1] = v;
        rgba[dst + 2] = v;
        rgba[dst + 3] = recon[s + 1];
      } else if (colorType === 0) {
        let v = 0;
        if (bitDepth === 8) {
          v = recon[rowOff + x];
        } else {
          const ppb = 8 / bitDepth;
          const byte = recon[rowOff + Math.floor(x / ppb)];
          const shift = 8 - bitDepth * ((x % ppb) + 1);
          const rawV = (byte >> shift) & ((1 << bitDepth) - 1);
          v = Math.round((rawV / ((1 << bitDepth) - 1)) * 255);
        }
        rgba[dst] = v;
        rgba[dst + 1] = v;
        rgba[dst + 2] = v;
        rgba[dst + 3] = v === trnsGray ? 0 : 255;
      }
    }
  }

  return { width, height, data: rgba };
}

function decodePngFile(filePath) {
  return decodePngBuffer(fs.readFileSync(filePath));
}

module.exports = { decodePngBuffer, decodePngFile };
