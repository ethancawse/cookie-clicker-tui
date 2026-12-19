//! Ordered ARGB sprites over a cell-major RGB surface. When text replaces an
//! image mid-frame, `first` excludes the earlier commands for that cell.
use rayon::prelude::*;
use std::ops::Range;

pub struct Blit<'a> {
    pub pixels: &'a [u32],
    pub width: usize,
    pub height: usize,
    /// Destination in pixels; may be off screen.
    pub x: i32,
    pub y: i32,
    /// Exclusive clipping ranges in terminal cells.
    pub columns: Range<usize>,
    pub rows: Range<usize>,
    /// Exclusive device-pixel clip `[x0, y0, x1, y1]`, for boxes that end mid-cell.
    pub clip: Option<[i32; 4]>,
    pub flip: bool,
    pub opacity: f64,
    /// Canvas `globalCompositeOperation = 'lighter'` additive glow blending.
    pub additive: bool,
}

pub struct Surface<'a> {
    pub columns: usize,
    pub cell_width: usize,
    pub cell_height: usize,
    pub colors: &'a mut [u32],
    pub first: &'a [u32],
    pub mask: &'a [u8],
}

fn alpha(scale: f64) -> [u32; 256] {
    std::array::from_fn(|i| {
        let opacity = i as f64 * scale;
        if opacity < 4.0 {
            0
        } else {
            (opacity * (256.0 / 255.0)).round().min(256.0) as u32
        }
    })
}

#[inline]
fn over(fg: u32, bg: u32, a: u32) -> u32 {
    let b = 256 - a;
    let rb = ((fg & 0xff00ff) * a + (bg & 0xff00ff) * b) >> 8;
    let g = ((fg & 0xff00) * a + (bg & 0xff00) * b) >> 8;
    (rb & 0xff00ff) | (g & 0xff00)
}

#[inline]
fn add_lighter(fg: u32, bg: u32, a: u32) -> u32 {
    let r = (((bg >> 16) & 0xff) + ((((fg >> 16) & 0xff) * a) >> 8)).min(255);
    let g = (((bg >> 8) & 0xff) + ((((fg >> 8) & 0xff) * a) >> 8)).min(255);
    let b = ((bg & 0xff) + (((fg & 0xff) * a) >> 8)).min(255);
    (r << 16) | (g << 8) | b
}

impl Surface<'_> {
    pub fn compose(&mut self, draws: &[Blit<'_>]) -> Result<(), &'static str> {
        let (cw, ch) = (self.cell_width, self.cell_height);
        let n = self.mask.len();
        if self.columns == 0
            || !(1..=64).contains(&cw)
            || !(1..=128).contains(&ch)
            || n % self.columns != 0
            || n > 2_000_000
            || self.first.len() != n
            || n.checked_mul(cw * ch) != Some(self.colors.len())
        {
            return Err("Invalid frame");
        }
        for d in draws {
            if d.width > 1_000_000
                || d.height > 1_000_000
                || d.width.checked_mul(d.height) != Some(d.pixels.len())
                || d.columns.end > self.columns
                || d.rows.end > n / self.columns
                || d.x.unsigned_abs() > 1_000_000
                || d.y.unsigned_abs() > 1_000_000
                || !d.opacity.is_finite()
            {
                return Err("Invalid sprite");
            }
        }

        static OPAQUE: std::sync::LazyLock<[u32; 256]> = std::sync::LazyLock::new(|| alpha(1.0));
        let rows = n / self.columns;
        let columns = self.columns;
        let row_stride = columns * cw * ch;

        // Pre-bucket active draws per row so row workers touch only intersecting sprites
        // and stay completely L1-cache local on `row_colors`.
        thread_local! {
            static BINS: std::cell::RefCell<Vec<Vec<usize>>> = const { std::cell::RefCell::new(Vec::new()) };
        }
        let mut row_draws = BINS.take();
        row_draws.resize_with(rows, Vec::new);
        for bin in &mut row_draws {
            bin.clear();
        }
        for (order, d) in draws.iter().enumerate() {
            if d.opacity <= 0.0 || d.columns.is_empty() {
                continue;
            }
            for y in d.rows.clone() {
                let start = y * columns;
                if self.first[start + d.columns.start..start + d.columns.end].iter().any(|&first| first as usize <= order) {
                    row_draws[y].push(order);
                }
            }
        }

        let mask = self.mask;
        let first = self.first;
        let compose_row = |y: usize, row_colors: &mut [u32]| {
            let indices = &row_draws[y];
            if indices.is_empty() {
                return;
            }
            let mut scaled = [0u32; 256];
            let mut scale = 0.0f64;
            for &order in indices {
                let d = &draws[order];
                let table = if d.opacity == 1.0 {
                    &*OPAQUE
                } else {
                    if d.opacity != scale {
                        scale = d.opacity;
                        scaled = alpha(scale);
                    }
                    &scaled
                };
                let top = (y * ch) as i32 - d.y;
                let mut v0 = (-top).max(0);
                let mut v1 = (ch as i32).min(d.height as i32 - top);
                if let Some([_, cy0, _, cy1]) = d.clip {
                    v0 = v0.max(cy0 - (y * ch) as i32);
                    v1 = v1.min(cy1 - (y * ch) as i32);
                }
                if v0 >= v1 {
                    continue;
                }
                for x in d.columns.clone() {
                    let cell = y * columns + x;
                    if mask[cell] == 0 || first[cell] as usize > order {
                        continue;
                    }
                    let left = (x * cw) as i32 - d.x;
                    let mut u0 = (-left).max(0);
                    let mut u1 = (cw as i32).min(d.width as i32 - left);
                    if let Some([cx0, _, cx1, _]) = d.clip {
                        u0 = u0.max(cx0 - (x * cw) as i32);
                        u1 = u1.min(cx1 - (x * cw) as i32);
                    }
                    if u0 >= u1 {
                        continue;
                    }
                    let count = (u1 - u0) as usize;
                    let sx = (left + u0) as usize;
                    let cell_local = x * ch * cw;
                    for v in v0..v1 {
                        let row = (v + top) as usize * d.width;
                        let pos = cell_local + v as usize * cw + u0 as usize;
                        let line = &mut row_colors[pos..pos + count];
                        if d.additive {
                            if d.flip {
                                for (j, p) in line.iter_mut().enumerate() {
                                    let fg = d.pixels[row + d.width - 1 - sx - j];
                                    let a = table[(fg >> 24) as usize];
                                    if a != 0 {
                                        *p = add_lighter(fg, *p, a);
                                    }
                                }
                            } else {
                                for (&fg, p) in d.pixels[row + sx..row + sx + count].iter().zip(line) {
                                    let a = table[(fg >> 24) as usize];
                                    if a != 0 {
                                        *p = add_lighter(fg, *p, a);
                                    }
                                }
                            }
                        } else if d.flip {
                            for (j, p) in line.iter_mut().enumerate() {
                                let fg = d.pixels[row + d.width - 1 - sx - j];
                                let a = table[(fg >> 24) as usize];
                                if a == 256 {
                                    *p = fg & 0xffffff;
                                } else if a != 0 {
                                    *p = over(fg, *p, a);
                                }
                            }
                        } else {
                            for (&fg, p) in d.pixels[row + sx..row + sx + count].iter().zip(line) {
                                let a = table[(fg >> 24) as usize];
                                if a == 256 {
                                    *p = fg & 0xffffff;
                                } else if a != 0 {
                                    *p = over(fg, *p, a);
                                }
                            }
                        }
                    }
                }
            }
        };

        if rows >= 4 && draws.len() >= 16 {
            self.colors
                .par_chunks_mut(row_stride)
                .enumerate()
                .for_each(|(y, row_colors)| compose_row(y, row_colors));
        } else {
            for (y, row_colors) in self.colors.chunks_mut(row_stride).enumerate() {
                compose_row(y, row_colors);
            }
        }
        BINS.set(row_draws);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alpha_edges() {
        assert_eq!(over(0xffff0000, 0x0000ff, 128), 0x7f007f);
        assert_eq!(over(0xffffff, 0x123456, 0), 0x123456);
        assert_eq!(over(0xffffffff, 0, 256), 0xffffff);
    }

    #[test]
    fn clipped_flip_after_text_replacement() {
        let mut colors = [0x0000ff; 4];
        let mut surface = Surface {
            columns: 2,
            cell_width: 2,
            cell_height: 1,
            colors: &mut colors,
            first: &[0, 1],
            mask: &[1, 1],
        };
        let base = Blit {
            pixels: &[0xff00ff00; 4],
            width: 4,
            height: 1,
            x: 0,
            y: 0,
            columns: 0..2,
            rows: 0..1,
            clip: None,
            flip: false,
            opacity: 1.0,
            additive: false,
        };
        let fade = Blit {
            pixels: &[0xffff0000, 0x03000000, 0xffffffff, 0xff000000],
            x: -1,
            columns: 0..2,
            rows: 0..1,
            flip: true,
            opacity: 0.5,
            ..base
        };
        surface.compose(&[base, fade]).unwrap();
        assert_eq!(colors, [0x7fff7f, 0x00ff00, 0x7f007f, 0x0000ff]);
    }
}
