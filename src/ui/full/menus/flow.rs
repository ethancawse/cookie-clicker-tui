//! Inline formatting for `#menu` content: text runs, `<br>`, padding and
//! inline-blocks laid out like Chrome with `line-height: 1` (the game sets it on
//! `body`), word wrapping, `text-align` and a left float.

use crate::tui::screen::ScreenBuffer;
use crate::ui::css::{self, line_metrics, measure, Align, Css, Font, PxRect, Shadow, TextStyle};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deco {
    None,
    /// `a`: underlined.
    Underline,
    /// `.listing label`: `border-bottom: 1px dashed rgba(255,255,255,0.25)`.
    Label,
}

/// Computed style of a text run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sty {
    pub font: Font,
    /// `0xAARRGGBB`.
    pub color: u32,
    pub opacity: f64,
    pub deco: Deco,
    pub shadows: &'static [Shadow],
}

impl Sty {
    pub const fn new(font: Font, color: u32) -> Self {
        Self { font, color, opacity: 1.0, deco: Deco::None, shadows: &[] }
    }
    pub const fn opacity(mut self, o: f64) -> Self {
        self.opacity = o;
        self
    }
    pub const fn deco(mut self, d: Deco) -> Self {
        self.deco = d;
        self
    }
    pub const fn shadows(mut self, s: &'static [Shadow]) -> Self {
        self.shadows = s;
        self
    }
    pub fn text_style(&self) -> TextStyle<'static> {
        TextStyle::new(self.font, self.color).shadows(self.shadows).opacity(self.opacity)
    }
}

/// Vertical extent of an inline box around the baseline.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vert {
    pub above: f64,
    pub below: f64,
}

impl Vert {
    /// A text inline box with `line-height` equal to its font size.
    pub fn text(font: &Font) -> Self {
        let above = line_metrics(font).baseline_in(font.size);
        Vert { above, below: font.size - above }
    }
    /// An inline-block of margin-box height `h` whose baseline is
    /// `baseline_from_top` below its margin-box top.
    pub fn baseline(h: f64, baseline_from_top: f64) -> Self {
        Vert { above: baseline_from_top, below: h - baseline_from_top }
    }
    /// `vertical-align: middle` against a parent whose font is `parent`.
    pub fn middle(h: f64, parent: &Font) -> Self {
        let half_x = x_height(parent) / 2.0;
        Vert { above: h / 2.0 + half_x, below: h / 2.0 - half_x }
    }
}

/// OS/2 x-height of Tahoma, the menus' body font.
fn x_height(f: &Font) -> f64 {
    f.size * 1117.0 / 2048.0
}

#[derive(Clone, Debug)]
pub enum Inl {
    Text(String, Sty),
    /// Unbreakable horizontal padding that belongs to the adjacent text
    /// (an inline element's `padding-left`/`padding-right`).
    Pad(f64, Sty),
    /// An inline-block: `key` names it for the caller, `w` is its margin-box
    /// advance.
    Atom { key: usize, w: f64, v: Vert },
    Br,
}

impl Inl {
    pub fn text(s: impl Into<String>, sty: Sty) -> Self {
        Inl::Text(s.into(), sty)
    }
}

#[derive(Clone, Debug)]
pub enum PKind {
    Text(String, Sty),
    Pad(Sty),
    Atom(usize),
}

/// One positioned piece. `y` of an atom is its margin-box top; of text, the
/// baseline.
#[derive(Clone, Debug)]
pub struct Placed {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub line: u32,
    pub kind: PKind,
}

#[derive(Clone, Debug, Default)]
pub struct Laid {
    pub items: Vec<Placed>,
    /// Line boxes: (top, bottom).
    pub lines: Vec<(f64, f64)>,
    pub h: f64,
}

impl Laid {
    pub fn offset(&mut self, dx: f64, dy: f64) {
        for p in &mut self.items {
            p.x += dx;
            p.y += dy;
        }
        for l in &mut self.lines {
            l.0 += dy;
            l.1 += dy;
        }
    }
}

struct Tok {
    kind: TK,
    w: f64,
    /// Width of a collapsible space after this token.
    space: f64,
    brk_before: bool,
}

enum TK {
    Word(String, Sty),
    Pad(Sty),
    Atom(usize, Vert),
    Br,
}

/// The containing block of an inline formatting context.
#[derive(Clone, Copy, Debug)]
pub struct Bx {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub align: Align,
    /// The block's own font (the strut).
    pub strut: Font,
    /// A left float: (margin-box width, bottom y). Lines starting above its
    /// bottom are shortened.
    pub float: Option<(f64, f64)>,
}

impl Bx {
    pub fn new(x: f64, y: f64, w: f64, strut: Font) -> Self {
        Self { x, y, w, align: Align::Left, strut, float: None }
    }
    pub fn align(mut self, a: Align) -> Self {
        self.align = a;
        self
    }
}

fn tokenize(items: &[Inl]) -> Vec<Tok> {
    let mut toks: Vec<Tok> = Vec::with_capacity(items.len() * 4);
    let breakable_after = |t: Option<&Tok>| match t {
        None => true,
        Some(t) => t.space > 0.0 || matches!(t.kind, TK::Atom(..) | TK::Br),
    };
    for it in items {
        match it {
            Inl::Text(s, sty) => {
                let space = measure(&sty.font, " ", 0.0);
                for (i, part) in s.split(' ').enumerate() {
                    if i > 0 {
                        if let Some(last) = toks.last_mut() {
                            if !matches!(last.kind, TK::Br) && last.space == 0.0 {
                                last.space = space;
                            }
                        }
                    }
                    if part.is_empty() {
                        continue;
                    }
                    // Chrome may also break after a hyphen between letters.
                    let mut brk_before = breakable_after(toks.last());
                    for piece in split_hyphens(part) {
                        toks.push(Tok { kind: TK::Word(piece.to_string(), *sty), w: measure(&sty.font, piece, 0.0), space: 0.0, brk_before });
                        brk_before = true;
                    }
                }
            }
            Inl::Pad(w, sty) => {
                let brk_before = breakable_after(toks.last());
                toks.push(Tok { kind: TK::Pad(*sty), w: *w, space: 0.0, brk_before });
            }
            Inl::Atom { key, w, v } => {
                toks.push(Tok { kind: TK::Atom(*key, *v), w: *w, space: 0.0, brk_before: true });
            }
            Inl::Br => toks.push(Tok { kind: TK::Br, w: 0.0, space: 0.0, brk_before: true }),
        }
    }
    toks
}

/// `word` split after each `-` that sits between two alphanumerics.
fn split_hyphens(word: &str) -> impl Iterator<Item = &str> {
    let b = word.as_bytes();
    let mut start = 0;
    let mut cuts = Vec::new();
    for i in 1..b.len().saturating_sub(1) {
        if b[i] == b'-' && b[i - 1].is_ascii_alphanumeric() && b[i + 1].is_ascii_alphanumeric() {
            cuts.push(i + 1);
        }
    }
    cuts.push(word.len());
    cuts.into_iter().map(move |end| {
        let s = &word[start..end];
        start = end;
        s
    })
}

/// Lay out `items` in `bx`. Positions are absolute.
pub fn layout(items: &[Inl], bx: Bx) -> Laid {
    let toks = tokenize(items);
    let strut = Vert::text(&bx.strut);
    let mut out = Laid::default();
    let mut y = bx.y;
    let mut i = 0;
    let mut line: Vec<usize> = Vec::new();
    let mut cur_w = 0.0;
    let indent_at = |y: f64| match bx.float {
        Some((fw, bottom)) if y < bottom => fw,
        _ => 0.0,
    };
    while i < toks.len() {
        if matches!(toks[i].kind, TK::Br) {
            y = finish_line(&mut out, &toks, &line, y, bx, indent_at(y), cur_w, strut);
            line.clear();
            cur_w = 0.0;
            i += 1;
            continue;
        }
        // An unbreakable chunk.
        let mut j = i + 1;
        let mut chunk_w = toks[i].w;
        while j < toks.len() && !toks[j].brk_before {
            chunk_w += toks[j - 1].space + toks[j].w;
            j += 1;
        }
        let avail = bx.w - indent_at(y);
        let gap = line.last().map_or(0.0, |&k| toks[k].space);
        if !line.is_empty() && cur_w + gap + chunk_w > avail + 0.01 {
            y = finish_line(&mut out, &toks, &line, y, bx, indent_at(y), cur_w, strut);
            line.clear();
            cur_w = 0.0;
        }
        if !line.is_empty() {
            cur_w += gap;
        }
        cur_w += chunk_w;
        line.extend(i..j);
        i = j;
    }
    if !line.is_empty() {
        y = finish_line(&mut out, &toks, &line, y, bx, indent_at(y), cur_w, strut);
    }
    out.h = y - bx.y;
    out
}

#[allow(clippy::too_many_arguments)]
fn finish_line(out: &mut Laid, toks: &[Tok], line: &[usize], top: f64, bx: Bx, indent: f64, line_w: f64, strut: Vert) -> f64 {
    let mut v = strut;
    for &k in line {
        let tv = match &toks[k].kind {
            TK::Word(_, s) | TK::Pad(s) => Vert::text(&s.font),
            TK::Atom(_, av) => *av,
            TK::Br => continue,
        };
        v.above = v.above.max(tv.above);
        v.below = v.below.max(tv.below);
    }
    let baseline = top + v.above;
    let avail = bx.w - indent;
    let mut x = bx.x
        + indent
        + match bx.align {
            Align::Left => 0.0,
            Align::Center => (avail - line_w) / 2.0,
            Align::Right => avail - line_w,
        };
    let ln = out.lines.len() as u32;
    for (n, &k) in line.iter().enumerate() {
        let t = &toks[k];
        let gap = if n > 0 { toks[line[n - 1]].space } else { 0.0 };
        match &t.kind {
            TK::Word(s, sty) => {
                // Merge with the previous word of the same style on this line.
                if let Some(prev) = out.items.last_mut().filter(|p| p.line == ln && n > 0) {
                    if let PKind::Text(ps, psty) = &mut prev.kind {
                        if psty == sty {
                            if gap > 0.0 {
                                ps.push(' ');
                            }
                            ps.push_str(s);
                            prev.w += gap + t.w;
                            x += gap + t.w;
                            continue;
                        }
                    }
                }
                x += gap;
                out.items.push(Placed { x, y: baseline, w: t.w, line: ln, kind: PKind::Text(s.clone(), *sty) });
            }
            TK::Pad(sty) => {
                x += gap;
                out.items.push(Placed { x, y: baseline, w: t.w, line: ln, kind: PKind::Pad(*sty) });
            }
            TK::Atom(key, av) => {
                x += gap;
                out.items.push(Placed { x, y: baseline - av.above, w: t.w, line: ln, kind: PKind::Atom(*key) });
            }
            TK::Br => continue,
        }
        x += t.w;
    }
    let bottom = baseline + v.below;
    out.lines.push((top, bottom));
    bottom
}

type DecoRun = Option<(u32, f64, f64, f64, Sty)>;

/// Draw text and decorations of `laid` shifted by `dy`, skipping lines
/// outside `vis` (y range, already shifted). Atoms go to
/// `atom(screen, key, x, margin_top)`.
pub fn draw(
    screen: &mut ScreenBuffer,
    c: &Css,
    laid: &Laid,
    dy: f64,
    vis: (f64, f64),
    mut atom: impl FnMut(&mut ScreenBuffer, usize, f64, f64),
) {
    let mut run: DecoRun = None;
    let flush = |screen: &mut ScreenBuffer, run: &mut DecoRun| {
        if let Some((_, x0, x1, base, sty)) = run.take() {
            label_border(screen, c, x0, x1, base, &sty);
        }
    };
    for p in &laid.items {
        let (top, bottom) = laid.lines[p.line as usize];
        if bottom + dy < vis.0 - 16.0 || top + dy > vis.1 + 16.0 {
            flush(screen, &mut run);
            continue;
        }
        let label = match &p.kind {
            PKind::Text(_, s) | PKind::Pad(s) => (s.deco == Deco::Label).then_some(*s),
            PKind::Atom(_) => None,
        };
        match label {
            Some(sty) => match &mut run {
                Some((ln, _, x1, _, _)) if *ln == p.line => *x1 = p.x + p.w,
                _ => {
                    flush(screen, &mut run);
                    run = Some((p.line, p.x, p.x + p.w, p.y + dy, sty));
                }
            },
            None => flush(screen, &mut run),
        }
        match &p.kind {
            PKind::Text(s, sty) => {
                css::text(screen, c, p.x, p.y + dy, s, &sty.text_style());
                if sty.deco == Deco::Underline {
                    let r = PxRect::new(p.x, p.y + dy + 1.0, p.w, 1.0);
                    let a = ((sty.color >> 24) as f64 * sty.opacity).round() as u32;
                    css::fill(screen, c, &r, (a << 24) | (sty.color & 0xffffff));
                }
            }
            PKind::Pad(_) => {}
            PKind::Atom(key) => atom(screen, *key, p.x, p.y + dy),
        }
    }
    flush(screen, &mut run);
}

/// `.listing label` dashed bottom border under one line fragment.
fn label_border(screen: &mut ScreenBuffer, c: &Css, x0: f64, x1: f64, baseline: f64, sty: &Sty) {
    let d = line_metrics(&sty.font).descent;
    let r = PxRect::new(x0, baseline + d + 2.0, x1 - x0, 1.0);
    let z = c.zoom;
    css::paint(screen, c, &r, "menu-dash", &Default::default(), move |x, _, _, _| {
        if ((x as f64 / z) as usize) % 5 < 3 {
            [255, 255, 255, 64]
        } else {
            [0, 0, 0, 0]
        }
    });
}
