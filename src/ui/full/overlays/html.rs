//! A small HTML/CSS layout engine for the game's floating boxes.
//!
//! Tooltips, notes and prompts receive the same HTML the original builds
//! (`crateTooltip`, `Game.Notify`, `Game.Prompt`), so this lays it out the way
//! Chrome does with `style.css`: block flow with collapsing margins, floats,
//! inline formatting with baseline alignment, inline-blocks and shrink-to-fit
//! widths. The result is a list of paint ops in CSS px relative to the content
//! box origin, plus the boxes of elements carrying `data-hit` (clickable) and
//! `data-scroll` (scrollable) attributes.

use std::cell::RefCell;

use crate::tui::richtext::decode_entities;
use crate::tui::screen::{BlitOpts, ScreenBuffer};
use crate::tui::sprites::SpriteAtlas;
use crate::ui::css::{self, line_metrics, measure, Align, Css, Family, Font, PxRect, Shadow, TextStyle};
use crate::ui::state::UiState;

use super::paint as gfx;

/* --------------------------------------------------------------------------
   DOM
   -------------------------------------------------------------------------- */

#[derive(Debug, Clone)]
pub enum Node {
    Text(String),
    El(El),
}

#[derive(Debug, Clone, Default)]
pub struct El {
    pub tag: String,
    pub id: String,
    pub class: Vec<String>,
    pub style: Vec<(String, String)>,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

impl El {
    fn has(&self, c: &str) -> bool {
        self.class.iter().any(|k| k == c)
    }
    pub fn attr(&self, k: &str) -> Option<&str> {
        self.attrs.iter().rev().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
    }
}

const VOID: &[&str] = &["br", "input", "img", "hr", "wbr", "meta", "link"];

/// Parse an HTML fragment. Unknown tags become generic inline elements;
/// unmatched closing tags are ignored.
pub fn parse(html: &str) -> Vec<Node> {
    let mut stack: Vec<El> = vec![El::default()];
    let b = html.as_bytes();
    let mut i = 0;
    let mut text_start = 0;
    let flush = |stack: &mut Vec<El>, s: &str| {
        if !s.is_empty() {
            stack.last_mut().unwrap().children.push(Node::Text(decode_entities(s)));
        }
    };
    while i < b.len() {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        let rest = &html[i..];
        if rest.starts_with("<!--") {
            flush(&mut stack, &html[text_start..i]);
            i = rest.find("-->").map(|p| i + p + 3).unwrap_or(b.len());
            text_start = i;
            continue;
        }
        let Some(end) = tag_end(rest) else {
            i += 1;
            continue;
        };
        let inner = &rest[1..end];
        let first = inner.chars().next().unwrap_or(' ');
        if !(first.is_ascii_alphabetic() || first == '/') {
            i += 1;
            continue;
        }
        flush(&mut stack, &html[text_start..i]);
        i += end + 1;
        text_start = i;
        if let Some(name) = inner.strip_prefix('/') {
            let name = name.trim().to_ascii_lowercase();
            if let Some(pos) = stack.iter().rposition(|e| e.tag == name) {
                if pos > 0 {
                    while stack.len() > pos {
                        let el = stack.pop().unwrap();
                        stack.last_mut().unwrap().children.push(Node::El(el));
                    }
                }
            }
            continue;
        }
        let self_close = inner.ends_with('/');
        let el = parse_tag(inner.trim_end_matches('/'));
        if self_close || VOID.contains(&el.tag.as_str()) {
            stack.last_mut().unwrap().children.push(Node::El(el));
        } else {
            stack.push(el);
        }
    }
    flush(&mut stack, &html[text_start..]);
    while stack.len() > 1 {
        let el = stack.pop().unwrap();
        stack.last_mut().unwrap().children.push(Node::El(el));
    }
    stack.pop().unwrap().children
}

fn tag_end(s: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    for (i, c) in s.char_indices().skip(1) {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == '>' => return Some(i),
            None if c == '<' => return None,
            None => {}
        }
    }
    None
}

fn parse_tag(inner: &str) -> El {
    let mut el = El::default();
    let name_end = inner.find(|c: char| c.is_whitespace()).unwrap_or(inner.len());
    el.tag = inner[..name_end].to_ascii_lowercase();
    let mut rest = inner[name_end..].trim_start();
    while !rest.is_empty() {
        let key_end = rest.find(|c: char| c == '=' || c.is_whitespace()).unwrap_or(rest.len());
        let key = rest[..key_end].to_ascii_lowercase();
        rest = rest[key_end..].trim_start();
        let mut val = String::new();
        if let Some(r) = rest.strip_prefix('=') {
            let r = r.trim_start();
            if let Some(q) = r.chars().next().filter(|c| *c == '"' || *c == '\'') {
                let close = r[1..].find(q).map(|p| p + 1).unwrap_or(r.len());
                val = r[1..close].to_string();
                rest = r.get(close + 1..).unwrap_or("").trim_start();
            } else {
                let e = r.find(char::is_whitespace).unwrap_or(r.len());
                val = r[..e].to_string();
                rest = r[e..].trim_start();
            }
        }
        if key.is_empty() {
            break;
        }
        let val = decode_entities(&val);
        match key.as_str() {
            "class" => el.class = val.split_whitespace().map(str::to_string).collect(),
            "id" => el.id = val,
            "style" => {
                for decl in val.split(';') {
                    if let Some((k, v)) = decl.split_once(':') {
                        el.style.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
                    }
                }
            }
            _ => el.attrs.push((key, val)),
        }
    }
    el
}

/// Escape text for inclusion in generated HTML.
pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/* --------------------------------------------------------------------------
   Style
   -------------------------------------------------------------------------- */

/// Which stylesheet context the fragment lives in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ctx {
    /// `#tooltip.framed`
    Tooltip,
    /// `#prompt.framed` / `.framed.prompt` (`#toggleBox`)
    Prompt,
    /// `#notes .note.framed`
    Note,
    /// `#particles .particle` (outside `.framed`)
    Particle,
    /// `#offGameMessage` and other unframed text
    Plain,
}

impl Ctx {
    fn framed(self) -> bool {
        matches!(self, Ctx::Tooltip | Ctx::Prompt | Ctx::Note)
    }
}

pub const SH_FRAMED: &[Shadow] = &[Shadow::new(0.0, 1.0, 1.0, 0xff000000)];
pub const SH_NAME: &[Shadow] = &[
    Shadow::new(0.0, -2.0, 4.0, 0x66ffffc8),
    Shadow::new(0.0, 1.0, 0.0, 0xff646464),
    Shadow::new(0.0, 2.0, 4.0, 0xff000000),
];
pub const SH_FANCY: &[Shadow] = &[
    Shadow::new(0.0, 1.0, 0.0, 0xff733726),
    Shadow::new(0.0, 2.0, 0.0, 0xff875626),
    Shadow::new(0.0, 2.0, 1.0, 0xff000000),
    Shadow::new(0.0, 2.0, 3.0, 0xff000000),
];
pub const SH_BLOCK: &[Shadow] = &[Shadow::new(0.0, 1.0, 0.0, 0xff000000)];
pub const SH_TAG: &[Shadow] = &[Shadow::new(0.0, 1.0, 0.0, 0x40ffffff)];
pub const SH_TITLE: &[Shadow] = &[Shadow::new(0.0, 1.0, 4.0, 0xff000000)];
pub const SH_PARTICLE: &[Shadow] = &[Shadow::new(1.0, 1.0, 1.0, 0xff000000), Shadow::new(0.0, 0.0, 6.0, 0xff000000)];
pub const SH_REMAINING: &[Shadow] = &[Shadow::new(0.0, 0.0, 2.0, 0xff000000), Shadow::new(0.0, 1.0, 0.0, 0xff000000)];
pub const SH_LANG: &[Shadow] = &[Shadow::new(0.0, 1.0, 2.0, 0xff000000)];
pub const SH_CLOSE: &[Shadow] = &[Shadow::new(0.0, 0.0, 2.0, 0xff000000), Shadow::new(0.0, 0.0, 1.0, 0xff000000)];
pub const SH_CLOSE_HOVER: &[Shadow] = &[Shadow::new(0.0, 0.0, 2.0, 0xffffffff)];

/// Inherited properties.
#[derive(Clone, Copy, Debug)]
pub struct Inh {
    pub font: Font,
    pub color: u32,
    pub shadows: &'static [Shadow],
    /// Absolute `line-height` in CSS px.
    pub lh: f64,
    /// `line-height` as a number (recomputed when the font size changes).
    pub lh_factor: Option<f64>,
    pub align: Align,
    /// Accumulated `opacity` of the ancestors and the element itself.
    pub alpha: f64,
    pub underline: bool,
    /// Inside `.green`/`.red`/`.gray`: `b` keeps the color.
    pub colored: bool,
}

impl Inh {
    /// `.framed` body text: Tahoma 13px `#ccc`, `line-height:100%`.
    pub fn framed() -> Self {
        Inh {
            font: Font::new(Family::Tahoma, 13.0),
            color: 0xffcccccc,
            shadows: SH_FRAMED,
            lh: 13.0,
            lh_factor: None,
            align: Align::Left,
            alpha: 1.0,
            underline: false,
            colored: false,
        }
    }
    pub fn centered(mut self) -> Self {
        self.align = Align::Center;
        self
    }
    fn set_size(&mut self, size: f64) {
        self.font.size = size;
        if let Some(f) = self.lh_factor {
            self.lh = size * f;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Disp {
    Block,
    Inline,
    InlineBlock,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Fl {
    None,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug)]
enum Len {
    Px(f64),
    Pct(f64),
}

impl Len {
    fn of(self, base: f64) -> f64 {
        match self {
            Len::Px(v) => v,
            Len::Pct(p) => base * p / 100.0,
        }
    }
}

/// Element-specific painting that `style.css` does with pseudo-elements,
/// borders and box-shadows.
#[derive(Clone, Debug, PartialEq)]
enum Deco {
    None,
    Line,
    Tag,
    DescBlock,
    Block,
    Option,
    Crate { enabled: bool, highlighted: bool, noframe: bool },
    Icon,
    Input,
    TextArea,
    Fancy,
    LangButton { selected: bool },
}

#[derive(Clone, Debug)]
struct Bx {
    disp: Disp,
    float: Fl,
    clear: bool,
    abs: Option<[Option<f64>; 4]>,
    m: [f64; 4],
    m_auto: bool,
    p: [f64; 4],
    b: [f64; 4],
    w: Option<Len>,
    min_w: Option<f64>,
    h: Option<f64>,
    min_h: Option<f64>,
    bg: u32,
    radius: f64,
    bg_img: Option<(String, f64, f64)>,
    deco: Deco,
    scroll: bool,
    scale: f64,
    middle: bool,
    price: Option<&'static str>,
}

impl Default for Bx {
    fn default() -> Self {
        Bx {
            disp: Disp::Inline,
            float: Fl::None,
            clear: false,
            abs: None,
            m: [0.0; 4],
            m_auto: false,
            p: [0.0; 4],
            b: [0.0; 4],
            w: None,
            min_w: None,
            h: None,
            min_h: None,
            bg: 0,
            radius: 0.0,
            bg_img: None,
            deco: Deco::None,
            scroll: false,
            scale: 1.0,
            middle: false,
            price: None,
        }
    }
}

impl Bx {
    fn hor(&self) -> f64 {
        self.p[1] + self.p[3] + self.b[1] + self.b[3]
    }
    fn ver(&self) -> f64 {
        self.p[0] + self.p[2] + self.b[0] + self.b[2]
    }
    fn bfc(&self) -> bool {
        self.disp == Disp::InlineBlock || self.float != Fl::None || self.scroll || self.abs.is_some()
    }
}

fn px(v: &str, base: f64) -> Option<f64> {
    let v = v.trim();
    if let Some(n) = v.strip_suffix("px") {
        n.trim().parse().ok()
    } else if let Some(n) = v.strip_suffix('%') {
        n.trim().parse::<f64>().ok().map(|p| base * p / 100.0)
    } else if let Some(n) = v.strip_suffix("em") {
        n.trim().parse::<f64>().ok().map(|e| base * e)
    } else {
        v.parse().ok()
    }
}

fn len(v: &str) -> Option<Len> {
    let v = v.trim();
    if let Some(n) = v.strip_suffix('%') {
        n.trim().parse().ok().map(Len::Pct)
    } else if v == "auto" {
        None
    } else {
        px(v, 0.0).map(Len::Px)
    }
}

fn sides(v: &str) -> ([f64; 4], bool) {
    let parts: Vec<&str> = v.split_whitespace().collect();
    let n: Vec<f64> = parts.iter().map(|p| px(p, 0.0).unwrap_or(0.0)).collect();
    let s = match n.len() {
        1 => [n[0]; 4],
        2 => [n[0], n[1], n[0], n[1]],
        3 => [n[0], n[1], n[2], n[1]],
        4 => [n[0], n[1], n[2], n[3]],
        _ => [0.0; 4],
    };
    let auto = matches!(parts.len(), 2 | 3) && parts[1] == "auto";
    (s, auto)
}

/// `#rgb`, `#rrggbb`, `rgb()`, `rgba()` and a few names → `0xAARRGGBB`.
pub fn color(v: &str) -> Option<u32> {
    let v = v.trim();
    if let Some(h) = v.strip_prefix('#') {
        let h: String = h.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
        return match h.len() {
            3 => {
                let n = u32::from_str_radix(&h, 16).ok()?;
                let (r, g, b) = ((n >> 8) & 15, (n >> 4) & 15, n & 15);
                Some(0xff000000 | (r * 17) << 16 | (g * 17) << 8 | b * 17)
            }
            6 => u32::from_str_radix(&h, 16).ok().map(|n| 0xff000000 | n),
            _ => None,
        };
    }
    if let Some(args) = v.strip_prefix("rgba(").or_else(|| v.strip_prefix("rgb(")) {
        let args = args.trim_end_matches(')');
        let n: Vec<f64> = args.split(',').filter_map(|s| s.trim().parse().ok()).collect();
        if n.len() >= 3 {
            let a = n.get(3).copied().unwrap_or(1.0).clamp(0.0, 1.0);
            let c = |x: f64| x.clamp(0.0, 255.0) as u32;
            return Some(((a * 255.0).round() as u32) << 24 | c(n[0]) << 16 | c(n[1]) << 8 | c(n[2]));
        }
    }
    match v {
        "white" => Some(0xffffffff),
        "black" => Some(0xff000000),
        "red" => Some(0xffff0000),
        "transparent" => Some(0),
        _ => None,
    }
}

fn family(v: &str) -> Family {
    let l = v.to_ascii_lowercase();
    if l.contains("merriweather") {
        Family::Merriweather
    } else if l.contains("comic") {
        Family::ComicSans
    } else if l.contains("courier") || l.contains("monospace") {
        Family::Courier
    } else if l.contains("georgia") || (l.contains("serif") && !l.contains("sans")) {
        Family::Georgia
    } else if l.contains("arial") {
        Family::Arial
    } else {
        Family::Tahoma
    }
}

fn compute(el: &El, parent: &Inh, ctx: Ctx) -> (Inh, Bx) {
    let mut s = *parent;
    let mut x = Bx::default();
    let framed = ctx.framed();
    match el.tag.as_str() {
        "div" | "p" | "center" | "h1" | "h2" | "h6" | "ul" | "ol" | "li" | "table" | "tr" | "form" | "section" => {
            x.disp = Disp::Block;
        }
        "b" | "strong" => {
            if framed {
                s.font.bold = true;
                if !parent.colored {
                    s.color = 0xffffffff;
                }
            }
        }
        // `a.option.framed.large small, .particle small { font-size: 65% }`
        "small" => s.set_size(parent.font.size * if ctx == Ctx::Particle { 0.65 } else { 0.8 }),
        "u" => s.underline = true,
        "a" => {
            s.underline = true;
            s.color = 0xffcccccc;
        }
        "h3" => {
            x.disp = Disp::Block;
            match ctx {
                Ctx::Prompt => {
                    x.disp = Disp::InlineBlock;
                    s.align = Align::Center;
                    s.font = Font::new(Family::Georgia, 15.0).bold().small_caps();
                    s.color = 0xffece2b6;
                    s.shadows = SH_FANCY;
                    x.deco = Deco::Fancy;
                    x.m[2] = 6.0;
                }
                Ctx::Note => {
                    s.font.bold = true;
                    s.set_size(14.0);
                }
                _ => {}
            }
        }
        "h4" => {
            x.disp = Disp::InlineBlock;
            s.align = Align::Center;
            s.font.bold = true;
            s.font.small_caps = true;
            s.set_size(14.0);
        }
        "h5" => {
            x.disp = Disp::Block;
            if ctx == Ctx::Note {
                s.alpha *= 0.6;
                s.set_size(11.0);
            }
        }
        "q" => {
            if framed {
                x.disp = Disp::Block;
                s.align = Align::Right;
                x.m[0] = 8.0;
                s.font = Font::new(Family::Georgia, 12.0).italic();
                s.color = 0x80ffffff;
                s.lh = 12.0 * 1.35;
                s.lh_factor = None;
            }
        }
        "input" => {
            x.disp = Disp::InlineBlock;
            x.deco = Deco::Input;
            x.b = [1.0; 4];
            x.p = [1.0, 2.0, 1.0, 2.0];
            s.font = Font::new(Family::Arial, 13.333);
            s.color = 0xff000000;
            s.shadows = &[];
            s.lh = 16.0;
            s.lh_factor = None;
            x.h = Some(16.0);
            x.w = Some(Len::Px(150.0));
        }
        "textarea" => {
            x.disp = Disp::InlineBlock;
            x.deco = Deco::TextArea;
            x.b = [1.0; 4];
            x.p = [2.0; 4];
            s.font = Font::new(Family::Courier, 13.333);
            s.lh = 15.0;
            s.lh_factor = None;
            x.w = Some(Len::Px(180.0));
            x.h = Some(32.0);
        }
        _ => {}
    }
    for c in &el.class {
        match c.as_str() {
            "name" if framed => {
                x.disp = Disp::Block;
                s.font.bold = true;
                s.set_size(parent.font.size * 1.1);
                s.color = 0xffffffff;
                x.m[0] = 2.0;
                x.m[2] = 2.0;
                s.shadows = SH_NAME;
            }
            "line" => {
                x.disp = Disp::Block;
                x.w = Some(Len::Pct(90.0));
                x.h = Some(1.0);
                x.m = [6.0, 0.0, 6.0, 0.0];
                x.m_auto = true;
                x.deco = Deco::Line;
            }
            "description" => {
                x.disp = Disp::Block;
                x.m[0] = 4.0;
                x.m[2] = 4.0;
            }
            "descriptionBlock" => {
                x.disp = Disp::Block;
                x.radius = 6.0;
                x.bg = 0x1affffff;
                x.p = [2.0, 6.0, 2.0, 6.0];
                x.m[0] = 3.0;
                x.m[2] = 3.0;
                s.set_size(parent.font.size * 0.85);
                s.shadows = SH_BLOCK;
                x.deco = Deco::DescBlock;
            }
            "tag" => {
                x.disp = Disp::InlineBlock;
                x.bg = 0xffcccccc;
                s.font = Font::new(Family::Arial, 10.0).bold();
                s.color = 0xff000000;
                s.shadows = SH_TAG;
                x.radius = 3.0;
                s.alpha *= 0.85;
                x.p = [0.0, 3.0, 0.0, 3.0];
                x.m = [1.0, 2.0, 0.0, 0.0];
                x.deco = Deco::Tag;
            }
            "price" => {
                s.font.bold = true;
                s.color = 0xff66ff66;
                x.p[3] = 18.0;
                x.price = Some("money.png");
            }
            "lump" if el.has("price") => x.price = Some("sugarLump.png"),
            "heavenly" if el.has("price") => x.price = Some("heavenlyMoney.png"),
            "priceMult" => {
                s.font.bold = true;
                s.color = 0xffffffcc;
            }
            "green" => {
                s.color = 0xff33ff00;
                s.colored = true;
            }
            "red" => {
                s.color = 0xffff3300;
                s.colored = true;
            }
            "gray" => {
                s.color = 0xff999999;
                s.colored = true;
            }
            "warning" => s.color = 0xffcc0000,
            "neato" => s.color = 0xff009966,
            "icon" => {
                x.disp = Disp::InlineBlock;
                x.w = Some(Len::Px(48.0));
                x.h = Some(48.0);
                x.m = [0.0, 4.0, 0.0, 4.0];
                x.bg_img = Some(("icons.png".into(), 0.0, 0.0));
                x.deco = Deco::Icon;
            }
            "crate" => {
                x.disp = Disp::InlineBlock;
                x.float = Fl::Left;
                x.w = Some(Len::Px(48.0));
                x.h = Some(48.0);
                let noframe = el.has("noFrame");
                x.m = [if noframe { 2.0 } else { 6.0 }; 4];
                if !noframe {
                    x.bg = 0x40000000;
                }
                x.bg_img = Some(("icons.png".into(), 0.0, 0.0));
                x.deco = Deco::Crate { enabled: el.has("enabled"), highlighted: el.has("highlighted"), noframe };
            }
            "block" => {
                x.disp = Disp::Block;
                x.p = [8.0; 4];
                x.m = [2.0; 4];
                x.radius = 4.0;
                x.b = [1.0; 4];
                x.deco = Deco::Block;
            }
            "optionBox" => {
                x.disp = Disp::Block;
                s.align = Align::Center;
                x.clear = true;
                x.m[2] = -12.0;
            }
            "option" => {
                x.disp = Disp::InlineBlock;
                x.b = [1.0; 4];
                x.m = [2.0, 4.0, 2.0, 0.0];
                s.set_size(12.0);
                s.lh = 12.0;
                s.lh_factor = None;
                x.p = [4.0, 8.0, 4.0, 8.0];
                s.color = 0xffcccccc;
                s.underline = el.has("focused");
                x.deco = Deco::Option;
                if el.has("disabled") || el.has("off") {
                    s.alpha *= 0.5;
                }
                if el.has("warning") {
                    s.color = 0xffcc0000;
                }
                if el.has("neato") {
                    s.color = 0xff009966;
                }
            }
            "smallFancyButton" => {
                s.font = Font::new(Family::Merriweather, 13.0).bold().small_caps();
                s.lh = 13.0;
                s.lh_factor = None;
            }
            "title" => {
                s.font = Font::new(Family::Merriweather, 28.0);
                s.color = 0xffffffff;
                s.shadows = SH_TITLE;
            }
            "titleFont" => s.font.family = Family::Merriweather,
            "fancyText" => {
                s.font = Font::new(Family::Georgia, 15.0).bold().small_caps();
                s.color = 0xffece2b6;
                s.shadows = SH_FANCY;
            }
            "remaining" => {
                x.disp = Disp::Block;
                x.p = [3.0; 4];
                s.alpha *= 0.75;
                s.shadows = SH_REMAINING;
            }
            "langSelectButton" => {
                x.disp = Disp::Block;
                x.bg = 0x40323232;
                s.shadows = SH_LANG;
                x.p = [1.0, 6.0, 1.0, 6.0];
                x.m = [2.0, 0.0, 2.0, 0.0];
                x.m_auto = true;
                x.w = Some(Len::Px(200.0));
                s.color = 0xccffffff;
                s.underline = true;
                x.deco = Deco::LangButton { selected: el.has("selected") };
            }
            "listing" => {
                x.disp = Disp::Block;
                x.p = [3.0, 16.0, 3.0, 16.0];
                s.set_size(13.0);
            }
            // A closed `<select>`: `select, option { font-weight: bold;
            // font-size: 11px; margin: 2px 4px 2px 0 }`, `select { padding: 2px }`.
            "select" => {
                s.font = Font::new(Family::Arial, 11.0).bold();
                s.align = Align::Left;
                s.lh = 13.0;
                s.lh_factor = None;
                x.p = [2.0; 4];
                x.m = [2.0, 4.0, 2.0, 0.0];
                x.h = Some(13.0);
            }
            _ => {}
        }
    }
    if el.has("langSelectButton") {
        s.set_size(14.0);
    }
    for (k, v) in &el.style {
        let v = v.trim_end_matches("!important").trim();
        match k.as_str() {
            "display" => {
                x.disp = match v {
                    "block" | "table" | "table-cell" => Disp::Block,
                    "inline-block" => Disp::InlineBlock,
                    "none" => Disp::None,
                    "inline" => Disp::Inline,
                    _ => x.disp,
                }
            }
            "float" => {
                x.float = match v {
                    "left" => Fl::Left,
                    "right" => Fl::Right,
                    _ => Fl::None,
                }
            }
            "clear" => x.clear = v != "none",
            "position" if v == "absolute" => x.abs = Some([None; 4]),
            "top" | "right" | "bottom" | "left" => {
                if let Some(a) = x.abs.as_mut() {
                    let i = ["top", "right", "bottom", "left"].iter().position(|s| s == k).unwrap();
                    a[i] = px(v, 0.0);
                }
            }
            "font-size" => {
                if let Some(sz) = px(v, parent.font.size) {
                    s.set_size(sz);
                }
            }
            "font-weight" => s.font.bold = v == "bold" || v.parse::<u32>().map(|n| n >= 600).unwrap_or(false),
            "font-style" => s.font.italic = v == "italic",
            "font-variant" => s.font.small_caps = v == "small-caps",
            "font-family" => s.font.family = family(v),
            "color" => {
                if let Some(c) = color(v) {
                    s.color = c;
                }
            }
            "text-align" => {
                s.align = match v {
                    "center" => Align::Center,
                    "right" => Align::Right,
                    _ => Align::Left,
                }
            }
            "line-height" => {
                if let Ok(n) = v.parse::<f64>() {
                    s.lh_factor = Some(n);
                    s.lh = s.font.size * n;
                } else if let Some(l) = px(v, s.font.size) {
                    s.lh_factor = None;
                    s.lh = l;
                }
            }
            "opacity" => s.alpha *= v.parse::<f64>().unwrap_or(1.0),
            "width" => x.w = len(v),
            "min-width" => x.min_w = px(v, 0.0),
            "height" => x.h = px(v, 0.0),
            "min-height" => x.min_h = px(v, 0.0),
            "padding" => x.p = sides(v).0,
            "padding-top" => x.p[0] = px(v, 0.0).unwrap_or(0.0),
            "padding-right" => x.p[1] = px(v, 0.0).unwrap_or(0.0),
            "padding-bottom" => x.p[2] = px(v, 0.0).unwrap_or(0.0),
            "padding-left" => x.p[3] = px(v, 0.0).unwrap_or(0.0),
            "margin" => {
                let (m, auto) = sides(v);
                x.m = m;
                x.m_auto = auto;
            }
            "margin-top" => x.m[0] = px(v, 0.0).unwrap_or(0.0),
            "margin-right" => x.m[1] = px(v, 0.0).unwrap_or(0.0),
            "margin-bottom" => x.m[2] = px(v, 0.0).unwrap_or(0.0),
            "margin-left" => x.m[3] = px(v, 0.0).unwrap_or(0.0),
            "background-color" => x.bg = color(v).unwrap_or(0),
            "background" | "background-image" => {
                for part in v.split_whitespace() {
                    if let Some(c) = color(part) {
                        x.bg = c;
                    }
                }
                if let Some(start) = v.find("url(") {
                    let rest = &v[start + 4..];
                    let end = rest.find(')').unwrap_or(rest.len());
                    let url = rest[..end].trim_matches(|c| c == '\'' || c == '"');
                    let file = url.rsplit('/').next().unwrap_or(url).split('?').next().unwrap_or(url).to_string();
                    let (px0, py0) = x.bg_img.as_ref().map(|b| (b.1, b.2)).unwrap_or((0.0, 0.0));
                    x.bg_img = Some((file, px0, py0));
                }
            }
            "background-position" => {
                let mut it = v.split_whitespace().map(|p| px(p, 0.0).unwrap_or(0.0));
                let (a, b) = (it.next().unwrap_or(0.0), it.next().unwrap_or(0.0));
                let file = x.bg_img.take().map(|b| b.0).unwrap_or_else(|| "icons.png".into());
                x.bg_img = Some((file, a, b));
            }
            "border-radius" => x.radius = px(v, 0.0).unwrap_or(0.0),
            "overflow-y" | "overflow" => x.scroll = v == "scroll" || v == "auto",
            "vertical-align" => x.middle = v == "middle",
            "transform" => {
                if let Some(a) = v.strip_prefix("scale(") {
                    x.scale = a.trim_end_matches(')').parse().unwrap_or(1.0);
                }
            }
            "text-decoration" => s.underline = v.contains("underline"),
            "text-shadow" if v == "none" => s.shadows = &[],
            _ => {}
        }
    }
    if x.price.is_some() && el.has("disabled") {
        s.color = 0xffff6666;
    }
    if x.price.is_some() && el.has("plain") {
        s.color = 0xffffffff;
    }
    if (x.float != Fl::None || x.abs.is_some()) && x.disp == Disp::Inline {
        x.disp = Disp::Block;
    }
    (s, x)
}

/* --------------------------------------------------------------------------
   Layout output
   -------------------------------------------------------------------------- */

#[derive(Clone, Debug)]
pub enum Op {
    Text { x: f64, base: f64, s: String, font: Font, color: u32, shadows: &'static [Shadow], alpha: f64, underline: bool },
    Fill { r: PxRect, color: u32, radius: f64, alpha: f64 },
    Line { r: PxRect, alpha: f64 },
    Img { file: String, src: [f64; 4], r: PxRect, alpha: f64, shadow: bool },
    Tag { r: PxRect, bg: u32, alpha: f64 },
    Block { r: PxRect },
    Option { r: PxRect, alpha: f64 },
    Crate { r: PxRect, file: String, src: [f64; 2], enabled: bool, highlighted: bool, noframe: bool },
    Input { r: PxRect, value: String, placeholder: String, caret: Option<usize>, align: Align, readonly: bool, font: Font },
    TextArea { r: PxRect, value: String, font: Font, color: u32, caret: Option<usize> },
    Fancy { r: PxRect },
    Lang { r: PxRect, selected: bool },
    Scrollbar { track: PxRect, content_h: f64, layer: u16 },
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub id: String,
    pub r: PxRect,
    pub layer: u16,
}

#[derive(Clone, Debug)]
pub struct Scroller {
    pub key: String,
    pub view: PxRect,
    pub content_h: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Doc {
    pub w: f64,
    pub h: f64,
    pub ops: Vec<(u16, Op)>,
    pub hits: Vec<Hit>,
    /// `scrollers[layer - 1]`.
    pub scrollers: Vec<Scroller>,
    baseline: Option<f64>,
}

impl Doc {
    fn translate(&mut self, dx: f64, dy: f64) {
        for (_, op) in &mut self.ops {
            match op {
                Op::Text { x, base, .. } => {
                    *x += dx;
                    *base += dy;
                }
                Op::Fill { r, .. }
                | Op::Line { r, .. }
                | Op::Img { r, .. }
                | Op::Tag { r, .. }
                | Op::Block { r }
                | Op::Option { r, .. }
                | Op::Crate { r, .. }
                | Op::Input { r, .. }
                | Op::TextArea { r, .. }
                | Op::Fancy { r }
                | Op::Lang { r, .. } => *r = r.offset(dx, dy),
                Op::Scrollbar { track, .. } => *track = track.offset(dx, dy),
            }
        }
        for h in &mut self.hits {
            h.r = h.r.offset(dx, dy);
        }
        for s in &mut self.scrollers {
            s.view = s.view.offset(dx, dy);
        }
        if let Some(b) = self.baseline.as_mut() {
            *b += dy;
        }
    }
    /// Append `other` (already translated), renumbering its scroll layers.
    fn absorb(&mut self, mut other: Doc, layer: u16) {
        let base = self.scrollers.len() as u16;
        for (l, op) in other.ops.drain(..) {
            let l = if l == 0 { layer } else { l + base };
            let op = match op {
                Op::Scrollbar { track, content_h, layer: sl } => Op::Scrollbar { track, content_h, layer: sl + base },
                o => o,
            };
            self.ops.push((l, op));
        }
        for mut h in other.hits.drain(..) {
            h.layer = if h.layer == 0 { layer } else { h.layer + base };
            self.hits.push(h);
        }
        self.scrollers.append(&mut other.scrollers);
    }
    pub fn hit(&self, id: &str) -> Option<&Hit> {
        self.hits.iter().find(|h| h.id == id)
    }
}

/// How wide the root content box is.
#[derive(Clone, Copy, Debug)]
pub enum Width {
    Fixed(f64),
    /// Shrink-to-fit with no available width (an absolutely positioned box
    /// inside a zero-width anchor, like `#tooltip`): min-content.
    MinContent,
    /// Shrink-to-fit within `avail`.
    Fit(f64),
}

/* --------------------------------------------------------------------------
   Layout
   -------------------------------------------------------------------------- */

#[derive(Clone, Copy, Debug, Default)]
struct Margin {
    pos: f64,
    neg: f64,
}

impl Margin {
    fn of(v: f64) -> Self {
        Margin { pos: v.max(0.0), neg: v.min(0.0) }
    }
    fn add(&mut self, o: Margin) {
        self.pos = self.pos.max(o.pos);
        self.neg = self.neg.min(o.neg);
    }
    fn get(&self) -> f64 {
        self.pos + self.neg
    }
}

#[derive(Clone, Copy)]
struct FloatBox {
    r: PxRect,
    left: bool,
}

struct L {
    ctx: Ctx,
    doc: Doc,
    floats: Vec<FloatBox>,
    layer: u16,
}

enum Item {
    Text { s: String, st: Inh, w: f64 },
    Space { st: Inh, w: f64 },
    Br,
    Atom { doc: Box<Doc>, w: f64, h: f64, m: [f64; 4], middle: bool, ps: f64 },
    AtomM { min: f64, max: f64 },
    Open { w: f64, price: Option<(&'static str, Inh)>, hit: Option<String> },
    Close { w: f64, hit: bool },
}

impl L {
    fn new(ctx: Ctx) -> Self {
        L { ctx, doc: Doc::default(), floats: Vec::new(), layer: 0 }
    }

    fn op(&mut self, op: Op) {
        self.doc.ops.push((self.layer, op));
    }

    fn space(&self, y: f64, h: f64, x0: f64, x1: f64) -> (f64, f64) {
        let (mut l, mut r) = (x0, x1);
        for f in &self.floats {
            if f.r.y < y + h.max(0.01) && f.r.bottom() > y {
                if f.left {
                    l = l.max(f.r.right());
                } else {
                    r = r.min(f.r.x);
                }
            }
        }
        (l, r.max(l))
    }

    fn floats_bottom(&self) -> f64 {
        self.floats.iter().map(|f| f.r.bottom()).fold(f64::MIN, f64::max)
    }

    /* ----- intrinsic widths ------------------------------------------- */

    /// (min-content, max-content) of an element's margin box.
    fn el_intrinsic(&self, el: &El, inh: &Inh) -> (f64, f64) {
        let (s, b) = compute(el, inh, self.ctx);
        if b.disp == Disp::None {
            return (0.0, 0.0);
        }
        let extra = b.hor() + if b.m_auto { 0.0 } else { b.m[1] + b.m[3] };
        let (mut lo, mut hi) = match b.w {
            Some(Len::Px(w)) => (w, w),
            _ => self.content_intrinsic(&el.children, &s, el),
        };
        if let Some(mw) = b.min_w {
            lo = lo.max(mw);
            hi = hi.max(mw);
        }
        (lo + extra, hi + extra)
    }

    fn content_intrinsic(&self, nodes: &[Node], inh: &Inh, parent: &El) -> (f64, f64) {
        let (mut lo, mut hi, mut floats) = (0.0f64, 0.0f64, 0.0f64);
        let mut inline_hi = 0.0f64;
        let mut run: Vec<&Node> = Vec::new();
        let quote = parent.tag == "q" && self.ctx.framed();
        let flush = |run: &mut Vec<&Node>, lo: &mut f64, inline_hi: &mut f64| {
            if run.is_empty() {
                return;
            }
            let mut items = Vec::new();
            for n in run.iter() {
                self.flatten(n, inh, &mut items, true, 0.0);
            }
            if quote {
                quote_marks(inh, &mut items);
            }
            let (mut word, mut line) = (0.0f64, 0.0f64);
            for it in &items {
                match it {
                    Item::Text { w, .. } | Item::Open { w, .. } | Item::Close { w, .. } => {
                        word += w;
                        line += w;
                    }
                    Item::AtomM { min, max } => {
                        word += min;
                        line += max;
                    }
                    Item::Space { w, .. } => {
                        *lo = lo.max(word);
                        word = 0.0;
                        line += w;
                    }
                    Item::Br => {
                        *lo = lo.max(word);
                        *inline_hi = inline_hi.max(line);
                        word = 0.0;
                        line = 0.0;
                    }
                    Item::Atom { .. } => {}
                }
            }
            *lo = lo.max(word);
            *inline_hi = inline_hi.max(line);
            run.clear();
        };
        for n in nodes {
            match n {
                Node::El(el) if el.tag != "br" => {
                    let (_, b) = compute(el, inh, self.ctx);
                    if b.disp == Disp::None || b.abs.is_some() {
                        continue;
                    }
                    if b.float != Fl::None {
                        let (a, z) = self.el_intrinsic(el, inh);
                        lo = lo.max(a);
                        floats += z;
                    } else if b.disp == Disp::Block {
                        flush(&mut run, &mut lo, &mut inline_hi);
                        let (a, z) = self.el_intrinsic(el, inh);
                        lo = lo.max(a);
                        hi = hi.max(z);
                    } else {
                        run.push(n);
                    }
                }
                _ => run.push(n),
            }
        }
        flush(&mut run, &mut lo, &mut inline_hi);
        (lo, hi.max(inline_hi + floats))
    }

    /* ----- inline items ----------------------------------------------- */

    fn flatten(&self, n: &Node, inh: &Inh, out: &mut Vec<Item>, measure_only: bool, avail: f64) {
        match n {
            Node::Text(t) => {
                let mut word = String::new();
                let mut space = false;
                for c in t.chars() {
                    if c.is_whitespace() && c != '\u{a0}' {
                        space = true;
                        continue;
                    }
                    if space {
                        push_word(out, &mut word, inh);
                        push_space(out, inh);
                        space = false;
                    }
                    word.push(if c == '\u{a0}' { ' ' } else { c });
                }
                push_word(out, &mut word, inh);
                if space {
                    push_space(out, inh);
                }
            }
            Node::El(el) => {
                if el.tag == "br" {
                    out.push(Item::Br);
                    return;
                }
                let (s, b) = compute(el, inh, self.ctx);
                if b.disp == Disp::None {
                    return;
                }
                if b.disp != Disp::Inline {
                    if measure_only {
                        let (min, max) = self.el_intrinsic(el, inh);
                        out.push(Item::AtomM { min, max });
                    } else {
                        let (doc, w, h) = self.atom(el, inh, &s, &b, avail);
                        out.push(Item::Atom { doc: Box::new(doc), w, h, m: b.m, middle: b.middle, ps: inh.font.size });
                    }
                    return;
                }
                let lw = b.p[3] + b.b[3] + b.m[3];
                let rw = b.p[1] + b.b[1] + b.m[1];
                let hit = el.attr("data-hit").map(str::to_string);
                let has_hit = hit.is_some();
                out.push(Item::Open { w: lw, price: b.price.map(|f| (f, s)), hit });
                for c in &el.children {
                    self.flatten(c, &s, out, measure_only, avail);
                }
                out.push(Item::Close { w: rw, hit: has_hit });
            }
        }
    }

    /// Lay out an inline-block at the origin; returns its doc, border-box
    /// width and height.
    fn atom(&self, el: &El, parent: &Inh, s: &Inh, b: &Bx, avail: f64) -> (Doc, f64, f64) {
        let ml = if b.m_auto { 0.0 } else { b.m[3] + b.m[1] };
        let bw = match b.w {
            Some(l) => l.of(avail - ml - b.hor()) + b.hor(),
            None => {
                let (lo, hi) = self.el_intrinsic(el, parent);
                avail.max(lo).min(hi) - ml
            }
        };
        let bw = b.min_w.map_or(bw, |m| bw.max(m + b.hor()));
        let mut sub = L::new(self.ctx);
        let (h, _, bl) = sub.layout_box(el, s, b, 0.0, 0.0, bw, false);
        let mut doc = sub.doc;
        doc.w = bw;
        doc.h = h;
        doc.baseline = bl;
        (doc, bw, h)
    }

    /* ----- block layout ------------------------------------------------ */

    /// Collapsed top margin of `el` including its first in-flow block
    /// descendants' when nothing separates them.
    fn top_chain(&self, el: &El, s: &Inh, b: &Bx) -> Margin {
        let mut m = Margin::of(b.m[0]);
        if b.p[0] == 0.0 && b.b[0] == 0.0 && !b.bfc() {
            for n in &el.children {
                match n {
                    Node::Text(t) if t.trim().is_empty() => continue,
                    Node::El(c) if c.tag != "br" => {
                        let (cs, cb) = compute(c, s, self.ctx);
                        if cb.disp == Disp::None || cb.abs.is_some() {
                            continue;
                        }
                        if cb.disp == Disp::Block && cb.float == Fl::None && !cb.clear {
                            m.add(self.top_chain(c, &cs, &cb));
                        }
                        break;
                    }
                    _ => break,
                }
            }
        }
        m
    }

    /// Lay out `el`'s border box at (`x`, `y`) with border-box width `bw`.
    /// Returns (border-box height, outgoing bottom margin, last baseline).
    #[allow(clippy::too_many_arguments)]
    fn layout_box(&mut self, el: &El, s: &Inh, b: &Bx, x: f64, y: f64, bw: f64, absorbed: bool) -> (f64, Margin, Option<f64>) {
        let op_index = self.doc.ops.len();
        let cx = x + b.b[3] + b.p[3];
        let cy = y + b.b[0] + b.p[0];
        let mut cw = (bw - b.hor()).max(0.0);
        let saved_floats = if b.bfc() { Some(std::mem::take(&mut self.floats)) } else { None };
        let saved_layer = self.layer;
        let mut scroll_layer = 0;
        if b.scroll {
            cw = (cw - css::SCROLLBAR_W).max(0.0);
            self.doc.scrollers.push(Scroller { key: el.attr("data-scroll").unwrap_or("").to_string(), view: PxRect::default(), content_h: 0.0 });
            scroll_layer = self.doc.scrollers.len() as u16;
            self.layer = scroll_layer;
        }
        let (end, trailing, baseline) = match el.tag.as_str() {
            "input" | "textarea" => (cy + b.h.unwrap_or(s.lh), Margin::default(), Some(cy + line_metrics(&s.font).baseline_in(s.lh))),
            _ => self.block_children(&el.children, s, el, cx, cw, cy, absorbed && b.p[0] == 0.0 && b.b[0] == 0.0),
        };
        let mut content_h = end - cy;
        let collapse_bottom = b.p[2] == 0.0 && b.b[2] == 0.0 && b.h.is_none() && b.min_h.is_none() && !b.bfc();
        let mut out = Margin::of(b.m[2]);
        if collapse_bottom {
            out.add(trailing);
        } else {
            content_h += trailing.get();
        }
        if let Some(saved) = saved_floats {
            let fb = self.floats_bottom();
            if fb > f64::MIN {
                content_h = content_h.max(fb - cy);
            }
            self.floats = saved;
        }
        let natural = content_h;
        if let Some(h) = b.h {
            content_h = h;
        }
        if let Some(mh) = b.min_h {
            content_h = content_h.max(mh);
        }
        let h = content_h + b.ver();
        let r = PxRect::new(x, y, bw, h);
        self.layer = saved_layer;
        if b.scroll {
            let view = PxRect::new(x + b.b[3], y + b.b[0], bw - b.b[1] - b.b[3], h - b.b[0] - b.b[2]);
            let total = natural + b.p[0] + b.p[2];
            let sc = &mut self.doc.scrollers[scroll_layer as usize - 1];
            sc.view = view;
            sc.content_h = total;
            let track = PxRect::new(view.right() - css::SCROLLBAR_W, view.y, css::SCROLLBAR_W, view.h);
            self.op(Op::Scrollbar { track, content_h: total, layer: scroll_layer });
        }
        // Decorations go below the children.
        let mut deco: Vec<Op> = Vec::new();
        let alpha = s.alpha;
        if b.bg & 0xff000000 != 0 && !matches!(b.deco, Deco::Tag | Deco::Crate { .. }) {
            deco.push(Op::Fill { r, color: b.bg, radius: b.radius, alpha });
        }
        match &b.deco {
            Deco::Line => deco.push(Op::Line { r, alpha }),
            Deco::Tag => deco.push(Op::Tag { r, bg: if b.bg == 0 { 0xffcccccc } else { b.bg }, alpha }),
            Deco::Block => deco.push(Op::Block { r }),
            Deco::Option => deco.push(Op::Option { r, alpha }),
            Deco::Fancy => deco.push(Op::Fancy { r }),
            Deco::LangButton { selected } => deco.push(Op::Lang { r, selected: *selected }),
            Deco::DescBlock => {
                let f = Font { size: 16.0, ..s.font };
                let base = y + 2.0 + line_metrics(&f).baseline_in(s.lh);
                deco.push(Op::Text { x: x - 4.0, base, s: "•".into(), font: f, color: s.color, shadows: s.shadows, alpha, underline: false });
            }
            Deco::Icon => {
                if let Some((file, px0, py0)) = &b.bg_img {
                    let sc = b.scale;
                    let ir = PxRect::new(x + bw / 2.0 - bw * sc / 2.0, y + h / 2.0 - h * sc / 2.0, bw * sc, h * sc);
                    deco.push(Op::Img { file: file.clone(), src: [-px0, -py0, bw, h], r: ir, alpha, shadow: true });
                }
            }
            Deco::Crate { enabled, highlighted, noframe } => {
                let (file, px0, py0) = b.bg_img.clone().unwrap_or(("icons.png".into(), 0.0, 0.0));
                deco.push(Op::Crate { r, file, src: [-px0, -py0], enabled: *enabled, highlighted: *highlighted, noframe: *noframe });
            }
            Deco::Input => deco.push(Op::Input {
                r,
                value: el.attr("value").unwrap_or("").to_string(),
                placeholder: el.attr("placeholder").unwrap_or("").to_string(),
                caret: el.attr("data-caret").and_then(|c| c.parse().ok()),
                align: s.align,
                readonly: el.attr("readonly").is_some(),
                font: s.font,
            }),
            Deco::TextArea => deco.push(Op::TextArea {
                r,
                value: el.children.iter().map(|n| if let Node::Text(t) = n { t.as_str() } else { "" }).collect(),
                font: s.font,
                color: if el.attr("readonly").is_some() { 0xffcccccc } else { 0xff000000 },
                caret: el.attr("data-caret").and_then(|c| c.parse().ok()),
            }),
            Deco::None => {
                if let Some((file, px0, py0)) = &b.bg_img {
                    deco.push(Op::Img { file: file.clone(), src: [-px0, -py0, bw, h], r, alpha, shadow: false });
                }
            }
        }
        let tail: Vec<(u16, Op)> = self.doc.ops.drain(op_index..).collect();
        for d in deco {
            self.doc.ops.push((saved_layer, d));
        }
        self.doc.ops.extend(tail);
        if let Some(id) = el.attr("data-hit") {
            self.doc.hits.push(Hit { id: id.to_string(), r, layer: saved_layer });
        }
        (h, out, baseline)
    }

    /// Block formatting of `nodes` inside a content box at (`x`, `y0`) of
    /// width `w`. Returns (bottom of the last in-flow box, its trailing
    /// margin, last line baseline).
    #[allow(clippy::too_many_arguments)]
    fn block_children(&mut self, nodes: &[Node], inh: &Inh, parent: &El, x: f64, w: f64, y0: f64, absorb_first: bool) -> (f64, Margin, Option<f64>) {
        let mut y = y0;
        let mut pending = Margin::default();
        let mut first = true;
        let mut baseline = None;
        let mut run: Vec<&Node> = Vec::new();
        let mut abs: Vec<&El> = Vec::new();
        let is_q = parent.tag == "q" && self.ctx.framed();
        for n in nodes {
            let el = match n {
                Node::El(el) if el.tag != "br" => el,
                _ => {
                    run.push(n);
                    continue;
                }
            };
            let (s, b) = compute(el, inh, self.ctx);
            if b.disp == Disp::None {
                continue;
            }
            if b.abs.is_some() {
                abs.push(el);
                continue;
            }
            if b.disp != Disp::Block && b.float == Fl::None {
                run.push(n);
                continue;
            }
            if let Some(bl) = self.flush_run(&mut run, inh, x, w, &mut y, &mut pending, &mut first, is_q) {
                baseline = Some(bl);
            }
            if b.float != Fl::None {
                let fy = y + pending.get();
                let (lo, hi) = self.el_intrinsic(el, inh);
                let mbw = match b.w {
                    Some(l) => l.of(w) + b.hor() + b.m[1] + b.m[3],
                    None => w.max(lo).min(hi),
                };
                let bw = mbw - b.m[1] - b.m[3];
                let (l, r) = self.space(fy, 1.0, x, x + w);
                let bx = if b.float == Fl::Left { l + b.m[3] } else { r - b.m[1] - bw };
                let by = fy + b.m[0];
                let (h, _, _) = self.layout_box(el, &s, &b, bx, by, bw, false);
                let mr = PxRect::new(bx - b.m[3], fy, bw + b.m[1] + b.m[3], h + b.m[0] + b.m[2]);
                self.floats.push(FloatBox { r: mr, left: b.float == Fl::Left });
                continue;
            }
            if b.clear {
                let fb = self.floats_bottom();
                if fb > y + pending.get() {
                    y = fb;
                    pending = Margin::default();
                }
            }
            let chain = self.top_chain(el, &s, &b);
            if !(first && absorb_first) {
                pending.add(chain);
            }
            let top = y + pending.get();
            let bw = match b.w {
                Some(l) => l.of(w) + b.hor(),
                None => w - b.m[1] - b.m[3],
            };
            let bw = b.min_w.map_or(bw, |m| bw.max(m + b.hor()));
            let bx = if b.m_auto { x + (w - bw) / 2.0 } else { x + b.m[3] };
            let absorbed = b.p[0] == 0.0 && b.b[0] == 0.0 && !b.bfc();
            let (h, mb, bl) = self.layout_box(el, &s, &b, bx, top, bw, absorbed);
            if bl.is_some() {
                baseline = bl;
            }
            y = top + h;
            pending = mb;
            first = false;
        }
        if let Some(bl) = self.flush_run(&mut run, inh, x, w, &mut y, &mut pending, &mut first, is_q) {
            baseline = Some(bl);
        }
        for el in abs {
            let (s, b) = compute(el, inh, self.ctx);
            let a = b.abs.unwrap();
            let (lo, hi) = self.el_intrinsic(el, inh);
            let bw = match b.w {
                Some(l) => l.of(w) + b.hor(),
                None => w.max(lo).min(hi) - b.m[1] - b.m[3],
            };
            let bx = match (a[3], a[1]) {
                (Some(l), _) => x + l + b.m[3],
                (None, Some(r)) => x + w - r - bw - b.m[1],
                _ => x,
            };
            let by = y0 + a[0].unwrap_or(0.0) + b.m[0];
            let saved = std::mem::take(&mut self.floats);
            self.layout_box(el, &s, &b, bx, by, bw, false);
            self.floats = saved;
        }
        (y, pending, baseline)
    }

    #[allow(clippy::too_many_arguments)]
    fn flush_run(&mut self, run: &mut Vec<&Node>, inh: &Inh, x: f64, w: f64, y: &mut f64, pending: &mut Margin, first: &mut bool, quote: bool) -> Option<f64> {
        if run.is_empty() {
            return None;
        }
        let mut items = Vec::new();
        for n in run.iter() {
            self.flatten(n, inh, &mut items, false, w);
        }
        run.clear();
        if !items.iter().any(|i| !matches!(i, Item::Space { .. } | Item::Open { .. } | Item::Close { .. })) {
            return None;
        }
        if quote {
            quote_marks(inh, &mut items);
        }
        *y += pending.get();
        *pending = Margin::default();
        *first = false;
        let (end, bl) = self.inline_lines(items, inh, x, w, *y);
        *y = end;
        bl
    }

    /// Line-box layout of inline items. Returns (bottom, last baseline).
    fn inline_lines(&mut self, items: Vec<Item>, inh: &Inh, x: f64, w: f64, y0: f64) -> (f64, Option<f64>) {
        enum Tok {
            Word(Vec<Item>, f64),
            Space(Item, f64),
            Br,
        }
        let item_w = |it: &Item| match it {
            Item::Text { w, .. } | Item::Open { w, .. } | Item::Close { w, .. } => *w,
            Item::Atom { w, m, .. } => w + m[1] + m[3],
            _ => 0.0,
        };
        let mut toks: Vec<Tok> = Vec::new();
        let mut cur: Vec<Item> = Vec::new();
        let mut cur_w = 0.0;
        for it in items {
            match it {
                Item::Space { w, .. } => {
                    if !cur.is_empty() {
                        toks.push(Tok::Word(std::mem::take(&mut cur), cur_w));
                        cur_w = 0.0;
                    }
                    if !matches!(toks.last(), Some(Tok::Space(..))) {
                        toks.push(Tok::Space(it, w));
                    }
                }
                Item::Br => {
                    if !cur.is_empty() {
                        toks.push(Tok::Word(std::mem::take(&mut cur), cur_w));
                        cur_w = 0.0;
                    }
                    toks.push(Tok::Br);
                }
                // Chrome breaks before and after atomic inlines (inline
                // blocks) even without whitespace; opening tags stay with them.
                Item::Atom { .. } => {
                    if cur.iter().any(|c| !matches!(c, Item::Open { .. })) {
                        toks.push(Tok::Word(std::mem::take(&mut cur), cur_w));
                        cur_w = 0.0;
                    }
                    cur_w += item_w(&it);
                    cur.push(it);
                    toks.push(Tok::Word(std::mem::take(&mut cur), cur_w));
                    cur_w = 0.0;
                }
                _ => {
                    cur_w += item_w(&it);
                    cur.push(it);
                }
            }
        }
        if !cur.is_empty() {
            toks.push(Tok::Word(cur, cur_w));
        }
        // Break into lines (floats narrow lines by the strut height).
        let mut lines: Vec<(Vec<Item>, f64)> = Vec::new();
        let mut line: Vec<Item> = Vec::new();
        let mut lw = 0.0;
        let mut pend_space: Option<(Item, f64)> = None;
        let mut ly = y0;
        let (mut l, mut r) = self.space(ly, inh.lh, x, x + w);
        let mut ended_by_br = false;
        for t in toks {
            match t {
                Tok::Space(it, sw) => {
                    if !line.is_empty() {
                        pend_space = Some((it, sw));
                    }
                }
                Tok::Br => {
                    pend_space = None;
                    lines.push((std::mem::take(&mut line), lw));
                    ly += inh.lh;
                    (l, r) = self.space(ly, inh.lh, x, x + w);
                    lw = 0.0;
                    ended_by_br = true;
                }
                Tok::Word(word, ww) => {
                    ended_by_br = false;
                    let sw = pend_space.as_ref().map_or(0.0, |s| s.1);
                    if !line.is_empty() && lw + sw + ww > r - l + 0.01 {
                        lines.push((std::mem::take(&mut line), lw));
                        ly += inh.lh;
                        (l, r) = self.space(ly, inh.lh, x, x + w);
                        lw = 0.0;
                        pend_space = None;
                    }
                    if let Some((s, sw)) = pend_space.take() {
                        line.push(s);
                        lw += sw;
                    }
                    line.extend(word);
                    lw += ww;
                }
            }
        }
        if !line.is_empty() && !ended_by_br {
            lines.push((line, lw));
        }
        // Place lines.
        let strut = line_metrics(&inh.font);
        let strut_above = strut.baseline_in(inh.lh);
        let mut y = y0;
        let mut last_base = None;
        for (items, lw) in lines {
            let (l, r) = self.space(y, inh.lh, x, x + w);
            let mut above = strut_above;
            let mut below = inh.lh - strut_above;
            for it in &items {
                match it {
                    Item::Text { st, .. } => {
                        let a = line_metrics(&st.font).baseline_in(st.lh);
                        above = above.max(a);
                        below = below.max(st.lh - a);
                    }
                    Item::Atom { doc, h, m, middle, ps, .. } => {
                        let mh = h + m[0] + m[2];
                        let a = if *middle {
                            mh / 2.0 + ps * 0.25
                        } else {
                            doc.baseline.map_or(mh, |bl| bl + m[0])
                        };
                        above = above.max(a);
                        below = below.max(mh - a);
                    }
                    _ => {}
                }
            }
            let base = y + above;
            let mut px0 = match inh.align {
                Align::Left => l,
                Align::Center => l + ((r - l) - lw) / 2.0,
                Align::Right => r - lw,
            };
            let mut hit_stack: Vec<(String, f64)> = Vec::new();
            for it in items {
                match it {
                    Item::Text { s, st, w } => {
                        self.op(Op::Text { x: px0, base, s, font: st.font, color: st.color, shadows: st.shadows, alpha: st.alpha, underline: st.underline });
                        px0 += w;
                    }
                    Item::Space { st, w } => {
                        if st.underline {
                            self.op(Op::Text { x: px0, base, s: " ".into(), font: st.font, color: st.color, shadows: &[], alpha: st.alpha, underline: true });
                        }
                        px0 += w;
                    }
                    Item::Atom { mut doc, w, h, m, middle, ps } => {
                        let mh = h + m[0] + m[2];
                        let top = if middle {
                            base - (mh / 2.0 + ps * 0.25) + m[0]
                        } else {
                            match doc.baseline {
                                Some(bl) => base - bl,
                                None => base - mh + m[0],
                            }
                        };
                        doc.baseline = None;
                        doc.translate(px0 + m[3], top);
                        let layer = self.layer;
                        self.doc.absorb(*doc, layer);
                        px0 += w + m[1] + m[3];
                    }
                    Item::Open { w, price, hit } => {
                        if let Some((file, st)) = price {
                            let top = base - line_metrics(&st.font).ascent + 2.0;
                            self.op(Op::Img { file: file.into(), src: [0.0, 0.0, 16.0, 16.0], r: PxRect::new(px0, top, 16.0, 16.0), alpha: st.alpha, shadow: false });
                        }
                        if let Some(id) = hit {
                            hit_stack.push((id, px0));
                        }
                        px0 += w;
                    }
                    Item::Close { w, hit } => {
                        px0 += w;
                        if hit {
                            if let Some((id, x0)) = hit_stack.pop() {
                                self.doc.hits.push(Hit { id, r: PxRect::new(x0, y, px0 - x0, above + below), layer: self.layer });
                            }
                        }
                    }
                    Item::Br | Item::AtomM { .. } => {}
                }
            }
            for (id, x0) in hit_stack {
                self.doc.hits.push(Hit { id, r: PxRect::new(x0, y, px0 - x0, above + below), layer: self.layer });
            }
            last_base = Some(base);
            y += above + below;
        }
        (y, last_base)
    }
}

fn push_word(out: &mut Vec<Item>, word: &mut String, st: &Inh) {
    if word.is_empty() {
        return;
    }
    let w = measure(&st.font, word, 0.0);
    out.push(Item::Text { s: std::mem::take(word), st: *st, w });
}

fn push_space(out: &mut Vec<Item>, st: &Inh) {
    if matches!(out.last(), Some(Item::Space { .. })) {
        return;
    }
    let w = measure(&st.font, " ", 0.0);
    out.push(Item::Space { st: *st, w });
}

/// `.framed q:before` / `q:after`: bold 14px Georgia curly quotes.
fn quote_marks(inh: &Inh, items: &mut Vec<Item>) {
    let st = Inh { font: Font::new(Family::Georgia, 14.0).bold(), ..*inh };
    while matches!(items.first(), Some(Item::Space { .. })) {
        items.remove(0);
    }
    while matches!(items.last(), Some(Item::Space { .. })) {
        items.pop();
    }
    let (o, c) = ("“".to_string(), "”".to_string());
    let (wo, wc) = (measure(&st.font, &o, 0.0), measure(&st.font, &c, 0.0));
    items.insert(0, Item::Text { s: o, st, w: wo });
    items.push(Item::Text { s: c, st, w: wc });
}

/// Lay out an HTML fragment as the content of a box. `root` is the inherited
/// style of the containing element.
pub fn layout(html: &str, ctx: Ctx, root: Inh, width: Width) -> Doc {
    let nodes = parse(html);
    let mut l = L::new(ctx);
    let host = El { tag: "div".into(), ..Default::default() };
    let w = match width {
        Width::Fixed(w) => w,
        Width::MinContent => l.content_intrinsic(&nodes, &root, &host).0,
        Width::Fit(avail) => {
            let (lo, hi) = l.content_intrinsic(&nodes, &root, &host);
            avail.max(lo).min(hi)
        }
    };
    let (end, trailing, bl) = l.block_children(&nodes, &root, &host, 0.0, w, 0.0, false);
    let mut h = end + trailing.get().max(0.0);
    let fb = l.floats_bottom();
    if fb > f64::MIN {
        h = h.max(fb);
    }
    let mut doc = l.doc;
    doc.w = w;
    doc.h = h;
    doc.baseline = bl;
    doc
}

thread_local! {
    static CACHE: RefCell<Vec<(String, Ctx, u64, Doc)>> = const { RefCell::new(Vec::new()) };
}

/// [`layout`] with a small per-thread cache keyed by the HTML, context, root
/// style and width, so unchanged tooltips and prompts are laid out once.
pub fn layout_cached(html: &str, ctx: Ctx, root: Inh, width: Width) -> Doc {
    let wkey = match width {
        Width::Fixed(w) => w.to_bits(),
        Width::MinContent => 1,
        Width::Fit(w) => w.to_bits() ^ 2,
    } ^ root.font.size.to_bits().rotate_left(7)
        ^ (root.align as u64).rotate_left(3)
        ^ (root.font.family as u64).rotate_left(11)
        ^ root.lh.to_bits().rotate_left(17)
        ^ root.color as u64;
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if let Some(i) = c.iter().position(|(h, cx, w, _)| *cx == ctx && *w == wkey && h == html) {
            let e = c.remove(i);
            let doc = e.3.clone();
            c.push(e);
            return doc;
        }
        let doc = layout(html, ctx, root, width);
        if c.len() >= 24 {
            c.remove(0);
        }
        c.push((html.to_string(), ctx, wkey, doc.clone()));
        doc
    })
}

/* --------------------------------------------------------------------------
   Painting
   -------------------------------------------------------------------------- */

/// Scroll offsets of a doc's scrollers in CSS px, by layer.
pub fn scroll_offsets(doc: &Doc, get: impl Fn(&str) -> f64) -> Vec<f64> {
    doc.scrollers.iter().map(|s| get(&s.key).clamp(0.0, (s.content_h - s.view.h).max(0.0))).collect()
}

/// Paint `doc` with its content origin at (`ox`, `oy`).
#[allow(clippy::too_many_arguments)]
pub fn paint(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, state: &UiState, doc: &Doc, ox: f64, oy: f64, scroll: &[f64], opacity: f64) {
    let mut cur = 0u16;
    for (layer, op) in &doc.ops {
        if *layer != cur {
            if cur != 0 {
                css::unclip(screen);
            }
            if *layer != 0 {
                let v = doc.scrollers[*layer as usize - 1].view.offset(ox, oy);
                css::clip(screen, css, &v);
            }
            cur = *layer;
        }
        let dy = if *layer == 0 { 0.0 } else { -scroll.get(*layer as usize - 1).copied().unwrap_or(0.0) };
        paint_op(screen, sprites, css, state, op, ox, oy + dy, scroll, opacity);
    }
    if cur != 0 {
        css::unclip(screen);
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_op(screen: &mut ScreenBuffer, sprites: &mut SpriteAtlas, css: &Css, state: &UiState, op: &Op, ox: f64, oy: f64, scroll: &[f64], opacity: f64) {
    match op {
        Op::Text { x, base, s, font, color, shadows, alpha, underline } => {
            let st = TextStyle::new(*font, *color).shadows(shadows).opacity(alpha * opacity);
            let w = css::text(screen, css, x + ox, base + oy, s, &st);
            if *underline {
                let t = (font.size / 13.0).round().max(1.0);
                let r = PxRect::new(x + ox, (base + oy + t).round(), w, t);
                gfx::rrect(screen, css, &r, *color, 0.0, alpha * opacity);
            }
        }
        Op::Fill { r, color, radius, alpha } => gfx::rrect(screen, css, &r.offset(ox, oy), *color, *radius, alpha * opacity),
        Op::Line { r, alpha } => gfx::line(screen, css, &r.offset(ox, oy), alpha * opacity),
        Op::Img { file, src, r, alpha, shadow } => {
            let r = r.offset(ox, oy);
            if *shadow {
                gfx::drop_shadow(screen, sprites, css, file, Some(*src), &r, (0.0, 3.0), 2.0, alpha * opacity);
            }
            css::image(screen, sprites, css, file, Some(*src), &r, &BlitOpts { alpha_scale: alpha * opacity, ..Default::default() });
        }
        Op::Tag { r, bg, alpha } => gfx::tag(screen, css, &r.offset(ox, oy), *bg, alpha * opacity),
        Op::Block { r } => gfx::block(screen, css, &r.offset(ox, oy), opacity),
        Op::Option { r, alpha } => {
            let r = r.offset(ox, oy);
            gfx::option(screen, sprites, css, &r, css.hover(state, &r), alpha * opacity);
        }
        Op::Crate { r, file, src, enabled, highlighted, noframe } => {
            let r = r.offset(ox, oy);
            let hover = css.hover(state, &r);
            gfx::crate_box(screen, sprites, css, &r, file, *src, *enabled, *highlighted, hover, *noframe, opacity);
        }
        Op::Input { r, value, placeholder, caret, align, readonly, font } => {
            gfx::input(screen, css, &r.offset(ox, oy), value, placeholder, *caret, *align, *readonly, *font, opacity);
        }
        Op::TextArea { r, value, font, color, caret } => {
            gfx::textarea(screen, css, &r.offset(ox, oy), value, *font, *color, *caret, opacity);
        }
        Op::Fancy { r } => gfx::feathers(screen, sprites, css, &r.offset(ox, oy), opacity),
        Op::Lang { r, selected } => {
            let r = r.offset(ox, oy);
            gfx::lang_button(screen, css, &r, *selected || css.hover(state, &r), opacity);
        }
        Op::Scrollbar { track, content_h, layer } => {
            let s = scroll.get(*layer as usize - 1).copied().unwrap_or(0.0);
            css::scrollbar(screen, css, &track.offset(ox, oy), *content_h, s);
        }
    }
}

/// Visible boxes of the doc's `data-hit` elements at the given origin,
/// clipped to their scrollers.
pub fn hit_boxes<'a>(doc: &'a Doc, ox: f64, oy: f64, scroll: &'a [f64]) -> impl Iterator<Item = (&'a str, PxRect)> + 'a {
    doc.hits.iter().filter_map(move |h| {
        let mut r = h.r.offset(ox, oy);
        if h.layer != 0 {
            r = r.offset(0.0, -scroll.get(h.layer as usize - 1).copied().unwrap_or(0.0));
            let v = doc.scrollers[h.layer as usize - 1].view.offset(ox, oy);
            let c = r.intersect(&v);
            if c.is_empty() {
                return None;
            }
            return Some((h.id.as_str(), c));
        }
        Some((h.id.as_str(), r))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn margins_collapse_through_description_into_quote() {
        // `.line` (margin 6) then `.description` (margin 4) whose first child
        // `q` has margin-top 8: the gap is max(6, 4, 8) = 8, as in Chrome.
        let doc = layout(
            "<div class=\"line\"></div><div class=\"description\"><q>Hi</q></div>",
            Ctx::Tooltip,
            Inh::framed(),
            Width::Fixed(350.0),
        );
        let line_y = doc.ops.iter().find_map(|(_, o)| if let Op::Line { r, .. } = o { Some(r.y) } else { None }).unwrap();
        let base = doc.ops.iter().find_map(|(_, o)| if let Op::Text { base, .. } = o { Some(*base) } else { None }).unwrap();
        assert_eq!(line_y, 6.0);
        assert!(base > 15.0 && base < 15.0 + 16.2, "{base}");
        // The padded tooltip box contains the description's bottom margin.
        assert!(doc.h >= 15.0 + 16.2 + 4.0, "{}", doc.h);
    }

    #[test]
    fn floats_shorten_lines_and_min_content_respects_min_width() {
        let html = "<div style=\"padding:8px 4px;min-width:350px;\"><div class=\"icon\" style=\"float:left;margin-left:-8px;margin-top:-8px;\"></div><div class=\"name\">Grandma</div></div>";
        let doc = layout(html, Ctx::Tooltip, Inh::framed(), Width::MinContent);
        assert_eq!(doc.w, 358.0);
        let x = doc.ops.iter().find_map(|(_, o)| if let Op::Text { x, .. } = o { Some(*x) } else { None }).unwrap();
        assert_eq!(x, 4.0 + 44.0);
    }
}
