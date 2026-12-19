//! Pure-Rust TrueType quadratic Bezier font rasterizer for crisp pixel-overlaid labels.
//! - Styles 0..3: Monospace (Consolas / DejaVu Sans Mono)
//! - Style 4: Authentic embedded Cookie Clicker `Merriweather-Black.ttf` (proportional serif display)
//! - Style 5: Proportional Sans Bold (Tahoma Bold / Arial Bold / DejaVu Sans Bold)
//! - Style 6: Proportional Sans Regular (Tahoma / Arial / DejaVu Sans)

const MERRIWEATHER_BLACK: &[u8] = include_bytes!("../../assets/font/Merriweather-Black.ttf");

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone)]
pub struct RgbaBitmap {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>, // RGBA
}

#[derive(Clone)]
pub struct RasterGlyph {
    pub ink: Arc<RgbaBitmap>,
    pub shadow: Arc<RgbaBitmap>,
    pub adv: i32,
    pub off_x: i32,
}

#[derive(Clone, Copy)]
pub(crate) struct OutlinePt {
    pub x: f64,
    pub y: f64,
    pub on: bool,
}

pub(crate) struct ParsedFont {
    data: Vec<u8>,
    cmap_sub: usize,
    glyf: usize,
    loca: usize,
    hmtx: usize,
    long_loca: bool,
    num_metrics: usize,
    advance: u16,
    pub em: u16,
    cap: i16,
    /// Line metrics as DirectWrite reports them to Chrome, in font units:
    /// OS/2 typo metrics when USE_TYPO_METRICS is set, otherwise win metrics.
    pub ascent: i32,
    pub descent: i32,
    pub line_gap: i32,
    /// GSUB `smcp` lookups, each a list of single-substitution subtable offsets.
    smcp: Vec<Vec<usize>>,
    /// GPOS `kern` lookups, each a list of pair-adjustment subtable offsets.
    kern: Vec<Vec<usize>>,
    /// Legacy `kern` format 0 pairs (offset of the first pair, count), used
    /// like HarfBuzz when GPOS has no `kern` feature for Latin.
    kern_pairs: (usize, usize),
}

pub(crate) const MERRIWEATHER_BLACK_DATA: &[u8] = MERRIWEATHER_BLACK;

impl ParsedFont {
    fn u16_at(&self, p: usize) -> u16 {
        u16::from_be_bytes([self.data[p], self.data[p + 1]])
    }
    fn s16_at(&self, p: usize) -> i16 {
        i16::from_be_bytes([self.data[p], self.data[p + 1]])
    }
    fn u32_at(&self, p: usize) -> u32 {
        u32::from_be_bytes([
            self.data[p],
            self.data[p + 1],
            self.data[p + 2],
            self.data[p + 3],
        ])
    }

    pub(crate) fn parse(data: Vec<u8>) -> Option<Self> {
        if data.len() < 12 {
            return None;
        }
        let u16_at = |p: usize| u16::from_be_bytes([data[p], data[p + 1]]);
        let s16_at = |p: usize| i16::from_be_bytes([data[p], data[p + 1]]);
        let u32_at = |p: usize| {
            u32::from_be_bytes([data[p], data[p + 1], data[p + 2], data[p + 3]])
        };
        let num_tables = u16_at(4) as usize;
        let mut head = 0usize;
        let mut cmap = 0usize;
        let mut glyf = 0usize;
        let mut loca = 0usize;
        let mut hhea = 0usize;
        let mut hmtx = 0usize;
        let mut gsub = 0usize;
        let mut gpos = 0usize;
        let mut kern = 0usize;
        for i in 0..num_tables {
            let p = 12 + 16 * i;
            if p + 12 > data.len() {
                return None;
            }
            let tag = &data[p..p + 4];
            let off = u32_at(p + 8) as usize;
            match tag {
                b"head" => head = off,
                b"cmap" => cmap = off,
                b"glyf" => glyf = off,
                b"loca" => loca = off,
                b"hhea" => hhea = off,
                b"hmtx" => hmtx = off,
                b"GSUB" => gsub = off,
                b"GPOS" => gpos = off,
                b"kern" => kern = off,
                _ => {}
            }
        }
        if head == 0 || cmap == 0 || glyf == 0 || loca == 0 || hhea == 0 || hmtx == 0 {
            return None;
        }
        let long_loca = s16_at(head + 50) != 0;
        let num_sub = u16_at(cmap + 2) as usize;
        let mut cmap_sub = 0usize;
        for i in 0..num_sub {
            let rec = cmap + 4 + 8 * i;
            let plat = u16_at(rec);
            let sub = cmap + u32_at(rec + 4) as usize;
            if (plat == 0 || plat == 3) && sub + 14 <= data.len() && u16_at(sub) == 4 {
                cmap_sub = sub;
                break;
            }
        }
        if cmap_sub == 0 {
            return None;
        }
        let num_metrics = u16_at(hhea + 34) as usize;
        let em = u16_at(head + 18);
        if em == 0 || num_metrics == 0 {
            return None;
        }
        let (hh_asc, hh_desc, hh_gap) = (s16_at(hhea + 4) as i32, -(s16_at(hhea + 6) as i32), s16_at(hhea + 8) as i32);
        let mut os2 = 0usize;
        for i in 0..num_tables {
            let p = 12 + 16 * i;
            if &data[p..p + 4] == b"OS/2" {
                os2 = u32_at(p + 8) as usize;
            }
        }
        let (ascent, descent, line_gap) = if os2 != 0 && os2 + 78 <= data.len() {
            if u16_at(os2 + 62) & 0x80 != 0 {
                (s16_at(os2 + 68) as i32, -(s16_at(os2 + 70) as i32), s16_at(os2 + 72) as i32)
            } else {
                let (wa, wd) = (u16_at(os2 + 74) as i32, u16_at(os2 + 76) as i32);
                (wa, wd, (hh_asc + hh_desc + hh_gap - wa - wd).max(0))
            }
        } else {
            (hh_asc, hh_desc, hh_gap)
        };

        let mut f = Self {
            data,
            cmap_sub,
            glyf,
            loca,
            hmtx,
            long_loca,
            num_metrics,
            advance: 0,
            em,
            cap: 0,
            ascent,
            descent,
            line_gap,
            smcp: Vec::new(),
            kern: Vec::new(),
            kern_pairs: (0, 0),
        };
        f.smcp = f.feature_lookups(gsub, b"smcp", 1, 7);
        f.kern = f.feature_lookups(gpos, b"kern", 2, 9);
        if f.kern.is_empty() {
            f.kern_pairs = f.legacy_kern_pairs(kern);
        }
        let zero = f.glyph_id(48);
        let h_id = f.glyph_id(72);
        f.advance = f.glyph_advance(zero);
        let h_off = f.glyph_offset(h_id);
        if h_off + 10 <= f.data.len() {
            f.cap = f.s16_at(f.glyf + h_off + 8);
        }
        if f.advance == 0 || zero == 0 || f.cap <= 0 {
            return None;
        }
        Some(f)
    }

    fn glyph_offset(&self, id: usize) -> usize {
        if self.long_loca {
            self.u32_at(self.loca + 4 * id) as usize
        } else {
            2 * self.u16_at(self.loca + 2 * id) as usize
        }
    }

    pub(crate) fn data_clone(&self) -> Vec<u8> {
        self.data.clone()
    }

    /* OpenType layout: only what Chrome applies to the game's Latin text,
       `smcp` for `font-variant: small-caps` and `kern` pair adjustments.
       Reads are bounds-checked: malformed tables yield zero counts. */

    fn g16(&self, p: usize) -> u16 {
        self.data.get(p..p + 2).map_or(0, |b| u16::from_be_bytes([b[0], b[1]]))
    }

    fn g32(&self, p: usize) -> u32 {
        (self.g16(p) as u32) << 16 | self.g16(p + 2) as u32
    }

    /// Feature indices of the Latin (else default) script's default language.
    fn latin_features(&self, table: usize) -> Vec<u16> {
        let scripts = table + self.g16(table + 4) as usize;
        let n = self.g16(scripts) as usize;
        let find = |tag: &[u8]| {
            (0..n).map(|i| scripts + 2 + 6 * i).find(|&rec| self.data.get(rec..rec + 4) == Some(tag))
        };
        let Some(rec) = find(b"latn").or_else(|| find(b"DFLT")) else {
            return Vec::new();
        };
        let script = scripts + self.g16(rec + 4) as usize;
        if self.g16(script) == 0 {
            return Vec::new();
        }
        let lang = script + self.g16(script) as usize;
        let mut out: Vec<u16> = (0..self.g16(lang + 4) as usize).map(|i| self.g16(lang + 6 + 2 * i)).collect();
        let required = self.g16(lang + 2);
        if required != 0xffff {
            out.push(required);
        }
        out
    }

    /// Subtables of each lookup `feature` uses for Latin text in the
    /// GSUB/GPOS table at `table`, in lookup order, unwrapping `extension`
    /// lookups to `kind`.
    fn feature_lookups(&self, table: usize, feature: &[u8; 4], kind: u16, extension: u16) -> Vec<Vec<usize>> {
        if table == 0 {
            return Vec::new();
        }
        let enabled = self.latin_features(table);
        let features = table + self.g16(table + 6) as usize;
        let lookups = table + self.g16(table + 8) as usize;
        let mut indices: Vec<u16> = Vec::new();
        for &i in &enabled {
            let rec = features + 2 + 6 * i as usize;
            if i >= self.g16(features) || self.data.get(rec..rec + 4) != Some(&feature[..]) {
                continue;
            }
            let ft = features + self.g16(rec + 4) as usize;
            for j in 0..self.g16(ft + 2) as usize {
                indices.push(self.g16(ft + 4 + 2 * j));
            }
        }
        indices.sort_unstable();
        indices.dedup();
        let count = self.g16(lookups);
        indices
            .into_iter()
            .filter(|&idx| idx < count)
            .map(|idx| {
                let lookup = lookups + self.g16(lookups + 2 + 2 * idx as usize) as usize;
                let ty = self.g16(lookup);
                (0..self.g16(lookup + 4) as usize)
                    .filter_map(|k| {
                        let sub = lookup + self.g16(lookup + 6 + 2 * k) as usize;
                        if ty == kind {
                            Some(sub)
                        } else if ty == extension && self.g16(sub) == 1 && self.g16(sub + 2) == kind {
                            Some(sub + self.g32(sub + 4) as usize)
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<usize>>()
            })
            .filter(|subtables| !subtables.is_empty())
            .collect()
    }

    /// The first horizontal format 0 subtable of a version 0 `kern` table.
    fn legacy_kern_pairs(&self, kern: usize) -> (usize, usize) {
        if kern == 0 || self.g16(kern) != 0 {
            return (0, 0);
        }
        let mut sub = kern + 4;
        for _ in 0..self.g16(kern + 2) {
            let (len, coverage) = (self.g16(sub + 2) as usize, self.g16(sub + 4));
            // Format 0, horizontal, not minimum or cross-stream.
            if coverage >> 8 == 0 && coverage & 0x7 == 1 {
                return (sub + 14, self.g16(sub + 6) as usize);
            }
            if len == 0 {
                break;
            }
            sub += len;
        }
        (0, 0)
    }

    fn coverage_index(&self, cov: usize, gid: u16) -> Option<usize> {
        let n = self.g16(cov + 2) as usize;
        let (mut lo, mut hi) = (0, n);
        match self.g16(cov) {
            1 => {
                while lo < hi {
                    let mid = (lo + hi) / 2;
                    let g = self.g16(cov + 4 + 2 * mid);
                    match g.cmp(&gid) {
                        std::cmp::Ordering::Equal => return Some(mid),
                        std::cmp::Ordering::Less => lo = mid + 1,
                        std::cmp::Ordering::Greater => hi = mid,
                    }
                }
                None
            }
            2 => {
                while lo < hi {
                    let mid = (lo + hi) / 2;
                    let r = cov + 4 + 6 * mid;
                    let (start, end) = (self.g16(r), self.g16(r + 2));
                    if gid < start {
                        hi = mid;
                    } else if gid > end {
                        lo = mid + 1;
                    } else {
                        return Some(self.g16(r + 4) as usize + (gid - start) as usize);
                    }
                }
                None
            }
            _ => None,
        }
    }

    fn class_of(&self, def: usize, gid: u16) -> usize {
        match self.g16(def) {
            1 => {
                let start = self.g16(def + 2);
                if gid >= start && gid - start < self.g16(def + 4) {
                    self.g16(def + 6 + 2 * (gid - start) as usize) as usize
                } else {
                    0
                }
            }
            2 => {
                let (mut lo, mut hi) = (0, self.g16(def + 2) as usize);
                while lo < hi {
                    let mid = (lo + hi) / 2;
                    let r = def + 4 + 6 * mid;
                    if gid < self.g16(r) {
                        hi = mid;
                    } else if gid > self.g16(r + 2) {
                        lo = mid + 1;
                    } else {
                        return self.g16(r + 4) as usize;
                    }
                }
                0
            }
            _ => 0,
        }
    }

    /// Whether the face has OpenType small capitals; Chrome synthesizes
    /// them only when it doesn't.
    pub(crate) fn has_small_caps(&self) -> bool {
        !self.smcp.is_empty()
    }

    /// `gid` after the `smcp` lookups.
    pub(crate) fn small_cap(&self, gid: usize) -> usize {
        let mut g = gid as u16;
        for lookup in &self.smcp {
            for &sub in lookup {
                let Some(ci) = self.coverage_index(sub + self.g16(sub + 2) as usize, g) else {
                    continue;
                };
                match self.g16(sub) {
                    1 => g = g.wrapping_add(self.g16(sub + 4)),
                    2 if ci < self.g16(sub + 4) as usize => g = self.g16(sub + 6 + 2 * ci),
                    _ => {}
                }
                break;
            }
        }
        g as usize
    }

    /// `kern` advance adjustment between `left` and `right`, in font units.
    pub(crate) fn kerning(&self, left: usize, right: usize) -> i32 {
        let (left, right) = (left as u16, right as u16);
        let (pairs, count) = self.kern_pairs;
        if count > 0 {
            let key = (left as u32) << 16 | right as u32;
            let (mut lo, mut hi) = (0, count);
            while lo < hi {
                let mid = (lo + hi) / 2;
                let rec = pairs + 6 * mid;
                match self.g32(rec).cmp(&key) {
                    std::cmp::Ordering::Equal => return self.g16(rec + 4) as i16 as i32,
                    std::cmp::Ordering::Less => lo = mid + 1,
                    std::cmp::Ordering::Greater => hi = mid,
                }
            }
            return 0;
        }
        let mut total = 0;
        for lookup in &self.kern {
            for &sub in lookup {
                let Some(ci) = self.coverage_index(sub + self.g16(sub + 2) as usize, left) else {
                    continue;
                };
                let (vf1, vf2) = (self.g16(sub + 4), self.g16(sub + 6));
                let (s1, s2) = (2 * vf1.count_ones() as usize, 2 * vf2.count_ones() as usize);
                let x_advance = |rec: usize| {
                    if vf1 & 4 == 0 {
                        0
                    } else {
                        self.g16(rec + 2 * (vf1 & 3).count_ones() as usize) as i16 as i32
                    }
                };
                match self.g16(sub) {
                    1 => {
                        if ci >= self.g16(sub + 8) as usize {
                            continue;
                        }
                        let set = sub + self.g16(sub + 10 + 2 * ci) as usize;
                        let stride = 2 + s1 + s2;
                        let (mut lo, mut hi) = (0, self.g16(set) as usize);
                        let mut found = None;
                        while lo < hi {
                            let mid = (lo + hi) / 2;
                            let rec = set + 2 + stride * mid;
                            match self.g16(rec).cmp(&right) {
                                std::cmp::Ordering::Equal => {
                                    found = Some(rec);
                                    break;
                                }
                                std::cmp::Ordering::Less => lo = mid + 1,
                                std::cmp::Ordering::Greater => hi = mid,
                            }
                        }
                        // A format 1 subtable applies only to listed pairs.
                        let Some(rec) = found else { continue };
                        total += x_advance(rec + 2);
                    }
                    2 => {
                        let c1 = self.class_of(sub + self.g16(sub + 8) as usize, left);
                        let c2 = self.class_of(sub + self.g16(sub + 10) as usize, right);
                        let (n1, n2) = (self.g16(sub + 12) as usize, self.g16(sub + 14) as usize);
                        if c1 < n1 && c2 < n2 {
                            total += x_advance(sub + 16 + (c1 * n2 + c2) * (s1 + s2));
                        }
                    }
                    _ => continue,
                }
                break;
            }
        }
        total
    }

    pub(crate) fn glyph_advance(&self, id: usize) -> u16 {
        let idx = id.min(self.num_metrics.saturating_sub(1));
        self.u16_at(self.hmtx + 4 * idx)
    }

    pub(crate) fn glyph_id(&self, code: u32) -> usize {
        if code > 0xffff {
            return 0;
        }
        let code = code as u16;
        let bytes = self.u16_at(self.cmap_sub + 6) as usize;
        let mut end = self.cmap_sub + 14;
        let limit = end + bytes;
        while end < limit {
            if code <= self.u16_at(end) {
                let start = end + bytes + 2;
                if code < self.u16_at(start) {
                    return 0;
                }
                let range = start + 2 * bytes;
                let roff = self.u16_at(range) as usize;
                let id = if roff != 0 {
                    let delta = (code - self.u16_at(start)) as usize;
                    self.u16_at(range + roff + 2 * delta)
                } else {
                    code
                };
                if id == 0 {
                    return 0;
                }
                let id_delta = self.s16_at(start + bytes) as i32;
                return ((id as i32 + id_delta) & 0xffff) as usize;
            }
            end += 2;
        }
        0
    }

    pub(crate) fn outline(&self, id: usize, budget: &mut i32) -> Option<Vec<Vec<OutlinePt>>> {
        *budget -= 1;
        if *budget < 0 || id == 0 {
            return None;
        }
        let o0 = self.glyph_offset(id);
        let o1 = self.glyph_offset(id + 1);
        if o0 == o1 || self.glyf + o0 + 10 > self.data.len() {
            return None;
        }
        let base = self.glyf + o0;
        let count = self.s16_at(base);
        if count < 0 {
            // Composite glyph
            let mut p = base + 10;
            let mut paths = Vec::new();
            loop {
                if p + 4 > self.data.len() {
                    return None;
                }
                let flags = self.u16_at(p);
                let comp_id = self.u16_at(p + 2) as usize;
                let part = self.outline(comp_id, budget)?;
                if (flags & 2) == 0 {
                    return None;
                }
                p += 4;
                let (dx, dy) = if (flags & 1) != 0 {
                    let dx = self.s16_at(p) as f64;
                    let dy = self.s16_at(p + 2) as f64;
                    p += 4;
                    (dx, dy)
                } else {
                    let dx = (self.data[p] as i8) as f64;
                    let dy = (self.data[p + 1] as i8) as f64;
                    p += 2;
                    (dx, dy)
                };
                let (mut a, mut b, mut c, mut d) = (1.0, 0.0, 0.0, 1.0);
                if (flags & 8) != 0 {
                    let s = self.s16_at(p) as f64 / 16384.0;
                    p += 2;
                    a = s;
                    d = s;
                } else if (flags & 64) != 0 {
                    a = self.s16_at(p) as f64 / 16384.0;
                    d = self.s16_at(p + 2) as f64 / 16384.0;
                    p += 4;
                } else if (flags & 128) != 0 {
                    a = self.s16_at(p) as f64 / 16384.0;
                    b = self.s16_at(p + 2) as f64 / 16384.0;
                    c = self.s16_at(p + 4) as f64 / 16384.0;
                    d = self.s16_at(p + 6) as f64 / 16384.0;
                    p += 8;
                }
                for path in part {
                    paths.push(
                        path.into_iter()
                            .map(|pt| OutlinePt {
                                x: a * pt.x + c * pt.y + dx,
                                y: b * pt.x + d * pt.y + dy,
                                on: pt.on,
                            })
                            .collect(),
                    );
                }
                if (flags & 32) == 0 {
                    break;
                }
            }
            return Some(paths);
        }
        let count = count as usize;
        if count == 0 || count > 128 {
            return None;
        }
        let mut ends = Vec::with_capacity(count);
        for i in 0..count {
            ends.push(self.u16_at(base + 10 + 2 * i) as usize);
        }
        let points = *ends.last()? + 1;
        if points > 4096 {
            return None;
        }
        let mut p = base + 10 + count * 2;
        let instr_len = self.u16_at(p) as usize;
        p += 2 + instr_len;
        let mut flags = Vec::with_capacity(points);
        while flags.len() < points {
            let f = self.data[p];
            p += 1;
            let rep = if (f & 8) != 0 {
                let r = self.data[p] as usize;
                p += 1;
                r
            } else {
                0
            };
            for _ in 0..=rep {
                flags.push(f);
            }
        }
        let mut xs = Vec::with_capacity(points);
        let mut pos = 0i32;
        for &f in &flags {
            if (f & 2) != 0 {
                let v = self.data[p] as i32;
                p += 1;
                pos += if (f & 16) != 0 { v } else { -v };
            } else if (f & 16) == 0 {
                pos += self.s16_at(p) as i32;
                p += 2;
            }
            xs.push(pos as f64);
        }
        let mut ys = Vec::with_capacity(points);
        pos = 0;
        for &f in &flags {
            if (f & 4) != 0 {
                let v = self.data[p] as i32;
                p += 1;
                pos += if (f & 32) != 0 { v } else { -v };
            } else if (f & 32) == 0 {
                pos += self.s16_at(p) as i32;
                p += 2;
            }
            ys.push(pos as f64);
        }

        let mut out = Vec::with_capacity(count);
        let mut first = 0usize;
        for end in ends {
            let mut contour = Vec::new();
            for i in first..=end {
                let j = if i == end { first } else { i + 1 };
                let on_i = (flags[i] & 1) != 0;
                let on_j = (flags[j] & 1) != 0;
                contour.push(OutlinePt {
                    x: xs[i],
                    y: ys[i],
                    on: on_i,
                });
                if !on_i && !on_j {
                    contour.push(OutlinePt {
                        x: (xs[i] + xs[j]) * 0.5,
                        y: (ys[i] + ys[j]) * 0.5,
                        on: true,
                    });
                }
            }
            first = end + 1;
            if !contour.is_empty() && !contour[0].on {
                let first_pt = contour.remove(0);
                contour.push(first_pt);
            }
            out.push(contour);
        }
        Some(out)
    }
}

fn load_system_font(style: u8) -> Option<ParsedFont> {
    if style == 4 {
        if let Some(f) = ParsedFont::parse(MERRIWEATHER_BLACK.to_vec()) {
            return Some(f);
        }
    }
    let candidates: Vec<PathBuf> = if style == 4 {
        #[cfg(windows)]
        {
            let win = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".to_string());
            vec![
                PathBuf::from(&win).join("Fonts").join("georgiab.ttf"),
                PathBuf::from(&win).join("Fonts").join("georgia.ttf"),
                PathBuf::from(&win).join("Fonts").join("timesbd.ttf"),
            ]
        }
        #[cfg(not(windows))]
        {
            vec![
                PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSerif-Bold.ttf"),
                PathBuf::from("/usr/share/fonts/truetype/liberation2/LiberationSerif-Bold.ttf"),
                PathBuf::from("/usr/share/fonts/truetype/liberation/LiberationSerif-Bold.ttf"),
                PathBuf::from("/System/Library/Fonts/Supplemental/Georgia Bold.ttf"),
                PathBuf::from("/Library/Fonts/Georgia Bold.ttf"),
            ]
        }
    } else if style == 5 || style == 6 {
        let bold = style == 5;
        #[cfg(windows)]
        {
            let win = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".to_string());
            if bold {
                vec![
                    PathBuf::from(&win).join("Fonts").join("tahomabd.ttf"),
                    PathBuf::from(&win).join("Fonts").join("arialbd.ttf"),
                    PathBuf::from(&win).join("Fonts").join("segoeuib.ttf"),
                ]
            } else {
                vec![
                    PathBuf::from(&win).join("Fonts").join("tahoma.ttf"),
                    PathBuf::from(&win).join("Fonts").join("arial.ttf"),
                    PathBuf::from(&win).join("Fonts").join("segoeui.ttf"),
                ]
            }
        }
        #[cfg(not(windows))]
        {
            if bold {
                vec![
                    PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"),
                    PathBuf::from("/usr/share/fonts/truetype/liberation2/LiberationSans-Bold.ttf"),
                    PathBuf::from("/System/Library/Fonts/Supplemental/Tahoma Bold.ttf"),
                    PathBuf::from("/System/Library/Fonts/Supplemental/Arial Bold.ttf"),
                ]
            } else {
                vec![
                    PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
                    PathBuf::from("/usr/share/fonts/truetype/liberation2/LiberationSans-Regular.ttf"),
                    PathBuf::from("/System/Library/Fonts/Supplemental/Tahoma.ttf"),
                    PathBuf::from("/System/Library/Fonts/Supplemental/Arial.ttf"),
                ]
            }
        }
    } else {
        let suffix = match style {
            1 => "b",
            2 => "i",
            3 => "z",
            _ => "",
        };
        #[cfg(not(windows))]
        let weight = match style {
            1 => "Bold",
            2 => "Oblique",
            3 => "BoldOblique",
            _ => "Book",
        };
        #[cfg(windows)]
        {
            let win = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".to_string());
            vec![
                PathBuf::from(&win)
                    .join("Fonts")
                    .join(format!("consola{suffix}.ttf")),
                PathBuf::from(&win).join("Fonts").join("courbd.ttf"),
            ]
        }
        #[cfg(not(windows))]
        {
            let dejavu = if style == 0 {
                "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf".to_string()
            } else {
                format!("/usr/share/fonts/truetype/dejavu/DejaVuSansMono-{weight}.ttf")
            };
            vec![
                PathBuf::from(dejavu),
                PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf"),
                PathBuf::from("/usr/share/fonts/truetype/liberation2/LiberationMono-Bold.ttf"),
                PathBuf::from("/System/Library/Fonts/Supplemental/Courier New Bold.ttf"),
            ]
        }
    };

    for path in candidates {
        if let Ok(bytes) = fs::read(&path) {
            if let Some(f) = ParsedFont::parse(bytes) {
                return Some(f);
            }
        }
    }
    if style >= 4 {
        return load_system_font(if style == 6 { 0 } else { 1 });
    }
    None
}

fn rasterize(
    font: &ParsedFont,
    contours: &[Vec<OutlinePt>],
    cw: usize,
    ch: usize,
    glyph_adv: u16,
    style: u8,
) -> RasterGlyph {
    let proportional = style >= 4;
    let cw_f = cw as f64;
    let ch_f = ch as f64;
    let scale = if proportional {
        (ch_f / (font.em as f64 * 1.08)).min((cw_f * 1.45) / (font.advance.max(1) as f64))
    } else {
        (cw_f / font.advance as f64).min(ch_f / font.em as f64)
    };
    let baseline = ((ch_f + font.cap as f64 * scale) * 0.5).round();

    let mut adv = cw as i32;
    let mut off_x = 0i32;
    let mut draw_w = cw;
    if proportional {
        adv = (glyph_adv as f64 * scale).round().max(2.0) as i32;
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        for c in contours {
            for pt in c {
                let px = pt.x * scale;
                if px < min_x {
                    min_x = px;
                }
                if px > max_x {
                    max_x = px;
                }
            }
        }
        if min_x.is_finite() {
            off_x = if min_x < 0.0 { (-min_x).ceil() as i32 } else { 0 };
            draw_w = ((adv + off_x) as usize).max((max_x + off_x as f64).ceil() as usize + 1);
        } else {
            draw_w = adv.max(1) as usize;
        }
    }

    let mut edges: Vec<((f64, f64), (f64, f64))> = Vec::new();
    for contour in contours {
        if contour.is_empty() {
            continue;
        }
        let mut pts: Vec<OutlinePt> = contour
            .iter()
            .map(|pt| OutlinePt {
                x: if proportional {
                    off_x as f64 + pt.x * scale
                } else {
                    (cw_f - font.advance as f64 * scale) * 0.5 + pt.x * scale
                },
                y: baseline - pt.y * scale,
                on: pt.on,
            })
            .collect();
        pts.push(pts[0]);
        let mut i = 1;
        while i < pts.len() {
            let a = pts[i - 1];
            let b = pts[i];
            if b.on {
                edges.push(((a.x, a.y), (b.x, b.y)));
                i += 1;
            } else if i + 1 < pts.len() {
                let c = pts[i + 1];
                let mut last = (a.x, a.y);
                for step in 1..=6 {
                    let t = step as f64 / 6.0;
                    let u = 1.0 - t;
                    let nx = u * u * a.x + 2.0 * u * t * b.x + t * t * c.x;
                    let ny = u * u * a.y + 2.0 * u * t * b.y + t * t * c.y;
                    edges.push((last, (nx, ny)));
                    last = (nx, ny);
                }
                i += 2;
            } else {
                break;
            }
        }
    }

    let width = draw_w + 2;
    let height = ch + 2;
    let mut ink = vec![0u8; width * height * 4];
    let mut cross = Vec::with_capacity(16);
    for row in 0..(ch * 4) {
        let y = (row as f64 + 0.5) * 0.25;
        cross.clear();
        for &(a, b) in &edges {
            if (a.1 > y) != (b.1 > y) {
                cross.push(a.0 + (b.0 - a.0) * (y - a.1) / (b.1 - a.1));
            }
        }
        cross.sort_by(|a, b| a.total_cmp(b));
        let mut idx = 1;
        while idx < cross.len() {
            let left = cross[idx - 1].max(0.0);
            let right = cross[idx].min(draw_w as f64);
            let mut x = left.floor() as isize;
            while (x as f64) < right {
                if x >= 0 && (x as usize) < draw_w {
                    let cov = (right.min((x + 1) as f64) - left.max(x as f64)).max(0.0);
                    let p = ((1 + (row >> 2)) * width + (x as usize) + 1) * 4 + 3;
                    let add = (63.75 * cov).round() as u32;
                    ink[p] = (ink[p] as u32 + add).min(255) as u8;
                }
                x += 1;
            }
            idx += 2;
        }
    }

    // Authentic Cookie Clicker CSS text-shadow:
    // - Display serif (Merriweather-Black): soft downward shadow (`0px 1px 4px #000`)
    // - Body sans & mono (Tahoma / Consolas): crisp 1px drop shadow (`0px 1px 0px #000`)
    // Avoids heavy 3x3 stroke-outline bloating on small UI labels.
    let mut shadow = vec![0u8; ink.len()];
    for y in 1..height.saturating_sub(1) {
        for x in 1..width.saturating_sub(1) {
            let a = ink[(y * width + x) * 4 + 3];
            if a == 0 {
                continue;
            }
            if style == 4 {
                const TAPS: &[(isize, isize, f64)] = &[
                    (0, 1, 0.90),
                    (-1, 1, 0.50),
                    (1, 1, 0.50),
                    (-1, 0, 0.25),
                    (1, 0, 0.25),
                    (0, -1, 0.18),
                ];
                for &(dx, dy, factor) in TAPS {
                    let s = (a as f64 * factor).round() as u8;
                    let ny = (y as isize + dy) as usize;
                    let nx = (x as isize + dx) as usize;
                    let j = (ny * width + nx) * 4 + 3;
                    if s > shadow[j] {
                        shadow[j] = s;
                    }
                }
            } else {
                const TAPS: &[(isize, isize, f64)] = &[
                    (0, 1, 0.85),
                    (1, 1, 0.35),
                ];
                for &(dx, dy, factor) in TAPS {
                    let s = (a as f64 * factor).round() as u8;
                    let ny = (y as isize + dy) as usize;
                    let nx = (x as isize + dx) as usize;
                    let j = (ny * width + nx) * 4 + 3;
                    if s > shadow[j] {
                        shadow[j] = s;
                    }
                }
            }
        }
    }

    RasterGlyph {
        ink: Arc::new(RgbaBitmap {
            width,
            height,
            data: ink,
        }),
        shadow: Arc::new(RgbaBitmap {
            width,
            height,
            data: shadow,
        }),
        adv,
        off_x,
    }
}

pub struct FontCache {
    fonts: [Option<Option<ParsedFont>>; 7],
    glyphs: HashMap<(u8, usize, usize, char), Option<Arc<RasterGlyph>>>,
}

impl Default for FontCache {
    fn default() -> Self {
        Self::new()
    }
}

impl FontCache {
    pub fn new() -> Self {
        Self {
            fonts: [None, None, None, None, None, None, None],
            glyphs: HashMap::new(),
        }
    }

    pub fn space_advance(&mut self, style: u8, cw: usize, ch: usize) -> i32 {
        let style = style.min(6);
        if style < 4 {
            return cw.max(1) as i32;
        }
        if self.fonts[style as usize].is_none() {
            self.fonts[style as usize] = Some(load_system_font(style));
        }
        if let Some(Some(ref font)) = self.fonts[style as usize] {
            let cw_f = cw.max(1) as f64;
            let ch_f = ch.max(1) as f64;
            let scale = (ch_f / (font.em as f64 * 1.08)).min((cw_f * 1.45) / (font.advance.max(1) as f64));
            let sp_gid = font.glyph_id(32);
            let adv = if sp_gid != 0 {
                font.glyph_advance(sp_gid)
            } else {
                (font.em / 3).max(1)
            };
            return (adv as f64 * scale).round().max((cw_f * 0.40).round()).max(3.0) as i32;
        }
        (cw.max(1) as f64 * 0.50).round().max(3.0) as i32
    }

    pub fn glyph_with_fallback(
        &mut self,
        style: u8,
        cw: usize,
        ch: usize,
        c: char,
    ) -> Option<(u8, Arc<RasterGlyph>)> {
        let primary = style.min(6);
        if let Some(g) = self.glyph(primary, cw, ch, c) {
            return Some((primary, g));
        }
        let fallbacks: &[u8] = match primary {
            4 => &[5, 1],
            5 => &[1],
            6 => &[0],
            _ => &[],
        };
        for &fb in fallbacks {
            if let Some(g) = self.glyph(fb, cw, ch, c) {
                return Some((fb, g));
            }
        }
        None
    }

    pub fn glyph(&mut self, style: u8, cw: usize, ch: usize, c: char) -> Option<Arc<RasterGlyph>> {
        let style = style.min(6);
        let key = (style, cw, ch, c);
        if let Some(cached) = self.glyphs.get(&key) {
            return cached.clone();
        }
        if self.fonts[style as usize].is_none() {
            self.fonts[style as usize] = Some(load_system_font(style));
        }
        let result = self.fonts[style as usize]
            .as_ref()
            .and_then(|opt| opt.as_ref())
            .and_then(|font| {
                let cp = c as u32;
                let gid = font.glyph_id(cp);
                let mut budget = 24;
                let contours = font.outline(gid, &mut budget)?;
                let adv = if gid != 0 {
                    font.glyph_advance(gid)
                } else {
                    font.advance
                };
                Some(Arc::new(rasterize(
                    font,
                    &contours,
                    cw.max(1),
                    ch.max(1),
                    adv,
                    style,
                )))
            });
        if self.glyphs.len() >= 3072 {
            self.glyphs.clear();
        }
        self.glyphs.insert(key, result.clone());
        result
    }
}
