//! JSON persistence for presentation, resolution and language preferences.
//! Never stores save strings (`CookieClickerGame` is excluded to keep saves in save.txt only).

use cookie_engine::save::save_file_atomic;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub struct LocalStorage {
    path: PathBuf,
    map: BTreeMap<String, String>,
    persist: bool,
}

impl LocalStorage {
    pub fn load(path: &Path, persist: bool) -> Self {
        let mut map = BTreeMap::new();
        if persist {
            if let Ok(raw) = fs::read_to_string(path) {
                parse_flat_json(&raw, &mut map);
            }
        }
        Self {
            path: path.to_path_buf(),
            map,
            persist,
        }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.map.get(key).map(|s| s.as_str())
    }

    pub fn set(&mut self, key: &str, val: impl Into<String>) {
        if key == "CookieClickerGame" {
            return;
        }
        let val = val.into();
        if self.map.get(key) == Some(&val) {
            return;
        }
        self.map.insert(key.to_string(), val);
        self.flush();
    }

    pub fn remove(&mut self, key: &str) {
        if self.map.remove(key).is_some() {
            self.flush();
        }
    }

    pub fn flush(&self) {
        if !self.persist {
            return;
        }
        let mut out = String::from("{\n");
        let len = self.map.len();
        for (i, (k, v)) in self.map.iter().enumerate() {
            out.push_str("  \"");
            push_json_escaped(&mut out, k);
            out.push_str("\": \"");
            push_json_escaped(&mut out, v);
            out.push('"');
            if i + 1 < len {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str("}\n");
        let _ = save_file_atomic(&self.path, &out, None);
    }
}

fn push_json_escaped(out: &mut String, s: &str) {
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
}

fn parse_flat_json(raw: &str, out: &mut BTreeMap<String, String>) {
    let bytes = raw.as_bytes();
    let mut i = 0;
    let next_str = |idx: &mut usize| -> Option<String> {
        while *idx < bytes.len() && bytes[*idx] != b'"' {
            *idx += 1;
        }
        if *idx >= bytes.len() {
            return None;
        }
        *idx += 1;
        let mut s = String::new();
        while *idx < bytes.len() {
            let b = bytes[*idx];
            if b == b'"' {
                *idx += 1;
                return Some(s);
            }
            if b == b'\\' && *idx + 1 < bytes.len() {
                *idx += 1;
                match bytes[*idx] {
                    b'"' => s.push('"'),
                    b'\\' => s.push('\\'),
                    b'n' => s.push('\n'),
                    b'r' => s.push('\r'),
                    b't' => s.push('\t'),
                    other => s.push(other as char),
                }
                *idx += 1;
            } else {
                let ch = raw[*idx..].chars().next()?;
                s.push(ch);
                *idx += ch.len_utf8();
            }
        }
        None
    };

    while i < bytes.len() {
        let Some(k) = next_str(&mut i) else {
            break;
        };
        while i < bytes.len() && bytes[i] != b':' {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        i += 1;
        let Some(v) = next_str(&mut i) else {
            break;
        };
        out.insert(k, v);
    }
}
