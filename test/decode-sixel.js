'use strict';

const assert = require('node:assert/strict');

// Independent reader for the subset emitted by ScreenBuffer. Decode the actual
// terminal stream so visual tests include palette reduction, RLE and placement.
function decodeSixel(stream, cols, rows, cw, ch) {
  const result = new Uint32Array(cols * rows * cw * ch).fill(0xffffffff);
  const pattern = /\x1b\[(\d+);(\d+)H\x1bP7;1;0q"1;1;(\d+);(\d+)(.*?)\x1b\\/gs;
  for (const [, top, left, w, h, data] of stream.matchAll(pattern)) {
    const palette = [];
    let x = 0, y = 0, idx;
    // The terminal checks each full six-pixel band, even if its final
    // bits are clear. Raster attributes alone do not constrain scrolling.
    const bands = 1 + (data.match(/-/g) || []).length;
    const remaining = (rows - Number(top) + 1) * ch;
    assert(bands * 6 <= remaining, `Sixel at row ${top} needs ${bands * 6}px, only ${remaining}px remain`);
    assert.equal(bands, Math.ceil(+h / 6));
    assert.equal(+w % cw, 0);
    assert(+top <= rows && +left - 1 + w/cw <= cols);
    for (const [token, id, r, g, b, repeat, symbol] of data.matchAll(/#(\d+)(?:;2;(\d+);(\d+);(\d+))?|(?:!(\d+))?([?-~])|[-$]/g)) {
      if (id !== undefined) {
        idx = +id;
        if (r !== undefined) {
          palette[idx] = Math.round(r * 2.55) << 16 | Math.round(g * 2.55) << 8 | Math.round(b * 2.55);
        }
      } else if (token === '-') {
        x = 0; y += 6;
      } else if (token === '$') x = 0;
      else {
        const bits = symbol.charCodeAt(0) - 63;
        const stop = x + Number(repeat || 1);
        assert(stop <= +w && palette[idx] !== undefined);
        for (; x < stop; x++) {
          const col = (left - 1) + Math.floor(x / cw);
          for (let n = 0; n < 6; n++) {
            if (bits & (1 << n)) {
              assert(y + n < +h);
              const py = (top - 1) * ch + y + n;
              const cell = Math.floor(py / ch) * cols + col;
              result[cell * ch * cw + (py % ch) * cw + x % cw] = palette[idx];
            }
          }
        }
      }
    }
  }
  assert.equal([...stream.matchAll(pattern)].length, (stream.match(/\x1bP/g) || []).length,
    'Unrecognized graphics command');
  return result;
}

module.exports = { decodeSixel };
