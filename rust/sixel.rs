//! Independent dirty strips have independent palettes. Keep a sparse list of
//! occupied columns per color, so encoding never scans 256 copies of an image.
use std::fmt::Write;

// Outside RGB24 and the full 256-entry Sixel palette, respectively.
pub(crate) const TRANSPARENT: u32 = 1 << 24;
const SKIP: u16 = u16::MAX;

#[derive(Default)]
pub struct Scratch {
    indices: Vec<u16>,
    colors: Vec<u16>,
    totals: Vec<[u32; 4]>,
    by_key: Vec<u32>,
    edges: Vec<[u16; 2]>,
    // A strip is at most 16384 * 64 pixels wide. Pack x and its six dots
    // together rather than writing a padded 16-byte tuple per color column.
    columns: Vec<Vec<u32>>,
}

// Give near-neutral gradients their own bins before partitioning the rest.
// At most 106 RGB444 bins have channels within one step of one another.
// This keeps colored sprites from tinting unrelated shadows and lettering.
fn fit_palette(colors: &mut [u16], ids: &mut [u16; 4096]) {
    let mut reserved = 0;
    for i in 0..colors.len() {
        let key = colors[i];
        let (r, g, b) = (key >> 8, (key >> 4) & 15, key & 15);
        if r.max(g).max(b) - r.min(g).min(b) <= 1 {
            ids[key as usize] = reserved as u16;
            colors.swap(reserved, i);
            reserved += 1;
        }
    }
    split_palette(&mut colors[reserved..], reserved as u16, 256 - reserved, ids);
}

// Median cut over occupied bins rather than every pixel in a wide strip.
fn split_palette(colors: &mut [u16], first: u16, slots: usize, ids: &mut [u16; 4096]) {
    if colors.len() <= slots {
        for (i, &key) in colors.iter().enumerate() {
            ids[key as usize] = first + i as u16;
        }
        return;
    }
    if slots == 1 {
        for &key in colors.iter() {
            ids[key as usize] = first;
        }
        return;
    }
    let mut lo = [15; 3];
    let mut hi = [0; 3];
    for &key in colors.iter() {
        for c in 0..3 {
            let v = (key >> (4 * c)) & 15;
            lo[c] = lo[c].min(v);
            hi[c] = hi[c].max(v);
        }
    }
    let axis = (0..3).max_by_key(|&c| hi[c] - lo[c]).unwrap();
    let left = slots / 2;
    let mid = colors.len() * left / slots;
    colors.select_nth_unstable_by_key(mid, |key| (key >> (4 * axis)) & 15);
    let (a, b) = colors.split_at_mut(mid);
    split_palette(a, first, left, ids);
    split_palette(b, first + left as u16, slots - left, ids);
}

// Palette IDs, channel percentages and most repeat counts fit in three
// digits. Avoid the formatting machinery for every gap in a sparse band.
#[inline]
fn decimal(out: &mut String, n: usize) {
    if n >= 1000 {
        write!(out, "{n}").unwrap();
        return;
    }
    if n >= 100 {
        out.push((b'0' + (n / 100) as u8) as char);
    }
    if n >= 10 {
        out.push((b'0' + (n / 10 % 10) as u8) as char);
    }
    out.push((b'0' + (n % 10) as u8) as char);
}

// Color changes leave the pen in place. Sweep left to right and connect
// each new plane to the closest available end, even across long gaps.
// Start events precede end events at a column: two colors sharing that
// column must never be joined. Each plane can have one link each way.
fn chain_planes(planes: &[Vec<u32>], edges: &mut Vec<[u16; 2]>, width: usize) -> ([u16; 256], [bool; 256]) {
    edges.clear();
    edges.resize(width, [SKIP; 2]);
    let mut starts = [SKIP; 256];
    let mut next = [SKIP; 256];
    let mut linked = [false; 256];
    for (id, plane) in planes.iter().enumerate() {
        let Some(&first) = plane.first() else { continue };
        let last = plane[plane.len() - 1];
        starts[id] = std::mem::replace(&mut edges[(first >> 6) as usize][0], id as u16);
        next[id] = std::mem::replace(&mut edges[(last >> 6) as usize][1], id as u16);
    }
    let mut free = SKIP;
    for &[mut start, mut end] in edges.iter() {
        while start != SKIP && free != SKIP {
            next[free as usize] = start;
            linked[start as usize] = true;
            free = starts[free as usize];
            start = starts[start as usize];
        }
        while end != SKIP {
            let id = end as usize;
            // This start event is consumed, so reuse its link for the stack.
            starts[id] = free;
            free = end;
            end = std::mem::replace(&mut next[id], SKIP);
        }
    }
    (next, linked)
}

// Short skips dominate sparse planes. Preformat them once, including
// the literal forms for which a repeat command wouldn't save any space.
static GAPS: [&str; 100] = {
    const BYTES: [[u8; 4]; 100] = {
        let mut codes = [[b'?'; 4]; 100];
        let mut n = 4;
        while n < codes.len() {
            codes[n][0] = b'!';
            if n >= 10 {
                codes[n][1] = b'0' + (n / 10) as u8;
            }
            codes[n][if n < 10 { 1 } else { 2 }] = b'0' + (n % 10) as u8;
            n += 1;
        }
        codes
    };
    let mut gaps = [""; 100];
    let mut n = 1;
    while n < gaps.len() {
        let len = if n < 4 { n } else if n < 10 { 3 } else { 4 };
        gaps[n] = match std::str::from_utf8(BYTES[n].split_at(len).0) {
            Ok(s) => s,
            Err(_) => unreachable!(),
        };
        n += 1;
    }
    gaps
};

fn emit_plane(out: &mut String, columns: &[u32], mut pos: usize) -> usize {
    let mut i = 0;
    while i < columns.len() {
        let entry = columns[i];
        let x = (entry >> 6) as usize;
        let gap = x - pos;
        if gap < GAPS.len() {
            out.push_str(GAPS[gap]);
        } else {
            out.push('!');
            decimal(out, gap);
            out.push('?');
        }
        let ch = ((entry & 63) as u8 + 63) as char;
        i += 1;
        pos = x + 1;
        if i < columns.len() && columns[i] == entry + 64 {
            let mut next = entry + 128;
            i += 1;
            while i < columns.len() && columns[i] == next {
                next += 64;
                i += 1;
            }
            pos = (next >> 6) as usize;
            match pos - x {
                2 => out.push(ch),
                3 => {
                    out.push(ch);
                    out.push(ch);
                }
                n => {
                    out.push('!');
                    decimal(out, n);
                }
            }
        }
        out.push(ch);
    }
    pos
}

impl Scratch {
    /// `shown` is column-major, in Sixel RGB percentages. Keep it distinct
    /// from the source delta: palette fitting must see exactly the same input
    /// even when some of the fitted colors will not need to be transmitted.
    pub fn encode(&mut self, out: &mut String, pixels: &[u32], width: usize, pad: usize, shown: &mut [u32]) {
        let mut bins = [SKIP; 4096];
        self.colors.clear();
        // Reset only occupied bins below; the workspace is reused across strips.
        self.totals.resize(4096, [0; 4]);
        if self.indices.len() < pixels.len() {
            self.indices.resize(pixels.len(), SKIP);
        }
        for (&p, index) in pixels.iter().zip(&mut self.indices) {
            if p == TRANSPARENT {
                *index = SKIP;
                continue;
            }
            let key = ((p >> 12) & 0xf00 | (p >> 8) & 0xf0 | (p >> 4) & 15) as u16;
            *index = key;
            let bin = &mut bins[key as usize];
            let totals = &mut self.totals[key as usize];
            if *bin == SKIP {
                *bin = self.colors.len() as u16;
                self.colors.push(key);
                *totals = [0; 4];
            }
            totals[0] += (p >> 16) & 255;
            totals[1] += (p >> 8) & 255;
            totals[2] += p & 255;
            totals[3] += 1;
        }
        let count = self.colors.len().min(256);
        if count == 0 {
            return;
        }
        // Accumulate once per occupied bin, not once per source pixel.
        if self.colors.len() > count {
            fit_palette(&mut self.colors, &mut bins);
        }
        let mut sums = [[0u32; 4]; 256];
        for &key in &self.colors {
            let sum = &mut sums[bins[key as usize] as usize];
            let totals = &self.totals[key as usize];
            for c in 0..4 {
                sum[c] += totals[c];
            }
        }
        let h = pixels.len() / width;
        let mut palette = [0u32; 256];
        for (color, &[r, g, b, n]) in palette.iter_mut().zip(&sums[..count]) {
            let k = 100.0 / (255.0 * n as f64);
            let percent = |c: u32| (c as f64 * k).round() as u32;
            *color = percent(r) << 16 | percent(g) << 8 | percent(b);
        }
        // One lookup per dot for the plane and its actual terminal color.
        // Only occupied keys can be read, so stale entries need no clearing.
        self.by_key.resize(4096, 0);
        for &key in &self.colors {
            let id = bins[key as usize] as usize;
            self.by_key[key as usize] = ((id as u32) << 24) | palette[id];
        }
        let mut registers = [SKIP; 256];
        let mut next_register = 0;
        let mut band = 0;
        if self.columns.len() < count {
            self.columns.resize_with(count, Vec::new);
        }
        // Padding before the last terminal row prevents a partial 6px
        // band from scrolling the alternate screen at odd cell heights.
        for top in (pad / 6 * 6..h + pad).step_by(6) {
            let start = top.max(pad);
            let end = (top + 6).min(h + pad);
            for (x, history) in shown.chunks_exact_mut(h).enumerate() {
                for row in start..end {
                    let key = self.indices[(row - pad) * width + x];
                    if key == SKIP {
                        continue;
                    }
                    let entry = self.by_key[key as usize];
                    let color = entry & 0xffffff;
                    let old = &mut history[row - pad];
                    if *old == color {
                        continue;
                    }
                    *old = color;
                    let column = &mut self.columns[(entry >> 24) as usize];
                    let bit = 1 << (row - top);
                    if let Some(prev) = column.last_mut() {
                        if *prev >> 6 == x as u32 {
                            *prev |= bit;
                            continue;
                        }
                    }
                    column.push((x as u32) << 6 | bit);
                }
            }
            let mut first = true;
            let planes = &mut self.columns[..count];
            let (links, linked) = chain_planes(planes, &mut self.edges, width);
            for root in 0..count {
                if linked[root] || planes[root].is_empty() {
                    continue;
                }
                if first {
                    if next_register == 0 {
                        write!(out, "\x1bP7;1;0q\"1;1;{width};{}", h + pad).unwrap();
                    }
                    while band < top {
                        out.push('-');
                        band += 6;
                    }
                    first = false;
                } else {
                    out.push('$');
                }
                let mut pos = 0;
                let mut plane = root as u16;
                while plane != SKIP {
                    let id = plane as usize;
                    let columns = &mut planes[id];
                    // Defining a register selects it without moving the pen.
                    out.push('#');
                    if registers[id] == SKIP {
                        registers[id] = next_register;
                        decimal(out, next_register as usize);
                        next_register += 1;
                        out.push_str(";2");
                        for shift in [16, 8, 0] {
                            out.push(';');
                            decimal(out, ((palette[id] >> shift) & 255) as usize);
                        }
                    } else {
                        decimal(out, registers[id] as usize);
                    }
                    pos = emit_plane(out, columns, pos);
                    columns.clear();
                    plane = links[id];
                }
            }
        }
        if next_register != 0 {
            out.push_str("\x1b\\");
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn busy_strip_keeps_cool_gray_separate_from_sprite_colors() {
        // Both the gray and purple fall in the same coarse RGB cube bucket.
        let mut pixels = vec![0x505660, 0x6a567c];
        pixels.extend((0..256).map(|i| ((i >> 4) << 20) | ((i & 15) << 12) | 0xf0));
        let mut out = String::new();
        Scratch::default().encode(&mut out, &pixels, pixels.len(), 0, &mut vec![TRANSPARENT; pixels.len()]);
        assert!(out.contains(";2;31;34;38@"), "the gray shadow must retain its hue");
    }

    #[test]
    fn chained_planes_preserve_gaps_and_overlapping_columns() {
        let t = TRANSPARENT;
        let pixels = [0xff0000, t, 0x00ff00, 0x0000ff, 0xff0000, t, t, 0xffffff];
        let mut out = String::new();
        Scratch::default().encode(&mut out, &pixels, 4, 0, &mut [t; 8]);
        // Blue and white both occupy column 3; exactly one can follow green.
        assert!(out.ends_with("#0;2;100;0;0B#1;2;0;100;0?@#2;2;100;100;100A$#3;2;0;0;100???@\x1b\\"));
    }

    #[test]
    fn long_jumps_continue_from_the_nearest_finished_plane() {
        let mut pixels = [TRANSPARENT; 32];
        pixels[0] = 0xff0000;
        pixels[1..4].fill(0x00ff00);
        pixels[4] = 0xff0000;
        pixels[15] = 0x0000ff;
        pixels[30..].fill(0xffffff);
        let mut out = String::new();
        Scratch::default().encode(&mut out, &pixels, 32, 0, &mut [TRANSPARENT; 32]);
        // Red ends one column later than green and therefore leads into
        // blue. Green must rewind because it overlaps the red span.
        assert!(out.ends_with("#0;2;100;0;0@???@#1;2;0;0;100!10?@#2;2;100;100;100!14?@@$#3;2;0;100;0?@@@\x1b\\"));
    }

    #[test]
    fn long_transparent_gaps_keep_their_exact_width() {
        let mut pixels = vec![TRANSPARENT; 1500];
        for x in [0, 10, 111, 1499] {
            pixels[x] = 0xffffff;
        }
        let mut out = String::new();
        Scratch::default().encode(&mut out, &pixels, pixels.len(), 0, &mut [TRANSPARENT; 1500]);
        assert!(out.ends_with("#0;2;100;100;100@!9?@!100?@!1387?@\x1b\\"));
    }

    #[test]
    fn red_band_and_bottom_padding() {
        let mut out = String::new();
        Scratch::default().encode(&mut out, &[0xff0000; 40], 10, 8, &mut [TRANSPARENT; 40]);
        assert_eq!(out, "\x1bP7;1;0q\"1;1;10;12-#0;2;100;0;0!10{\x1b\\");
    }
}
