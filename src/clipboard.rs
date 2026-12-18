//! Pure-Rust clipboard integration using OSC 52 + native OS clipboard (`arboard`).

use std::io::{self, IsTerminal, Write};

use base64::Engine;

pub fn copy_to_clipboard(text: &str) -> bool {
    if io::stdout().is_terminal() {
        let b64 = base64::engine::general_purpose::STANDARD.encode(text.as_bytes());
        let mut out = io::stdout().lock();
        let _ = write!(out, "\x1b]52;c;{b64}\x07");
        let _ = out.flush();
    }
    if let Ok(mut cb) = arboard::Clipboard::new() {
        if cb.set_text(text.to_string()).is_ok() {
            return true;
        }
    }
    false
}

pub fn read_from_clipboard() -> String {
    if let Ok(mut cb) = arboard::Clipboard::new() {
        if let Ok(text) = cb.get_text() {
            return text.trim().to_string();
        }
    }
    String::new()
}
