//! Cookie Clicker HTML rich-text parser & word wrapper for tooltips, modals, and Info release notes.

use crate::tui::screen::{display_width, ScreenBuffer, ATTR_BOLD, ATTR_ITALIC, THEME};

#[derive(Clone, Debug)]
pub struct RichSpan {
    pub text: String,
    pub fg: i32,
    pub attr: u8,
}

#[derive(Clone, Debug)]
pub enum RichLine {
    Divider,
    Spans(Vec<RichSpan>),
}

pub fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    s.replace("&bull;", "•")
        .replace("&middot;", "·")
        .replace("&trade;", "™")
        .replace("&copy;", "©")
        .replace("&nbsp;", " ")
        .replace("&mdash;", "—")
        .replace("&ndash;", "–")
        .replace("&hellip;", "…")
        .replace("&lsquo;", "‘")
        .replace("&rsquo;", "’")
        .replace("&ldquo;", "“")
        .replace("&rdquo;", "”")
        .replace("&#39;", "'")
        .replace("&#34;", "\"")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

pub fn strip_html(html: &str) -> String {
    if html.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(html.len());
    let mut i = 0;
    let bytes = html.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let start = i + 1;
            let mut p = start;
            let mut in_q = 0u8;
            while p < bytes.len() {
                let b = bytes[p];
                if in_q != 0 {
                    if b == in_q {
                        in_q = 0;
                    }
                } else if b == b'"' || b == b'\'' {
                    in_q = b;
                } else if b == b'>' {
                    break;
                }
                p += 1;
            }
            let tag_body = html[start..p.min(bytes.len())].trim();
            let low = tag_body.to_ascii_lowercase();
            if low.starts_with("br") {
                out.push('\n');
            } else if low.starts_with("/div")
                || low.starts_with("/p")
                || low.starts_with("/h")
                || low.starts_with("/li")
                || low.starts_with("/tr")
                || low.starts_with("/q")
            {
                out.push('\n');
            } else if low.contains("class=") && low.contains("line") {
                out.push_str("\n───\n");
            }
            i = (p + 1).min(bytes.len());
        } else {
            let ch = html[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    let decoded = decode_entities(&out);
    let mut cleaned = String::with_capacity(decoded.len());
    let mut nl_run = 0u32;
    for line in decoded.split('\n') {
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            nl_run += 1;
            if nl_run <= 2 && !cleaned.is_empty() {
                cleaned.push('\n');
            }
        } else {
            if !cleaned.is_empty() && !cleaned.ends_with('\n') {
                cleaned.push('\n');
            }
            nl_run = 0;
            cleaned.push_str(trimmed);
        }
    }
    cleaned.trim().to_string()
}

#[derive(Clone, Copy)]
struct StyleFrame {
    fg: i32,
    attr: u8,
    is_tag: bool,
}

fn extract_attr<'a>(tag_body: &'a str, name: &str) -> Option<&'a str> {
    let low = tag_body.to_ascii_lowercase();
    let mut search = 0;
    while let Some(pos) = low[search..].find(name) {
        let abs = search + pos;
        let after = abs + name.len();
        let rest = tag_body[after..].trim_start();
        if let Some(rest) = rest.strip_prefix('=') {
            let rest = rest.trim_start();
            let quote = rest.as_bytes().first().copied()?;
            if quote == b'"' || quote == b'\'' {
                let inner = &rest[1..];
                if let Some(end) = inner.find(quote as char) {
                    return Some(&inner[..end]);
                }
            }
        }
        search = after;
    }
    None
}

pub fn parse_rich_html(html: &str, max_width: usize) -> Vec<RichLine> {
    if html.is_empty() || max_width == 0 {
        return Vec::new();
    }
    let mut paragraphs: Vec<RichLine> = vec![RichLine::Spans(Vec::new())];
    let mut style_stack = vec![StyleFrame {
        fg: THEME.text,
        attr: 0,
        is_tag: false,
    }];

    let push_newline = |paragraphs: &mut Vec<RichLine>| {
        if let Some(RichLine::Spans(v)) = paragraphs.last() {
            if v.is_empty() {
                return;
            }
        }
        paragraphs.push(RichLine::Spans(Vec::new()));
    };

    let push_divider = |paragraphs: &mut Vec<RichLine>| {
        if matches!(paragraphs.last(), Some(RichLine::Divider)) {
            return;
        }
        if let Some(RichLine::Spans(v)) = paragraphs.last() {
            if v.is_empty() {
                *paragraphs.last_mut().unwrap() = RichLine::Divider;
                paragraphs.push(RichLine::Spans(Vec::new()));
                return;
            }
        }
        paragraphs.push(RichLine::Divider);
        paragraphs.push(RichLine::Spans(Vec::new()));
    };

    let push_text = |paragraphs: &mut Vec<RichLine>, st: StyleFrame, raw_txt: &str| {
        let dec = decode_entities(raw_txt);
        let mut collapsed = String::with_capacity(dec.len());
        let mut prev_ws = false;
        for ch in dec.chars() {
            if ch.is_whitespace() {
                if !prev_ws {
                    collapsed.push(' ');
                    prev_ws = true;
                }
            } else {
                collapsed.push(ch);
                prev_ws = false;
            }
        }
        if collapsed.is_empty() {
            return;
        }
        if collapsed == " " {
            match paragraphs.last() {
                Some(RichLine::Spans(v)) if v.is_empty() => return,
                Some(RichLine::Divider) | None => return,
                _ => {}
            }
        }
        if !matches!(paragraphs.last(), Some(RichLine::Spans(_))) {
            paragraphs.push(RichLine::Spans(Vec::new()));
        }
        if let Some(RichLine::Spans(line)) = paragraphs.last_mut() {
            if let Some(last) = line.last_mut() {
                if last.fg == st.fg && last.attr == st.attr {
                    last.text.push_str(&collapsed);
                    return;
                }
            }
            line.push(RichSpan {
                text: collapsed,
                fg: st.fg,
                attr: st.attr,
            });
        }
    };

    let bytes = html.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let Some(lt_rel) = html[i..].find('<') else {
            push_text(&mut paragraphs, *style_stack.last().unwrap(), &html[i..]);
            break;
        };
        let lt = i + lt_rel;
        if lt > i {
            push_text(&mut paragraphs, *style_stack.last().unwrap(), &html[i..lt]);
        }
        let mut p = lt + 1;
        let mut in_q = 0u8;
        while p < bytes.len() {
            let b = bytes[p];
            if in_q != 0 {
                if b == in_q {
                    in_q = 0;
                }
            } else if b == b'"' || b == b'\'' {
                in_q = b;
            } else if b == b'>' {
                break;
            }
            p += 1;
        }
        let tag_body = html[lt + 1..p.min(bytes.len())].trim();
        i = (p + 1).min(bytes.len());
        if tag_body.is_empty() || tag_body.starts_with('!') {
            continue;
        }
        let is_close = tag_body.starts_with('/');
        let name_src = if is_close { &tag_body[1..] } else { tag_body };
        let name_end = name_src
            .bytes()
            .position(|b| !b.is_ascii_alphanumeric())
            .unwrap_or(name_src.len());
        if name_end == 0 {
            continue;
        }
        let tag = name_src[..name_end].to_ascii_lowercase();
        let self_closing = tag_body.ends_with('/');

        if tag == "br" {
            push_newline(&mut paragraphs);
            continue;
        }

        if is_close {
            let popped = *style_stack.last().unwrap();
            if popped.is_tag {
                push_text(&mut paragraphs, popped, "] ");
            }
            if tag == "q" {
                push_text(&mut paragraphs, popped, "”");
                push_newline(&mut paragraphs);
            } else if matches!(tag.as_str(), "div" | "p" | "h1" | "h2" | "h3" | "h4" | "li")
                && !popped.is_tag
            {
                push_newline(&mut paragraphs);
            }
            if style_stack.len() > 1 {
                style_stack.pop();
            }
            continue;
        }

        let cls = extract_attr(tag_body, "class")
            .map(|c| format!(" {c} "))
            .unwrap_or_default();
        let inline_style = extract_attr(tag_body, "style").unwrap_or("");
        let cur = *style_stack.last().unwrap();

        if cls.contains(" line ") {
            push_divider(&mut paragraphs);
            if !self_closing {
                style_stack.push(cur);
            }
            continue;
        }
        if cls.contains(" icon ") && !cls.contains(" tinyIcon ") {
            if !self_closing {
                style_stack.push(cur);
            }
            continue;
        }

        let mut next = StyleFrame {
            fg: cur.fg,
            attr: cur.attr,
            is_tag: false,
        };
        if matches!(tag.as_str(), "b" | "strong" | "h1" | "h2" | "h3" | "h4") {
            next.attr |= ATTR_BOLD;
            if tag == "h3" || tag == "h4" {
                next.fg = THEME.gold;
            }
        }
        if matches!(tag.as_str(), "i" | "em" | "q") {
            next.attr |= ATTR_ITALIC;
        }
        if tag == "small" {
            next.fg = THEME.text_muted;
        }
        if cls.contains(" name ") {
            next.fg = THEME.gold;
            next.attr |= ATTR_BOLD;
        }
        if cls.contains(" green ") || cls.contains(" bankSymbolUp ") {
            next.fg = THEME.green;
        }
        if cls.contains(" red ") || cls.contains(" warning ") || cls.contains(" bankSymbolDown ") {
            next.fg = THEME.red;
        }
        if cls.contains(" gray ") || cls.contains(" grey ") {
            next.fg = THEME.text_muted;
        }
        if cls.contains(" price ") {
            next.attr |= ATTR_BOLD;
            if cls.contains(" disabled ") {
                next.fg = THEME.red;
            } else if cls.contains(" heavenly ") {
                next.fg = THEME.heavenly;
            } else if cls.contains(" lump ") {
                next.fg = THEME.lump;
            } else {
                next.fg = THEME.green;
            }
        }
        if cls.contains(" tag ") {
            next.fg = THEME.cyan;
            next.attr |= ATTR_BOLD;
            next.is_tag = true;
        }
        if tag == "q" {
            push_newline(&mut paragraphs);
            next.fg = THEME.text_muted;
        }
        if !inline_style.is_empty() {
            let st_low = inline_style.to_ascii_lowercase();
            if st_low.contains("#0f0")
                || st_low.contains("#6f6")
                || st_low.contains("#0c0")
                || st_low.contains("#5f5")
            {
                next.fg = THEME.green;
            } else if st_low.contains("#f00")
                || st_low.contains("#f66")
                || st_low.contains("#c00")
                || st_low.contains("#f55")
            {
                next.fg = THEME.red;
            } else if st_low.contains("#ff0")
                || st_low.contains("#fc0")
                || st_low.contains("#fd0")
                || st_low.contains("#fa0")
            {
                next.fg = THEME.gold;
            } else if st_low.contains("#777")
                || st_low.contains("#888")
                || st_low.contains("#999")
                || st_low.contains("#aaa")
                || st_low.contains("opacity:0.5")
                || st_low.contains("opacity:0.6")
            {
                next.fg = THEME.text_muted;
            }
        }
        if matches!(tag.as_str(), "div" | "p" | "h1" | "h2" | "h3" | "h4" | "li")
            && !cls.contains(" tag ")
            && !cls.contains(" price ")
        {
            push_newline(&mut paragraphs);
        }
        if !self_closing {
            style_stack.push(next);
        }
        if tag == "q" {
            push_text(&mut paragraphs, next, "“");
        } else if cls.contains(" tag ") {
            push_text(&mut paragraphs, next, "[");
        }
    }

    // Wrap each paragraph into lines <= max_width
    let mut wrapped: Vec<RichLine> = Vec::new();
    for para in paragraphs {
        match para {
            RichLine::Divider => wrapped.push(RichLine::Divider),
            RichLine::Spans(mut spans) => {
                spans.retain(|s| !s.text.is_empty());
                if spans.is_empty() {
                    continue;
                }
                spans[0].text = spans[0].text.trim_start().to_string();
                if spans.iter().all(|s| s.text.trim().is_empty()) {
                    continue;
                }
                let mut cur_line: Vec<RichSpan> = Vec::new();
                let mut cur_w = 0usize;
                for sp in spans {
                    for tok in split_ws_tokens(&sp.text) {
                        let tw = display_width(tok);
                        let is_ws = tok.chars().all(|c| c.is_whitespace());
                        if cur_w == 0 && is_ws {
                            continue;
                        }
                        if cur_w + tw <= max_width {
                            cur_line.push(RichSpan {
                                text: tok.to_string(),
                                fg: sp.fg,
                                attr: sp.attr,
                            });
                            cur_w += tw;
                        } else if tw > max_width {
                            let mut chunk = String::new();
                            let mut cw = 0usize;
                            for ch in tok.chars() {
                                let w = display_width(&ch.to_string());
                                if cur_w + cw + w > max_width {
                                    if !chunk.is_empty() {
                                        cur_line.push(RichSpan {
                                            text: std::mem::take(&mut chunk),
                                            fg: sp.fg,
                                            attr: sp.attr,
                                        });
                                    }
                                    wrapped.push(RichLine::Spans(std::mem::take(&mut cur_line)));
                                    cur_w = 0;
                                    chunk.push(ch);
                                    cw = w;
                                } else {
                                    chunk.push(ch);
                                    cw += w;
                                }
                            }
                            if !chunk.is_empty() {
                                cur_line.push(RichSpan {
                                    text: chunk,
                                    fg: sp.fg,
                                    attr: sp.attr,
                                });
                                cur_w += cw;
                            }
                        } else {
                            if !cur_line.is_empty() {
                                wrapped.push(RichLine::Spans(std::mem::take(&mut cur_line)));
                            }
                            cur_w = 0;
                            if !is_ws {
                                cur_line.push(RichSpan {
                                    text: tok.to_string(),
                                    fg: sp.fg,
                                    attr: sp.attr,
                                });
                                cur_w = tw;
                            }
                        }
                    }
                }
                if !cur_line.is_empty() {
                    wrapped.push(RichLine::Spans(cur_line));
                }
            }
        }
    }

    // Collapse duplicate/outer dividers
    let mut cleaned: Vec<RichLine> = Vec::with_capacity(wrapped.len());
    for ln in wrapped {
        if matches!(ln, RichLine::Divider)
            && (cleaned.is_empty() || matches!(cleaned.last(), Some(RichLine::Divider)))
        {
            continue;
        }
        cleaned.push(ln);
    }
    while matches!(cleaned.last(), Some(RichLine::Divider)) {
        cleaned.pop();
    }
    cleaned
}

fn split_ws_tokens(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut in_ws: Option<bool> = None;
    for (idx, ch) in s.char_indices() {
        let ws = ch.is_whitespace();
        if let Some(prev) = in_ws {
            if prev != ws {
                out.push(&s[start..idx]);
                start = idx;
                in_ws = Some(ws);
            }
        } else {
            in_ws = Some(ws);
        }
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

pub fn draw_rich_lines(
    screen: &mut ScreenBuffer,
    lines: &[RichLine],
    x: i32,
    y: i32,
    w: i32,
    max_h: i32,
    bg: Option<i32>,
    scroll: usize,
) -> i32 {
    let mut drawn = 0;
    for ln in lines.iter().skip(scroll) {
        if drawn >= max_h {
            break;
        }
        let row_y = y + drawn;
        match ln {
            RichLine::Divider => {
                screen.draw_h_line(x, row_y, w, THEME.border, bg, '─');
            }
            RichLine::Spans(spans) => {
                let mut col = x;
                for sp in spans {
                    if col >= x + w {
                        break;
                    }
                    let used = screen.draw_text(
                        col,
                        row_y,
                        &sp.text,
                        sp.fg,
                        bg,
                        sp.attr,
                        (x + w - col) as usize,
                    );
                    col += used as i32;
                }
            }
        }
        drawn += 1;
    }
    drawn
}
