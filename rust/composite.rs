//! Ordered ARGB sprites over a cell-major RGB surface. When text replaces an
//! image mid-frame, `first` excludes the earlier commands for that cell.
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

        // Most sprites share the same scale. Keep at most one extra table for
        // consecutive glyphs with a common fade, not 1 KiB per command.
        static OPAQUE: std::sync::LazyLock<[u32; 256]> = std::sync::LazyLock::new(|| alpha(1.0));
        let mut scaled = [0; 256];
        let mut scale = 0.0;
        for (order, d) in draws.iter().enumerate() {
            if d.opacity <= 0.0 {
                continue;
            }
            let table = if d.opacity == 1.0 {
                &*OPAQUE
            } else {
                if d.opacity != scale {
                    scale = d.opacity;
                    scaled = alpha(scale);
                }
                &scaled
            };
            for y in d.rows.clone() {
                let top = (y * ch) as i32 - d.y;
                let v0 = (-top).max(0);
                let v1 = (ch as i32).min(d.height as i32 - top);
                for x in d.columns.clone() {
                    let cell = y * self.columns + x;
                    if self.mask[cell] == 0 || self.first[cell] as usize > order {
                        continue;
                    }
                    let left = (x * cw) as i32 - d.x;
                    let u0 = (-left).max(0);
                    let u1 = (cw as i32).min(d.width as i32 - left);
                    if u0 >= u1 {
                        continue;
                    }
                    let count = (u1 - u0) as usize;
                    let sx = (left + u0) as usize;
                    for v in v0..v1 {
                        let row = (v + top) as usize * d.width;
                        let pos = (cell * ch + v as usize) * cw + u0 as usize;
                        let line = &mut self.colors[pos..pos + count];
                        if d.additive {
                            if d.flip {
                                for (j, p) in line.iter_mut().enumerate() {
                                    let fg = d.pixels[row + d.width - 1 - sx - j];
                                    *p = add_lighter(fg, *p, table[(fg >> 24) as usize]);
                                }
                            } else {
                                for (&fg, p) in d.pixels[row + sx..row + sx + count].iter().zip(line) {
                                    *p = add_lighter(fg, *p, table[(fg >> 24) as usize]);
                                }
                            }
                        } else if d.flip {
                            for (j, p) in line.iter_mut().enumerate() {
                                let fg = d.pixels[row + d.width - 1 - sx - j];
                                *p = over(fg, *p, table[(fg >> 24) as usize]);
                            }
                        } else {
                            for (&fg, p) in d.pixels[row + sx..row + sx + count].iter().zip(line) {
                                *p = over(fg, *p, table[(fg >> 24) as usize]);
                            }
                        }
                    }
                }
            }
        }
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
