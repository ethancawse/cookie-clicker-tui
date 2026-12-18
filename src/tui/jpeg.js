'use strict';

// Small baseline 4:4:4 / 4:2:2 / 4:2:0 decoder for the installed wallpaper and store tiles.
// Unsupported JPEG layouts deliberately fall back to the theme colors.
const zig = [0,1,8,16,9,2,3,10,17,24,32,25,18,11,4,5,
  12,19,26,33,40,48,41,34,27,20,13,6,7,14,21,28,
  35,42,49,56,57,50,43,36,29,22,15,23,30,37,44,51,
  58,59,52,45,38,31,39,46,53,60,61,54,47,55,62,63];
const basis = Array.from({length: 8}, (_, x) =>
  Array.from({length: 8}, (_, k) => Math.cos((2*x + 1)*k*Math.PI/16) * (k ? 0.5 : Math.SQRT1_2/2)));

function decodeJpeg(bytes) {
  const quant = [], tables = [], channels = [];
  let pos = 2, width, height;
  const byte = () => {
    if (pos >= bytes.length) throw Error('Truncated JPEG');
    return bytes[pos++];
  };
  const word = () => byte() * 256 + byte();
  if (bytes.readUInt16BE() !== 0xffd8) throw Error('Expected JPEG');
  for (;;) {
    const marker = word();
    const end = pos + word();
    if (marker === 0xffdb) {
      while (pos < end) {
        const id = byte();
        if (id >= 4) throw Error('Unsupported quantizer');
        quant[id] = Array.from({length:64}, byte);
      }
    } else if (marker === 0xffc4) {
      while (pos < end) {
        const table = tables[byte()] = new Map();
        const counts = Array.from({length:16}, byte);
        let code = 1;
        for (const count of counts) {
          code *= 2;
          for (let i = 0; i < count; i++) table.set(code++, byte());
        }
      }
    } else if (marker === 0xffc0) {
      if (byte() !== 8) throw Error('Expected 8-bit JPEG');
      height = word(); width = word();
      if (byte() !== 3 || width * height > 4194304) throw Error('Unsupported JPEG frame');
      for (let i = 1; i <= 3; i++) {
        if (byte() !== i) throw Error('Expected YCbCr');
        const sampling = byte(), horizontal = sampling >> 4, vertical = sampling & 15;
        if (i === 1 ? ![0x11,0x21,0x22].includes(sampling) : sampling !== 0x11)
          throw Error('Unsupported JPEG sampling');
        channels.push({ q: byte(), last: 0, horizontal, vertical,
          blocks: Array.from({ length: horizontal * vertical }, () => new Float64Array(64)) });
      }
    } else if (marker === 0xffda) {
      if (byte() !== 3 || channels.length !== 3) throw Error('Expected interleaved scan');
      for (const c of channels) {
        byte();
        const spec = byte();
        c.dc = tables[spec >> 4];
        c.ac = tables[16 + (spec & 15)];
      }
      pos = end;
      break;
    }
    pos = end;
  }
  let n = 0, bits;
  function bit() {
    if (!n) {
      bits = byte();
      if (bits === 255 && byte() !== 0) throw Error('Unexpected scan marker');
      n = 8;
    }
    return bits >> --n & 1;
  }
  function symbol(table) {
    let key = 1;
    while (key < 65536) {
      key = key * 2 + bit();
      if (table.has(key)) return table.get(key);
    }
    throw Error('Bad Huffman code');
  }
  function signed(length) {
    if (!length) return 0;
    let value = 0;
    for (let i = 0; i < length; i++) value = value * 2 + bit();
    return value < (1 << (length - 1)) ? value + 1 - (1 << length) : value;
  }
  const coeff = new Float64Array(64), tmp = coeff.slice();
  function decodeBlock(c, block) {
    const q = quant[c.q];
    coeff.fill(0);
    c.last += signed(symbol(c.dc));
    coeff[0] = c.last * q[0];
    for (let k = 1; k < 64; k++) {
      const run = symbol(c.ac);
      if (!run) break;
      k += run >> 4;
      coeff[zig[k]] = signed(run & 15) * q[k];
    }
    for (let i = 0; i < 64; i++) {
      const row = i & 56, b = basis[i & 7];
      let sum = 0;
      for (let k = 0; k < 8; k++) sum += coeff[row + k] * b[k];
      tmp[i] = sum;
    }
    for (let i = 0; i < 64; i++) {
      const col = i & 7, b = basis[i >> 3];
      let sum = 0;
      for (let k = 0; k < 8; k++) sum += tmp[col + k*8] * b[k];
      block[i] = sum;
    }
  }
  const data = new Uint8ClampedArray(width * height * 4);
  // Decode one minimum coded unit at a time. Chroma has one block per
  // unit and is shared between neighboring pixels in a subsampled image.
  const [Y, Cb, Cr] = channels;
  const unitW = Y.horizontal * 8, unitH = Y.vertical * 8;
  for (let y = 0; y < height; y += unitH) for (let x = 0; x < width; x += unitW) {
    for (const c of channels) for (const block of c.blocks) decodeBlock(c, block);
    for (let dy = 0; dy < unitH && y + dy < height; dy++) for (let dx = 0; dx < unitW && x + dx < width; dx++) {
      const j = ((y + dy) * width + x + dx) * 4;
      const block = Y.blocks[(dy >> 3) * Y.horizontal + (dx >> 3)];
      const l = block[(dy & 7) * 8 + (dx & 7)] + 128;
      const chroma = Math.floor(dy / Y.vertical) * 8 + Math.floor(dx / Y.horizontal);
      const u = Cb.blocks[0][chroma], v = Cr.blocks[0][chroma];
      data[j] = l + 1.402 * v;
      data[j+1] = l - 0.344136 * u - 0.714136 * v;
      data[j+2] = l + 1.772 * u;
      data[j+3] = 255;
    }
  }
  return { width, height, data };
}
module.exports = { decodeJpeg };
