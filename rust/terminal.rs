use crate::sixel::Scratch;
use base64::{engine::general_purpose::STANDARD, Engine};
use rayon::prelude::*;
use std::{fmt::Write, ops::Range, sync::LazyLock};

/// Pixel cell dimensions come from the terminal's cell-size report. Kitty
/// placements need an unused contiguous range of image IDs starting at `base`.
#[derive(Clone, Copy)]
pub enum Graphics {
    Text,
    Sixel { cw: u32, ch: u32 },
    Kitty { cw: u32, ch: u32, base: u32 },
}

/// One element per terminal cell. Zero codepoints continue a wide glyph;
/// negative colors select terminal defaults. A nonzero mask replaces text
/// with the corresponding cell-major RGB pixels. Text uses empty pixel arrays.
#[derive(Clone, Copy)]
pub struct Frame<'a> {
    pub codes: &'a [u32],
    pub fg: &'a [i32],
    pub bg: &'a [i32],
    pub attrs: &'a [u8],
    pub mask: &'a [u8],
    pub pixels: &'a [u32],
}

#[derive(Copy, Clone, Default, PartialEq)]
struct Cell {
    cp: u32,
    fg: i32,
    bg: i32,
    attr: u8,
}

fn color(out: &mut String, c: i32, fg: bool) {
    let base = if fg { 30 } else { 40 };
    if c < 0 {
        write!(out, "\x1b[{}m", base + 9).unwrap();
    } else {
        write!(
            out,
            "\x1b[{};2;{};{};{}m",
            base + 8,
            (c >> 16) & 255,
            (c >> 8) & 255,
            c & 255
        )
        .unwrap();
    }
}

fn begin(out: &mut String) {
    if out.is_empty() {
        out.push_str("\x1b[?2026h");
    }
}

static POOL: LazyLock<Option<rayon::ThreadPool>> = LazyLock::new(|| {
    let threads = std::thread::available_parallelism().ok()?.get().min(6);
    if threads < 2 {
        return None;
    }
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .thread_name(|i| format!("tui-encode-{i}"))
        .build()
        .ok()
});

#[derive(Default)]
struct Strip {
    runs: Vec<Range<usize>>,
    pixels: Vec<u32>,
    codec: Scratch,
    out: String,
}

pub struct Terminal {
    w: usize,
    h: usize,
    cw: usize,
    ch: usize,
    pad: usize,
    text: Vec<Cell>,
    previous: Vec<u32>,
    visible: Vec<u8>,
    strips: Vec<Strip>,
    kitty_base: u32,
    images: Vec<bool>,
    rgba: Vec<u8>,
}

impl Terminal {
    pub fn new(width: u32, height: u32, mode: Graphics) -> Result<Self, &'static str> {
        let (w, h) = (width as usize, height as usize);
        let (cw, ch, kitty_base) = match mode {
            Graphics::Text => (0, 0, 0),
            Graphics::Sixel { cw, ch } => (cw as usize, ch as usize, 0),
            Graphics::Kitty { base: 0, .. } => return Err("Kitty IDs start at one"),
            Graphics::Kitty { cw, ch, base } => (cw as usize, ch as usize, base),
        };
        if !(1..=16384).contains(&w)
            || !(1..=16384).contains(&h)
            || w * h > 2_000_000
            || cw > 64
            || ch > 128
            || (!matches!(mode, Graphics::Text) && (cw == 0 || ch == 0))
            || w * h > 16_777_216 / (cw * ch).max(1)
        {
            return Err("Unsupported terminal size");
        }
        let rows = if matches!(mode, Graphics::Sixel { .. }) {
            h
        } else {
            0
        };
        let pad = if rows == 0 {
            0
        } else {
            // The final 6px band must not cause the alternate screen to scroll.
            (1..=h.min(6))
                .find(|&n| n * ch % 6 == 0)
                .ok_or("Not enough rows for a Sixel band")?
                - 1
        };
        let tiles = if kitty_base == 0 {
            0
        } else {
            w.div_ceil(8) * h.div_ceil(3)
        };
        if tiles > 0 && kitty_base.checked_add(tiles as u32 - 1).is_none() {
            return Err("Kitty image ID overflow");
        }
        Ok(Self {
            w,
            h,
            cw,
            ch,
            pad,
            text: vec![Cell::default(); w * h],
            previous: vec![0; w * h * cw * ch],
            visible: vec![0; if cw == 0 { 0 } else { w * h }],
            strips: (0..rows).map(|_| Strip::default()).collect(),
            kitty_base,
            images: vec![false; tiles],
            rgba: Vec::new(),
        })
    }

    /// Delete only this renderer's placements before resizing or leaving the screen.
    pub fn clear_images(&mut self) -> String {
        let mut out = String::new();
        for (id, active) in self.images.iter_mut().enumerate() {
            if *active {
                delete(&mut out, self.kitty_base + id as u32);
                *active = false;
            }
        }
        out
    }

    /// Replace `out` with one synchronized update, empty when nothing changed.
    /// Pass `full` on first paint and after any external terminal invalidation.
    pub fn frame(
        &mut self,
        input: Frame<'_>,
        full: bool,
        out: &mut String,
    ) -> Result<(), &'static str> {
        let Frame {
            codes,
            fg,
            bg,
            attrs,
            mask,
            pixels,
        } = input;
        let n = self.w * self.h;
        out.clear();
        if [codes.len(), fg.len(), bg.len(), attrs.len()]
            .iter()
            .any(|&len| len != n)
            || pixels.len() != self.previous.len()
            || mask.len() != self.visible.len()
        {
            return Err("Inconsistent frame dimensions");
        }
        if full {
            begin(out);
            out.push_str("\x1b[0m\x1b[2J\x1b[H");
        }
        let (mut x, mut y, mut f, mut b, mut a) = (usize::MAX, usize::MAX, -2, -2, 255);
        for i in 0..n {
            if self.cw != 0 && mask[i] != 0 {
                continue;
            }
            let c = Cell {
                cp: codes[i],
                fg: fg[i],
                bg: bg[i],
                attr: attrs[i],
            };
            if !full && (self.cw == 0 || self.visible[i] == 0) && c == self.text[i] {
                continue;
            }
            self.text[i] = c;
            if c.cp == 0 {
                continue;
            }
            begin(out);
            let (col, row) = (i % self.w, i / self.w);
            if x != col || y != row {
                write!(out, "\x1b[{};{}H", row + 1, col + 1).unwrap();
                y = row;
            }
            if c.attr != a {
                out.push_str("\x1b[0m");
                for (flag, style) in [(1, 1), (2, 2), (4, 3), (8, 4)] {
                    if c.attr & flag != 0 {
                        write!(out, "\x1b[{style}m").unwrap();
                    }
                }
                a = c.attr;
                f = -2;
                b = -2;
            }
            if f != c.fg {
                f = c.fg;
                color(out, f, true);
            }
            if b != c.bg {
                b = c.bg;
                color(out, b, false);
            }
            out.push(
                char::from_u32(c.cp)
                    .filter(|c| !c.is_control())
                    .unwrap_or(' '),
            );
            x = col + 1 + usize::from(col + 1 < self.w && codes[i + 1] == 0);
        }
        if self.cw != 0 {
            if self.kitty_base > 0 {
                self.kitty(out, mask, pixels, full);
            } else {
                self.sixel(out, mask, pixels, full);
            }
            self.visible.copy_from_slice(mask);
        }
        if !out.is_empty() {
            out.push_str("\x1b[0m\x1b[?2026l");
        }
        Ok(())
    }

    fn sixel(&mut self, out: &mut String, mask: &[u8], pixels: &[u32], full: bool) {
        let (w, h, cw, ch, pad) = (self.w, self.h, self.cw, self.ch, self.pad);
        let size = cw * ch;
        let (mut dirty, mut rows) = (0, 0);
        // Diff first: a static screen or a blinking cursor never wakes worker threads.
        for (y, row) in self.strips.iter_mut().enumerate() {
            row.runs.clear();
            let mut start = None;
            for x in 0..w {
                let i = y * w + x;
                if mask[i] != 0 {
                    let new = &pixels[i * size..(i + 1) * size];
                    let old = &mut self.previous[i * size..(i + 1) * size];
                    if full || self.visible[i] == 0 || new != old {
                        old.copy_from_slice(new);
                        start.get_or_insert(x);
                        dirty += size;
                        continue;
                    }
                }
                if let Some(left) = start.take() {
                    row.runs.push(left..x);
                }
            }
            if let Some(left) = start {
                row.runs.push(left..w);
            }
            if !row.runs.is_empty() {
                rows += 1;
            }
        }
        if dirty == 0 {
            return;
        }
        let encode = |(y, row): (usize, &mut Strip)| {
            row.out.clear();
            for run in &row.runs {
                let width = run.len() * cw;
                row.pixels.resize(width * ch, 0);
                for (v, line) in row.pixels.chunks_exact_mut(width).enumerate() {
                    for (k, cell) in line.chunks_exact_mut(cw).enumerate() {
                        let pos = (y * w + run.start + k) * size + v * cw;
                        cell.copy_from_slice(&pixels[pos..pos + cw]);
                    }
                }
                let skip = if y + 1 == h { pad } else { 0 };
                write!(row.out, "\x1b[{};{}H", y + 1 - skip, run.start + 1).unwrap();
                row.codec
                    .encode(&mut row.out, &row.pixels, width, skip * ch);
            }
        };
        let workers = if rows > 1 && dirty >= 32_768 {
            POOL.as_ref()
        } else {
            None
        };
        if let Some(workers) = workers {
            workers.install(|| self.strips.par_iter_mut().enumerate().for_each(encode));
        } else {
            self.strips.iter_mut().enumerate().for_each(encode);
        }
        begin(out);
        out.reserve(self.strips.iter().map(|s| s.out.len()).sum());
        for strip in &self.strips {
            out.push_str(&strip.out);
        }
    }

    // Each tile has a stable ID. Transparent gaps expose native text.
    fn kitty(&mut self, out: &mut String, mask: &[u8], pixels: &[u32], full: bool) {
        let (cw, ch) = (self.cw, self.ch);
        let size = cw * ch;
        let across = self.w.div_ceil(8);
        for (tile, placed) in self.images.iter_mut().enumerate() {
            let x = tile % across * 8;
            let y = tile / across * 3;
            let cols = (self.w - x).min(8);
            let rows = (self.h - y).min(3);
            let mut changed = full;
            let mut present = false;
            for j in 0..rows {
                for i in 0..cols {
                    let k = (y + j) * self.w + x + i;
                    changed |= self.visible[k] != mask[k];
                    if mask[k] == 0 {
                        continue;
                    }
                    present = true;
                    let new = &pixels[k * size..(k + 1) * size];
                    let old = &mut self.previous[k * size..(k + 1) * size];
                    if new != old {
                        changed = true;
                        old.copy_from_slice(new);
                    }
                }
            }
            if (!changed && *placed == present) || (!*placed && !present) {
                continue;
            }
            begin(out);
            let id = self.kitty_base + tile as u32;
            if *placed {
                delete(out, id);
            }
            *placed = present;
            if !present {
                continue;
            }
            self.rgba.clear();
            self.rgba.reserve(rows * cols * size * 4);
            for v in 0..rows * ch {
                for i in 0..cols {
                    let k = (y + v / ch) * self.w + x + i;
                    if mask[k] == 0 {
                        self.rgba.resize(self.rgba.len() + 4 * cw, 0);
                        continue;
                    }
                    let start = k * size + (v % ch) * cw;
                    for p in &pixels[start..start + cw] {
                        self.rgba.extend_from_slice(&[
                            (p >> 16) as u8,
                            (p >> 8) as u8,
                            *p as u8,
                            255,
                        ]);
                    }
                }
            }
            write!(
                out,
                "\x1b[{};{}H\x1b_Ga=T,q=2,f=32,i={id},s={},v={},c={cols},r={rows},C=1,",
                y + 1,
                x + 1,
                cols * cw,
                rows * ch
            )
            .unwrap();
            // 3072 unencoded bytes are exactly one 4096-byte Kitty payload.
            let mut chunks = self.rgba.chunks(3072);
            while let Some(chunk) = chunks.next() {
                out.push_str(if chunks.len() == 0 { "m=0;" } else { "m=1;" });
                STANDARD.encode_string(chunk, out);
                out.push_str("\x1b\\");
                if chunks.len() > 0 {
                    out.push_str("\x1b_Gq=2,");
                }
            }
        }
    }
}

fn delete(out: &mut String, id: u32) {
    write!(out, "\x1b_Ga=d,d=I,i={id},q=2\x1b\\").unwrap();
}
