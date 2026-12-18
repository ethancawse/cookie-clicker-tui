//! Independent dirty strips have independent palettes. Keep a sparse list of
//! occupied columns per color, so encoding never scans 256 copies of an image.
use std::fmt::Write;

#[derive(Default)]
pub struct Scratch {
    indices: Vec<u8>,
    columns: Vec<Vec<(usize, u8)>>,
}

fn run(out: &mut String, value: u8, len: usize) {
    let ch = (value + 63) as char;
    if len > 3 {
        write!(out, "!{len}{ch}").unwrap();
    } else {
        for _ in 0..len {
            out.push(ch);
        }
    }
}

impl Scratch {
    pub fn encode(&mut self, out: &mut String, pixels: &[u32], width: usize, pad: usize) {
        let mut bins = [0u16; 4096];
        let mut count = 0usize;
        self.indices.clear();
        for &p in pixels {
            let key = ((p >> 12) & 0xf00 | (p >> 8) & 0xf0 | (p >> 4) & 15) as usize;
            let bin = &mut bins[key];
            if *bin == 0 {
                count += 1;
                if count > 256 {
                    break;
                }
                *bin = count as u16;
            }
            self.indices.push((*bin - 1) as u8);
        }
        if count > 256 {
            self.indices.clear();
            self.indices.extend(pixels.iter().map(|&p| {
                let r = ((p >> 16) & 255) * 7 >> 8;
                let g = ((p >> 8) & 255) * 6 >> 8;
                let b = (p & 255) * 6 >> 8;
                (r * 36 + g * 6 + b) as u8
            }));
            count = 252;
        }
        let mut sums = [[0u32; 4]; 256];
        for (&p, &id) in pixels.iter().zip(&self.indices) {
            let totals = &mut sums[id as usize];
            totals[0] += (p >> 16) & 255;
            totals[1] += (p >> 8) & 255;
            totals[2] += p & 255;
            totals[3] += 1;
        }
        let h = pixels.len() / width;
        write!(out, "\x1bP7;1;0q\"1;1;{width};{}", h + pad).unwrap();
        for (id, &[r, g, b, n]) in sums[..count].iter().enumerate() {
            if n == 0 {
                continue;
            }
            let k = 100.0 / (255.0 * n as f64);
            let scale = |c: u32| (c as f64 * k).round() as u32;
            write!(out, "#{id};2;{};{};{}", scale(r), scale(g), scale(b)).unwrap();
        }
        if self.columns.len() < count {
            self.columns.resize_with(count, Vec::new);
        }
        // Padding before the last terminal row prevents a partial 6px
        // band from scrolling the alternate screen at odd cell heights.
        for top in (0..h + pad).step_by(6) {
            if top > 0 {
                out.push('-');
            }
            if top + 6 <= pad {
                continue;
            }
            for x in 0..width {
                for row in top.max(pad)..(top + 6).min(h + pad) {
                    let id = self.indices[(row - pad) * width + x] as usize;
                    let column = &mut self.columns[id];
                    let bit = 1 << (row - top);
                    if let Some((prev, bits)) = column.last_mut() {
                        if *prev == x {
                            *bits |= bit;
                            continue;
                        }
                    }
                    column.push((x, bit));
                }
            }
            let mut first = true;
            for (id, columns) in self.columns[..count].iter_mut().enumerate() {
                if columns.is_empty() {
                    continue;
                }
                if !first {
                    out.push('$');
                }
                first = false;
                write!(out, "#{id}").unwrap();
                let (mut pos, mut i) = (0, 0);
                while i < columns.len() {
                    let (x, bits) = columns[i];
                    run(out, 0, x - pos);
                    pos = x + 1;
                    i += 1;
                    while i < columns.len() && columns[i] == (pos, bits) {
                        pos += 1;
                        i += 1;
                    }
                    run(out, bits, pos - x);
                }
                columns.clear();
            }
        }
        out.push_str("\x1b\\");
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn red_band_and_bottom_padding() {
        let mut out = String::new();
        Scratch::default().encode(&mut out, &[0xff0000; 40], 10, 8);
        assert_eq!(out, "\x1bP7;1;0q\"1;1;10;12#0;2;100;0;0-#0!10{\x1b\\");
    }
}
