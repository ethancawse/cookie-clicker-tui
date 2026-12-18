//! Pure-Rust PNG/JPEG sprite decoder, premultiplied-alpha area resampler,
//! rotated sprite cache (orbiting cursors, shimmers, wrinklers), and YouCustomizer pixel compositor.

use std::collections::HashMap;
use std::sync::Arc;

use cookie_engine::GameState;

use crate::assets::AppPaths;
use crate::tui::font::RgbaBitmap;

#[derive(Clone)]
pub struct DecodedImage {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>, // RGBA
}

#[derive(Clone)]
pub enum SpriteSource {
    /// Static pre-rasterized RGBA (for generated textures, plates, etc.)
    Static(Arc<RgbaBitmap>),
    /// Region of a decoded game image, rasterized on demand to any (cw, ch)
    Region {
        img: Arc<DecodedImage>,
        sx: f64,
        sy: f64,
        sw: f64,
        sh: f64,
        cells_w: f64,
        cells_h: f64,
    },
    /// Fixed pixel-diameter disc (Big Cookie high-res zoom)
    Disc {
        img: Arc<DecodedImage>,
        diameter: usize,
    },
    /// Quantized rotated region (orbiting cursors, spinning shimmers)
    Rotated {
        img: Arc<DecodedImage>,
        sx: usize,
        sy: usize,
        sw: usize,
        sh: usize,
        cells_w: f64,
        cells_h: f64,
        angle_rad: f64,
    },
    /// Quantized rotated region expanded to its full rotated bounding box (unclipped wrinklers, reindeer)
    RotatedFit {
        img: Arc<DecodedImage>,
        sx: usize,
        sy: usize,
        sw: usize,
        sh: usize,
        cells_w: f64,
        cells_h: f64,
        angle_rad: f64,
    },
}

#[derive(Clone)]
pub struct Sprite {
    pub cache_key: String,
    pub half_block: Arc<RgbaBitmap>, // width = cellsW, height = cellsH*2
    pub source: SpriteSource,
}

impl Sprite {
    pub fn raster_for(&self, cw: usize, ch: usize) -> Arc<RgbaBitmap> {
        match &self.source {
            SpriteSource::Static(bmp) => Arc::clone(bmp),
            SpriteSource::Region {
                img,
                sx,
                sy,
                sw,
                sh,
                cells_w,
                cells_h,
            } => {
                let dw = (cells_w * cw as f64).round().max(1.0) as usize;
                let dh = (cells_h * ch as f64).round().max(1.0) as usize;
                Arc::new(resample_region(img, *sx, *sy, *sw, *sh, dw, dh))
            }
            SpriteSource::Disc { img, diameter } => {
                let d = (*diameter).max(1);
                Arc::new(resample_region(
                    img,
                    0.0,
                    0.0,
                    img.width as f64,
                    img.height as f64,
                    d,
                    d,
                ))
            }
            SpriteSource::Rotated {
                img,
                sx,
                sy,
                sw,
                sh,
                cells_w,
                cells_h,
                angle_rad,
            } => {
                let dw = (cells_w * cw as f64).round().max(1.0) as usize;
                let dh = (cells_h * ch as f64).round().max(1.0) as usize;
                Arc::new(rotate_region(img, *sx, *sy, *sw, *sh, dw, dh, *angle_rad))
            }
            SpriteSource::RotatedFit {
                img,
                sx,
                sy,
                sw,
                sh,
                cells_w,
                cells_h,
                angle_rad,
            } => {
                let uw = (cells_w * cw as f64).max(1.0);
                let uh = (cells_h * ch as f64).max(1.0);
                let ac = angle_rad.cos().abs();
                let as_ = angle_rad.sin().abs();
                let dw = (uw * ac + uh * as_).ceil().max(1.0) as usize;
                let dh = (uw * as_ + uh * ac).ceil().max(1.0) as usize;
                Arc::new(rotate_region_fit(img, *sx, *sy, *sw, *sh, uw, uh, dw, dh, *angle_rad))
            }
        }
    }
}

pub fn resample_region(
    img: &DecodedImage,
    sx: f64,
    sy: f64,
    sw: f64,
    sh: f64,
    dst_w: usize,
    dst_h: usize,
) -> RgbaBitmap {
    let mut out = vec![0u8; dst_w * dst_h * 4];
    if sw <= 0.0 || sh <= 0.0 || dst_w == 0 || dst_h == 0 || img.width == 0 || img.height == 0 {
        return RgbaBitmap {
            width: dst_w,
            height: dst_h,
            data: out,
        };
    }
    let src = &img.data;
    let img_w = img.width;
    let img_h = img.height;
    let scale_x = sw / dst_w as f64;
    let scale_y = sh / dst_h as f64;

    for dy in 0..dst_h {
        let fy0 = sy + dy as f64 * scale_y;
        let fy1 = sy + (dy + 1) as f64 * scale_y;
        let iy0 = (fy0.floor() as isize).max(0) as usize;
        let iy1 = ((fy1.ceil() as isize - 1).max(iy0 as isize) as usize).min(img_h - 1);

        for dx in 0..dst_w {
            let fx0 = sx + dx as f64 * scale_x;
            let fx1 = sx + (dx + 1) as f64 * scale_x;
            let ix0 = (fx0.floor() as isize).max(0) as usize;
            let ix1 = ((fx1.ceil() as isize - 1).max(ix0 as isize) as usize).min(img_w - 1);

            let (mut sr, mut sg, mut sb, mut sa, mut count) = (0.0, 0.0, 0.0, 0.0, 0.0);
            for py in iy0..=iy1 {
                let wy = (fy1.min((py + 1) as f64) - fy0.max(py as f64)).max(0.0);
                let row_off = py * img_w;
                for px in ix0..=ix1 {
                    let wx = (fx1.min((px + 1) as f64) - fx0.max(px as f64)).max(0.0);
                    let w = wx * wy;
                    let idx = (row_off + px) * 4;
                    let a = (src[idx + 3] as f64 / 255.0) * w;
                    sr += src[idx] as f64 * a;
                    sg += src[idx + 1] as f64 * a;
                    sb += src[idx + 2] as f64 * a;
                    sa += a;
                    count += w;
                }
            }
            let out_idx = (dy * dst_w + dx) * 4;
            if count > 0.0 && sa > 0.001 {
                out[out_idx] = (sr / sa).round().clamp(0.0, 255.0) as u8;
                out[out_idx + 1] = (sg / sa).round().clamp(0.0, 255.0) as u8;
                out[out_idx + 2] = (sb / sa).round().clamp(0.0, 255.0) as u8;
                out[out_idx + 3] = ((sa / count) * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    RgbaBitmap {
        width: dst_w,
        height: dst_h,
        data: out,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn rotate_region_fit(
    img: &DecodedImage,
    sx: usize,
    sy: usize,
    sw: usize,
    sh: usize,
    unrot_w: f64,
    unrot_h: f64,
    dst_w: usize,
    dst_h: usize,
    angle_rad: f64,
) -> RgbaBitmap {
    let mut out = vec![0u8; dst_w * dst_h * 4];
    if sw == 0 || sh == 0 || dst_w == 0 || dst_h == 0 || unrot_w <= 0.0 || unrot_h <= 0.0 {
        return RgbaBitmap {
            width: dst_w,
            height: dst_h,
            data: out,
        };
    }
    let cos = (-angle_rad).cos();
    let sin = (-angle_rad).sin();
    let cx = (dst_w as f64 - 1.0) * 0.5;
    let cy = (dst_h as f64 - 1.0) * 0.5;
    let scx = sx as f64 + sw as f64 * 0.5;
    let scy = sy as f64 + sh as f64 * 0.5;
    let scale_x = sw as f64 / unrot_w;
    let scale_y = sh as f64 / unrot_h;
    let sx_end = (sx + sw) as isize;
    let sy_end = (sy + sh) as isize;

    for dy in 0..dst_h {
        for dx in 0..dst_w {
            let (mut sr, mut sg, mut sb, mut sa) = (0.0, 0.0, 0.0, 0.0);
            for oy in [-0.25, 0.25] {
                for ox in [-0.25, 0.25] {
                    let rx = dx as f64 + ox - cx;
                    let ry = dy as f64 + oy - cy;
                    // Rotate in square physical pixel space first, then map to source texels.
                    let ux = (scx + (rx * cos - ry * sin) * scale_x).floor() as isize;
                    let uy = (scy + (rx * sin + ry * cos) * scale_y).floor() as isize;
                    if ux >= sx as isize
                        && ux < sx_end
                        && uy >= sy as isize
                        && uy < sy_end
                        && (ux as usize) < img.width
                        && (uy as usize) < img.height
                    {
                        let idx = (uy as usize * img.width + ux as usize) * 4;
                        let al = img.data[idx + 3] as f64 / 255.0;
                        sr += img.data[idx] as f64 * al;
                        sg += img.data[idx + 1] as f64 * al;
                        sb += img.data[idx + 2] as f64 * al;
                        sa += al;
                    }
                }
            }
            let out_idx = (dy * dst_w + dx) * 4;
            if sa > 0.01 {
                out[out_idx] = (sr / sa).round().clamp(0.0, 255.0) as u8;
                out[out_idx + 1] = (sg / sa).round().clamp(0.0, 255.0) as u8;
                out[out_idx + 2] = (sb / sa).round().clamp(0.0, 255.0) as u8;
                out[out_idx + 3] = ((sa * 0.25) * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    RgbaBitmap {
        width: dst_w,
        height: dst_h,
        data: out,
    }
}

pub fn rotate_region(
    img: &DecodedImage,
    sx: usize,
    sy: usize,
    sw: usize,
    sh: usize,
    dst_w: usize,
    dst_h: usize,
    angle_rad: f64,
) -> RgbaBitmap {
    let mut out = vec![0u8; dst_w * dst_h * 4];
    if sw == 0 || sh == 0 || dst_w == 0 || dst_h == 0 {
        return RgbaBitmap {
            width: dst_w,
            height: dst_h,
            data: out,
        };
    }
    let cos = (-angle_rad).cos();
    let sin = (-angle_rad).sin();
    let cx = (dst_w as f64 - 1.0) * 0.5;
    let cy = (dst_h as f64 - 1.0) * 0.5;
    let scx = sx as f64 + sw as f64 * 0.5;
    let scy = sy as f64 + sh as f64 * 0.5;
    let scale_x = sw as f64 / dst_w as f64;
    let scale_y = sh as f64 / dst_h as f64;
    let sx_end = (sx + sw) as isize;
    let sy_end = (sy + sh) as isize;

    for dy in 0..dst_h {
        for dx in 0..dst_w {
            let (mut sr, mut sg, mut sb, mut sa) = (0.0, 0.0, 0.0, 0.0);
            for oy in [-0.25, 0.25] {
                for ox in [-0.25, 0.25] {
                    let rx = (dx as f64 + ox - cx) * scale_x;
                    let ry = (dy as f64 + oy - cy) * scale_y;
                    let ux = (scx + rx * cos - ry * sin).floor() as isize;
                    let uy = (scy + rx * sin + ry * cos).floor() as isize;
                    if ux >= sx as isize
                        && ux < sx_end
                        && uy >= sy as isize
                        && uy < sy_end
                        && (ux as usize) < img.width
                        && (uy as usize) < img.height
                    {
                        let idx = (uy as usize * img.width + ux as usize) * 4;
                        let al = img.data[idx + 3] as f64 / 255.0;
                        sr += img.data[idx] as f64 * al;
                        sg += img.data[idx + 1] as f64 * al;
                        sb += img.data[idx + 2] as f64 * al;
                        sa += al;
                    }
                }
            }
            let out_idx = (dy * dst_w + dx) * 4;
            if sa > 0.01 {
                out[out_idx] = (sr / sa).round().clamp(0.0, 255.0) as u8;
                out[out_idx + 1] = (sg / sa).round().clamp(0.0, 255.0) as u8;
                out[out_idx + 2] = (sb / sa).round().clamp(0.0, 255.0) as u8;
                out[out_idx + 3] = ((sa * 0.25) * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    RgbaBitmap {
        width: dst_w,
        height: dst_h,
        data: out,
    }
}

pub struct SpriteAtlas {
    paths: AppPaths,
    images: HashMap<String, Option<Arc<DecodedImage>>>,
    sprites: HashMap<String, Arc<Sprite>>,
    clone_genes: String,
}

impl SpriteAtlas {
    pub fn new(paths: AppPaths) -> Self {
        Self {
            paths,
            images: HashMap::new(),
            sprites: HashMap::new(),
            clone_genes: String::new(),
        }
    }

    pub fn load_image(&mut self, filename: &str) -> Option<Arc<DecodedImage>> {
        if let Some(cached) = self.images.get(filename) {
            return cached.clone();
        }
        let clean = filename.split('?').next().unwrap_or(filename);
        let rel = format!("img/{clean}");
        let decoded = self.paths.load_asset(&rel).and_then(|bytes| {
            image::load_from_memory(&bytes).ok().map(|im| {
                let rgba = im.into_rgba8();
                let (w, h) = rgba.dimensions();
                Arc::new(DecodedImage {
                    width: w as usize,
                    height: h as usize,
                    data: rgba.into_raw(),
                })
            })
        });
        self.images.insert(filename.to_string(), decoded.clone());
        decoded
    }

    #[allow(clippy::too_many_arguments)]
    pub fn get_sprite(
        &mut self,
        filename: &str,
        sx: usize,
        sy: usize,
        sw: usize,
        sh: usize,
        cells_w: f64,
        cells_h: f64,
    ) -> Option<Arc<Sprite>> {
        // Downstream pixel caches must also distinguish edits to the portrait.
        let variant = if filename == "clone" { self.clone_genes.as_str() } else { "" };
        let key = format!("{filename}:{variant}:{sx},{sy},{sw},{sh}->{cells_w:.2}x{cells_h:.2}");
        if let Some(sp) = self.sprites.get(&key) {
            return Some(Arc::clone(sp));
        }
        let img = self.load_image(filename)?;
        let rw = if sw == 0 { img.width } else { sw };
        let rh = if sh == 0 { img.height } else { sh };
        let hb_w = cells_w.ceil().max(1.0) as usize;
        let hb_h = (cells_h * 2.0).ceil().max(1.0) as usize;
        let half_block = Arc::new(resample_region(
            &img,
            sx as f64,
            sy as f64,
            rw as f64,
            rh as f64,
            hb_w,
            hb_h,
        ));
        let sp = Arc::new(Sprite {
            cache_key: key.clone(),
            half_block,
            source: SpriteSource::Region {
                img,
                sx: sx as f64,
                sy: sy as f64,
                sw: rw as f64,
                sh: rh as f64,
                cells_w,
                cells_h,
            },
        });
        if self.sprites.len() > 1400 {
            self.sprites.clear();
        }
        self.sprites.insert(key, Arc::clone(&sp));
        Some(sp)
    }

    pub fn get_full_sprite(
        &mut self,
        filename: &str,
        cells_w: f64,
        cells_h: f64,
    ) -> Option<Arc<Sprite>> {
        self.get_sprite(filename, 0, 0, 0, 0, cells_w, cells_h)
    }

    pub fn get_scaled_disc(
        &mut self,
        filename: &str,
        diameter: usize,
        frame: usize,
        block_height: Option<usize>,
    ) -> Option<Arc<Sprite>> {
        let key = format!("disc:{filename}:{diameter}:{frame}:{block_height:?}");
        if let Some(sp) = self.sprites.get(&key) {
            return Some(Arc::clone(sp));
        }
        let img = self.load_image(filename)?;
        let sp = if let Some(height) = block_height {
            let zoom = frame as f64 / diameter.max(1) as f64;
            let iw = img.width as f64;
            let ih = img.height as f64;
            let hb = Arc::new(resample_region(
                &img,
                (1.0 - zoom) * iw * 0.5,
                (1.0 - zoom) * ih * 0.5,
                iw * zoom,
                ih * zoom,
                frame,
                height,
            ));
            Arc::new(Sprite {
                cache_key: key.clone(),
                half_block: Arc::clone(&hb),
                source: SpriteSource::Static(hb),
            })
        } else {
            Arc::new(Sprite {
                cache_key: key.clone(),
                half_block: Arc::new(RgbaBitmap { width: 0, height: 0, data: Vec::new() }),
                source: SpriteSource::Disc { img, diameter },
            })
        };
        if self.sprites.len() > 1400 {
            self.sprites.clear();
        }
        self.sprites.insert(key, Arc::clone(&sp));
        Some(sp)
    }

    pub fn get_icon(&mut self, icon: [u16; 2], cells_w: f64, cells_h: f64) -> Option<Arc<Sprite>> {
        self.get_sprite(
            "icons.png",
            icon[0] as usize * 48,
            icon[1] as usize * 48,
            48,
            48,
            cells_w,
            cells_h,
        )
    }

    pub fn get_building_icon(
        &mut self,
        icon_row: u16,
        locked: bool,
        cells_w: f64,
        cells_h: f64,
        business: bool,
    ) -> Option<Arc<Sprite>> {
        let sx = (if business { 128 } else { 0 }) + (if locked { 64 } else { 0 });
        let sy = icon_row as usize * 64;
        self.get_sprite("buildings.png", sx, sy, 64, 64, cells_w, cells_h)
    }

    pub fn get_garden_plant(
        &mut self,
        plant_row: usize,
        stage_col: usize,
        cells_w: f64,
        cells_h: f64,
    ) -> Option<Arc<Sprite>> {
        self.get_sprite(
            "gardenPlants.png",
            stage_col * 48,
            plant_row * 48,
            48,
            48,
            cells_w,
            cells_h,
        )
    }

    pub fn get_dragon_frame(
        &mut self,
        frame: usize,
        cells_w: f64,
        cells_h: f64,
    ) -> Option<Arc<Sprite>> {
        self.get_sprite(
            "dragon.png",
            frame.min(8) * 96,
            0,
            96,
            96,
            cells_w,
            cells_h,
        )
    }

    pub fn get_santa_frame(
        &mut self,
        frame: usize,
        cells_w: f64,
        cells_h: f64,
    ) -> Option<Arc<Sprite>> {
        self.get_sprite(
            "santa.png",
            frame.min(14) * 96,
            0,
            96,
            96,
            cells_w,
            cells_h,
        )
    }

    pub fn get_broken_cookie_frame(
        &mut self,
        frame: usize,
        cells_w: f64,
        cells_h: f64,
    ) -> Option<Arc<Sprite>> {
        self.get_sprite(
            "brokenCookie.png",
            frame.min(9) * 256,
            0,
            256,
            256,
            cells_w,
            cells_h,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn get_rotated_sprite(
        &mut self,
        filename: &str,
        sx: usize,
        sy: usize,
        sw: usize,
        sh: usize,
        cells_w: f64,
        cells_h: f64,
        angle_rad: f64,
    ) -> Option<Arc<Sprite>> {
        let steps = 36.0;
        let tau = std::f64::consts::TAU;
        let norm = ((angle_rad % tau) + tau) % tau;
        let step = ((norm / tau) * steps).round() as usize % 36;
        let key = format!(
            "rot:{filename}:{sx},{sy},{sw},{sh}->{:.2}x{:.2}@{step}",
            cells_w, cells_h
        );
        if let Some(sp) = self.sprites.get(&key) {
            return Some(Arc::clone(sp));
        }
        let img = self.load_image(filename)?;
        let rw = if sw == 0 { img.width } else { sw };
        let rh = if sh == 0 { img.height } else { sh };
        let snapped = (step as f64 / steps) * tau;
        let hb = Arc::new(rotate_region(
            &img,
            sx,
            sy,
            rw,
            rh,
            cells_w.ceil().max(1.0) as usize,
            (cells_h * 2.0).ceil().max(1.0) as usize,
            snapped,
        ));
        let sp = Arc::new(Sprite {
            cache_key: key.clone(),
            half_block: hb,
            source: SpriteSource::Rotated {
                img,
                sx,
                sy,
                sw: rw,
                sh: rh,
                cells_w,
                cells_h,
                angle_rad: snapped,
            },
        });
        if self.sprites.len() > 1600 {
            self.sprites.clear();
        }
        self.sprites.insert(key, Arc::clone(&sp));
        Some(sp)
    }

    /// Unclipped rotated sprite expanded to its exact rotated bounding box `(sprite, box_w_cells, box_h_cells)`.
    #[allow(clippy::too_many_arguments)]
    pub fn get_rotated_sprite_fit(
        &mut self,
        filename: &str,
        sx: usize,
        sy: usize,
        sw: usize,
        sh: usize,
        cells_w: f64,
        cells_h: f64,
        cell_aspect: f64,
        angle_rad: f64,
    ) -> Option<(Arc<Sprite>, f64, f64)> {
        let steps = 72.0;
        let tau = std::f64::consts::TAU;
        let norm = ((angle_rad % tau) + tau) % tau;
        let step = ((norm / tau) * steps).round() as usize % 72;
        let snapped = (step as f64 / steps) * tau;
        let ac = snapped.cos().abs();
        let as_ = snapped.sin().abs();
        let ratio = cell_aspect.max(0.25);
        // Compute rotated bounding box in cell units using physical square pixel proportions.
        let box_w_cells = cells_w * ac + (cells_h / ratio) * as_;
        let box_h_cells = (cells_w * ratio) * as_ + cells_h * ac;
        let key = format!(
            "rotfit:{filename}:{sx},{sy},{sw},{sh}->{:.2}x{:.2}@{step}",
            cells_w, cells_h
        );
        if let Some(sp) = self.sprites.get(&key) {
            return Some((Arc::clone(sp), box_w_cells, box_h_cells));
        }
        let img = self.load_image(filename)?;
        let rw = if sw == 0 { img.width } else { sw };
        let rh = if sh == 0 { img.height } else { sh };
        let hb_uw = cells_w.max(1.0);
        let hb_uh = (cells_h * 2.0).max(1.0);
        let hb_dw = (hb_uw * ac + hb_uh * as_).ceil().max(1.0) as usize;
        let hb_dh = (hb_uw * as_ + hb_uh * ac).ceil().max(1.0) as usize;
        let hb = Arc::new(rotate_region_fit(
            &img, sx, sy, rw, rh, hb_uw, hb_uh, hb_dw, hb_dh, snapped,
        ));
        let sp = Arc::new(Sprite {
            cache_key: key.clone(),
            half_block: hb,
            source: SpriteSource::RotatedFit {
                img,
                sx,
                sy,
                sw: rw,
                sh: rh,
                cells_w,
                cells_h,
                angle_rad: snapped,
            },
        });
        if self.sprites.len() > 1600 {
            self.sprites.clear();
        }
        self.sprites.insert(key, Arc::clone(&sp));
        Some((sp, box_w_cells, box_h_cells))
    }

    /// Recompose only when the selected features change.
    pub fn get_clone(&mut self, g: &GameState, cells_w: f64, cells_h: f64) -> Option<Arc<Sprite>> {
        let genes = g.you_customizer.save();
        if self.clone_genes != genes || !self.images.contains_key("clone") {
            let base = self.load_image("you.png")?;
            let addons = self.load_image("youAddons.png");
            let composed = if let Some(addons) = addons {
                compose_clone_portrait(&base, &addons, &g.you_customizer.genes)
            } else {
                (*base).clone()
            };
            self.images
                .insert("clone".to_string(), Some(Arc::new(composed)));
            self.sprites.retain(|k, _| !k.starts_with("clone:"));
            self.clone_genes = genes;
        }
        self.get_full_sprite("clone", cells_w, cells_h)
    }
}

const HAIR_TILES: &[[usize; 2]] = &[
    [0, 0], [1, 0], [2, 0], [3, 0], [4, 0], [2, 1], [3, 1], [4, 1], [4, 2], [5, 3], [8, 2],
    [7, 1], [5, 5], [4, 5], [10, 0], [9, 1], [9, 2],
];
const HEAD_TILES: &[[usize; 2]] = &[[0, 0], [1, 1], [0, 1], [4, 3], [10, 3]];
const FACE_TILES: &[[usize; 2]] = &[
    [3, 5], [0, 0], [0, 2], [1, 2], [2, 2], [3, 2], [0, 3], [1, 3], [2, 3], [3, 3],
];
const ACC_TILES: &[[usize; 2]] = &[
    [0, 0], [5, 1], [5, 0], [5, 2], [0, 4], [1, 4], [2, 4], [6, 4], [8, 5], [3, 4], [7, 5],
    [6, 0], [6, 1], [4, 4], [5, 4], [2, 5], [7, 4], [0, 5], [1, 5], [6, 5], [6, 2], [6, 3],
    [7, 0], [7, 2], [7, 3], [8, 1], [8, 3], [8, 4], [9, 3], [9, 0], [10, 1], [10, 2], [9, 4],
    [9, 5], [10, 4], [10, 5],
];

pub const YOU_GENE_LENS: [usize; 7] = [17, 18, 15, 5, 10, 36, 36];

fn compose_clone_portrait(base: &DecodedImage, addons: &DecodedImage, genes: &[i32; 7]) -> DecodedImage {
    let (w, h) = (64usize, 64usize);
    let mut data = vec![0u8; w * h * 4];
    for y in 0..h.min(base.height) {
        for x in 0..w.min(base.width) {
            let si = (y * base.width + x) * 4;
            let di = (y * w + x) * 4;
            data[di..di + 4].copy_from_slice(&base.data[si..si + 4]);
        }
    }

    let mut cols = [[[0u8; 3]; 3]; 64];
    for i in 0..64.min(addons.height) {
        let row_off = i * addons.width * 4;
        if row_off + 15 < addons.data.len() {
            cols[i][0] = [
                addons.data[row_off + 4],
                addons.data[row_off + 5],
                addons.data[row_off + 6],
            ];
            cols[i][1] = [
                addons.data[row_off + 8],
                addons.data[row_off + 9],
                addons.data[row_off + 10],
            ];
            cols[i][2] = [
                addons.data[row_off + 12],
                addons.data[row_off + 13],
                addons.data[row_off + 14],
            ];
        }
    }

    let col_skin_full: [[u8; 3]; 4] = [[32, 14, 10], [180, 80, 54], [208, 144, 101], [225, 192, 150]];
    let col_hair_full: [[u8; 3]; 4] = [[32, 14, 10], [82, 55, 53], [100, 83, 80], [116, 97, 89]];
    let pack = |r: u8, g: u8, b: u8| r as u32 * 1_000_000 + g as u32 * 1000 + b as u32;
    let col_skin: [u32; 4] = col_skin_full.map(|c| pack(c[0], c[1], c[2]));
    let col_hair: [u32; 4] = col_hair_full.map(|c| pack(c[0], c[1], c[2]));
    let shade1 = pack(0, 118, 206);
    let shade2 = pack(0, 71, 125);

    let g_idx = |v: i32| v.max(0) as usize;
    let addon_tiles = [
        FACE_TILES[g_idx(genes[4]) % FACE_TILES.len()],
        HEAD_TILES[g_idx(genes[3]) % HEAD_TILES.len()],
        HAIR_TILES[g_idx(genes[0]) % HAIR_TILES.len()],
        ACC_TILES[g_idx(genes[5]) % ACC_TILES.len()],
        ACC_TILES[g_idx(genes[6]) % ACC_TILES.len()],
    ];

    for tile in addon_tiles {
        let sx0 = 8 + tile[0] * 32;
        let sy0 = tile[1] * 32;
        for y in 0..32 {
            if sy0 + y >= addons.height {
                break;
            }
            for x in 0..32 {
                if sx0 + x >= addons.width {
                    break;
                }
                let ai = ((sy0 + y) * addons.width + (sx0 + x)) * 4;
                let a = addons.data[ai + 3];
                if a == 0 {
                    continue;
                }
                let (r, g, b) = (addons.data[ai], addons.data[ai + 1], addons.data[ai + 2]);
                let off = ((x + 16) + y * 64) * 4;
                let col = pack(r, g, b);
                let shade = if col == shade2 {
                    2usize
                } else if col == shade1 {
                    1usize
                } else {
                    0usize
                };
                let orig = pack(data[off], data[off + 1], data[off + 2]);
                let mut ind_or = col_skin.iter().position(|&c| c == orig);
                let mut type_or = if matches!(ind_or, Some(k) if k > 0) { 1 } else { 0 };
                if ind_or.is_none() {
                    ind_or = col_hair.iter().position(|&c| c == orig);
                    if matches!(ind_or, Some(k) if k > 0) {
                        type_or = 2;
                    }
                }
                if shade > 0 {
                    if let Some(ind) = ind_or {
                        if ind > 0 && type_or > 0 {
                            let pal = if type_or == 1 { col_skin_full } else { col_hair_full };
                            let out_c = pal[ind.saturating_sub(shade)];
                            data[off] = out_c[0];
                            data[off + 1] = out_c[1];
                            data[off + 2] = out_c[2];
                            data[off + 3] = a;
                        }
                    }
                } else {
                    data[off] = r;
                    data[off + 1] = g;
                    data[off + 2] = b;
                    data[off + 3] = a;
                }
            }
        }
    }

    let skin_col = g_idx(genes[2]).min(14);
    let hair_col = (20 + g_idx(genes[1])).min(37);
    for i in (0..data.len()).step_by(4) {
        if data[i + 3] == 0 {
            continue;
        }
        let c = pack(data[i], data[i + 1], data[i + 2]);
        if let Some(idx) = col_skin.iter().position(|&v| v == c) {
            if idx > 0 {
                let out_c = cols[skin_col][idx - 1];
                data[i] = out_c[0];
                data[i + 1] = out_c[1];
                data[i + 2] = out_c[2];
                continue;
            }
        }
        if let Some(idx) = col_hair.iter().position(|&v| v == c) {
            if idx > 0 {
                let out_c = cols[hair_col][idx - 1];
                data[i] = out_c[0];
                data[i + 1] = out_c[1];
                data[i + 2] = out_c[2];
            }
        }
    }

    DecodedImage { width: w, height: h, data }
}
