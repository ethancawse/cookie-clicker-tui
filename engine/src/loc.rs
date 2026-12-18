//! Pure-Rust Cookie Clicker localization loader & formatter (`loc/*.js`).
//!
//! Directly parses Cookie Clicker's `AddLanguage('EN','english',{ ... });` files
//! without any JavaScript interpreter.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Clone, Debug)]
pub enum LocEntry {
    Single(String),
    Plural(Vec<String>),
}

#[derive(Clone, Debug)]
pub struct LangInfo {
    pub code: &'static str,
    pub name_en: &'static str,
    pub name_native: &'static str,
    pub change_language: &'static str,
    pub is_en: bool,
}

pub const LANGS: &[LangInfo] = &[
    LangInfo { code: "EN", name_en: "English", name_native: "English", change_language: "Language", is_en: true },
    LangInfo { code: "FR", name_en: "French", name_native: "Français", change_language: "Langue", is_en: false },
    LangInfo { code: "DE", name_en: "German", name_native: "Deutsch", change_language: "Sprache", is_en: false },
    LangInfo { code: "NL", name_en: "Dutch", name_native: "Nederlands", change_language: "Taal", is_en: false },
    LangInfo { code: "CS", name_en: "Czech", name_native: "Čeština", change_language: "Jazyk", is_en: false },
    LangInfo { code: "PL", name_en: "Polish", name_native: "Polski", change_language: "Język", is_en: false },
    LangInfo { code: "IT", name_en: "Italian", name_native: "Italiano", change_language: "Lingua", is_en: false },
    LangInfo { code: "ES", name_en: "Spanish", name_native: "Español", change_language: "Idioma", is_en: false },
    LangInfo { code: "PT-BR", name_en: "Portuguese", name_native: "Português", change_language: "Idioma", is_en: false },
    LangInfo { code: "JA", name_en: "Japanese", name_native: "日本語", change_language: "言語", is_en: false },
    LangInfo { code: "ZH-CN", name_en: "Chinese", name_native: "中文", change_language: "语言", is_en: false },
    LangInfo { code: "KO", name_en: "Korean", name_native: "한글", change_language: "언어", is_en: false },
    LangInfo { code: "RU", name_en: "Russian", name_native: "Русский", change_language: "Язык", is_en: false },
    LangInfo { code: "DA", name_en: "Danish", name_native: "Dansk", change_language: "Sprog", is_en: false },
    LangInfo { code: "NO", name_en: "Norwegian", name_native: "Norsk", change_language: "Språk", is_en: false },
];

#[derive(Clone, Debug)]
pub struct Loc {
    pub lang_id: String,
    pub is_en: bool,
    pub strings: HashMap<String, LocEntry>,
    pub fallback: HashMap<String, LocEntry>,
    pub by_part: HashMap<String, String>,
}

impl Default for Loc {
    fn default() -> Self {
        Self::new_english_builtin()
    }
}

impl Loc {
    /// Minimal built-in English fallback so the engine runs even without external `loc/*.js` files.
    pub fn new_english_builtin() -> Self {
        let mut strings = HashMap::new();
        for (k, sg, pl) in [
            ("%1 cookie", "%1 cookie", "%1 cookies"),
            ("%1 sugar lump", "%1 sugar lump", "%1 sugar lumps"),
            ("%1 heavenly chip", "%1 heavenly chip", "%1 heavenly chips"),
            ("%1 golden cookie", "%1 golden cookie", "%1 golden cookies"),
            ("%1 building", "%1 building", "%1 buildings"),
            ("%1 upgrade", "%1 upgrade", "%1 upgrades"),
            ("%1 day", "%1 day", "%1 days"),
            ("%1 hour", "%1 hour", "%1 hours"),
            ("%1 minute", "%1 minute", "%1 minutes"),
            ("%1 second", "%1 second", "%1 seconds"),
            ("%1 char", "%1 char", "%1 chars"),
            ("with %1 ascension", "with %1 ascension", "with %1 ascensions"),
        ] {
            strings.insert(
                k.to_string(),
                LocEntry::Plural(vec![sg.to_string(), pl.to_string()]),
            );
        }
        Self {
            lang_id: "EN".to_string(),
            is_en: true,
            strings: strings.clone(),
            fallback: strings,
            by_part: HashMap::new(),
        }
    }

    /// Load a `loc/<CODE>.js` file from Cookie Clicker's `src/loc/` directory in pure Rust.
    pub fn load_file(&mut self, loc_dir: &Path, code: &str) -> Result<(), String> {
        let path = loc_dir.join(format!("{code}.js"));
        let raw = fs::read_to_string(&path).map_err(|e| format!("Failed reading {}: {e}", path.display()))?;
        self.load_js_source(code, &raw)
    }

    pub fn load_js_source(&mut self, code: &str, src: &str) -> Result<(), String> {
        let start = src
            .find('{')
            .ok_or_else(|| "Missing object start in loc file".to_string())?;
        let end = src
            .rfind('}')
            .ok_or_else(|| "Missing object end in loc file".to_string())?;
        let body = &src[start..=end];
        let parsed = parse_loc_object(body)?;

        let mut map = HashMap::with_capacity(parsed.len());
        let mut by_part = HashMap::with_capacity(parsed.len() / 2);

        for (k, v) in parsed {
            if k.is_empty() {
                continue;
            }
            if let Some((head, tail)) = k.split_once(']') {
                if !tail.is_empty() && !head.starts_with("[COMMENT:") && head.starts_with('[') {
                    let part = &head[1..];
                    by_part.entry(part.to_string()).or_insert_with(|| k.clone());
                }
            }
            let entry = match v {
                LocEntry::Single(s) if s == "/" => LocEntry::Single(k.clone()),
                other => other,
            };
            map.insert(k, entry);
        }

        if code == "EN" {
            self.fallback = map.clone();
        }
        self.lang_id = code.to_string();
        self.is_en = code == "EN";
        self.strings = map;
        self.by_part = by_part;
        Ok(())
    }

    pub fn find_by_part(&self, part: &str) -> Option<&str> {
        self.by_part.get(part).map(|s| s.as_str())
    }

    pub fn t(&self, id: &str) -> String {
        self.fmt(id, &[])
    }

    pub fn fmt(&self, id: &str, params: &[&str]) -> String {
        let entry = self.strings.get(id).or_else(|| self.fallback.get(id));
        match entry {
            Some(LocEntry::Single(s)) => substitute(s, params),
            Some(LocEntry::Plural(arr)) => {
                if params.is_empty() {
                    arr.first().cloned().unwrap_or_else(|| id.to_string())
                } else {
                    let n = params[0].replace(',', "").parse::<f64>().unwrap_or(1.0);
                    let idx = usize::from((n - 1.0).abs() > 1e-9).min(arr.len().saturating_sub(1));
                    let chosen = arr.get(idx).map(|s| s.as_str()).unwrap_or(id);
                    substitute(chosen, params)
                }
            }
            None => substitute(id, params),
        }
    }

    pub fn plural(&self, id: &str, n: f64, formatted: &str) -> String {
        let entry = self.strings.get(id).or_else(|| self.fallback.get(id));
        match entry {
            Some(LocEntry::Plural(arr)) => {
                let idx = usize::from((n.floor().abs() - 1.0).abs() > 1e-9)
                    .min(arr.len().saturating_sub(1));
                let chosen = arr.get(idx).map(|s| s.as_str()).unwrap_or(id);
                chosen.replace("%1", formatted)
            }
            Some(LocEntry::Single(s)) => s.replace("%1", formatted),
            None => id.replace("%1", formatted),
        }
    }
}

fn substitute(template: &str, params: &[&str]) -> String {
    if params.is_empty() {
        return template.to_string();
    }
    let mut out = String::with_capacity(template.len() + 16);
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '%' {
            if let Some(&d) = chars.peek() {
                if let Some(digit) = d.to_digit(10) {
                    if digit >= 1 && (digit as usize) <= params.len() {
                        chars.next();
                        out.push_str(params[(digit - 1) as usize]);
                        continue;
                    }
                }
            }
        }
        out.push(c);
    }
    out
}

/// Minimal zero-dependency parser for Cookie Clicker's JSON-like `loc/*.js` top-level object.
fn parse_loc_object(src: &str) -> Result<Vec<(String, LocEntry)>, String> {
    let bytes = src.as_bytes();
    let mut i = 0;

    fn skip_ws(b: &[u8], i: &mut usize) {
        while *i < b.len() {
            match b[*i] {
                b' ' | b'\t' | b'\r' | b'\n' => *i += 1,
                b'/' if *i + 1 < b.len() && b[*i + 1] == b'/' => {
                    *i += 2;
                    while *i < b.len() && b[*i] != b'\n' {
                        *i += 1;
                    }
                }
                b'/' if *i + 1 < b.len() && b[*i + 1] == b'*' => {
                    *i += 2;
                    while *i + 1 < b.len() && !(b[*i] == b'*' && b[*i + 1] == b'/') {
                        *i += 1;
                    }
                    *i = (*i + 2).min(b.len());
                }
                _ => break,
            }
        }
    }

    fn parse_str(src: &str, i: &mut usize) -> Result<String, String> {
        let b = src.as_bytes();
        let quote = *b.get(*i).ok_or("Unexpected EOF expecting string")?;
        if quote != b'"' && quote != b'\'' {
            return Err(format!("Expected quote at offset {}", *i));
        }
        *i += 1;
        let mut out = String::new();
        while *i < b.len() {
            let c = b[*i];
            if c == quote {
                *i += 1;
                return Ok(out);
            }
            if c == b'\\' {
                *i += 1;
                let esc = *b.get(*i).ok_or("Unexpected EOF in string escape")?;
                *i += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\'' => out.push('\''),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'u' => {
                        if *i + 4 > b.len() {
                            return Err("Truncated \\u escape".to_string());
                        }
                        let hex = &src[*i..*i + 4];
                        let u = u16::from_str_radix(hex, 16)
                            .map_err(|_| format!("Invalid \\u escape: {hex}"))?;
                        *i += 4;
                        if (0xD800..=0xDBFF).contains(&u) && *i + 6 <= b.len() && &src[*i..*i + 2] == "\\u" {
                            if let Ok(low) = u16::from_str_radix(&src[*i + 2..*i + 6], 16) {
                                if (0xDC00..=0xDFFF).contains(&low) {
                                    *i += 6;
                                    let cp = 0x10000 + (((u as u32 - 0xD800) << 10) | (low as u32 - 0xDC00));
                                    if let Some(ch) = char::from_u32(cp) {
                                        out.push(ch);
                                        continue;
                                    }
                                }
                            }
                        }
                        if let Some(ch) = char::from_u32(u as u32) {
                            out.push(ch);
                        }
                    }
                    other => out.push(other as char),
                }
            } else {
                let ch = src[*i..].chars().next().unwrap();
                out.push(ch);
                *i += ch.len_utf8();
            }
        }
        Err("Unterminated string".to_string())
    }

    fn skip_nested_obj(src: &str, i: &mut usize) -> Result<(), String> {
        let b = src.as_bytes();
        let mut depth = 0usize;
        while *i < b.len() {
            skip_ws(b, i);
            match b.get(*i) {
                Some(b'{') => {
                    depth += 1;
                    *i += 1;
                }
                Some(b'}') => {
                    *i += 1;
                    depth -= 1;
                    if depth == 0 {
                        return Ok(());
                    }
                }
                Some(b'"' | b'\'') => {
                    let _ = parse_str(src, i)?;
                }
                Some(_) => *i += 1,
                None => return Err("Unterminated nested object".to_string()),
            }
        }
        Ok(())
    }

    skip_ws(bytes, &mut i);
    if bytes.get(i) != Some(&b'{') {
        return Err("Expected '{'".to_string());
    }
    i += 1;

    let mut out = Vec::new();
    loop {
        skip_ws(bytes, &mut i);
        match bytes.get(i) {
            Some(b'}') | None => break,
            Some(b',') => {
                i += 1;
                continue;
            }
            _ => {}
        }
        let key = parse_str(src, &mut i)?;
        skip_ws(bytes, &mut i);
        if bytes.get(i) != Some(&b':') {
            return Err(format!("Expected ':' after key {key:?} at offset {i}"));
        }
        i += 1;
        skip_ws(bytes, &mut i);
        match bytes.get(i) {
            Some(b'"' | b'\'') => {
                let val = parse_str(src, &mut i)?;
                out.push((key, LocEntry::Single(val)));
            }
            Some(b'[') => {
                i += 1;
                let mut items = Vec::new();
                loop {
                    skip_ws(bytes, &mut i);
                    match bytes.get(i) {
                        Some(b']') => {
                            i += 1;
                            break;
                        }
                        Some(b',') => {
                            i += 1;
                        }
                        Some(b'"' | b'\'') => {
                            items.push(parse_str(src, &mut i)?);
                        }
                        _ => return Err(format!("Unexpected token inside loc array at {i}")),
                    }
                }
                out.push((key, LocEntry::Plural(items)));
            }
            Some(b'{') => {
                skip_nested_obj(src, &mut i)?;
            }
            _ => return Err(format!("Unexpected loc value at offset {i}")),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_15_steam_loc_files_without_js() {
        let loc_dir = Path::new(r"D:\PC Games\Steam\steamapps\common\Cookie Clicker\resources\app\src\loc");
        if !loc_dir.exists() {
            return;
        }
        let mut loc = Loc::default();
        for lang in LANGS {
            loc.load_file(loc_dir, lang.code)
                .unwrap_or_else(|e| panic!("Failed to parse {}.js: {}", lang.code, e));
            assert!(loc.strings.len() > 500, "Expected >500 entries in {}", lang.code);
        }
        loc.load_file(loc_dir, "EN").unwrap();
        assert_eq!(loc.plural("%1 cookie", 1.0, "1"), "1 cookie");
        assert_eq!(loc.plural("%1 cookie", 5.0, "5"), "5 cookies");
        assert!(loc.find_by_part("Upgrade name 0").is_some());
    }
}
