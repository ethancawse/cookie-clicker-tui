//! Cell-native accents and compact readouts shared by the three Minimal panes.
use cookie_engine::GameState;

use super::helpers::fmt;
use crate::tui::screen::{display_width, ScreenBuffer, ATTR_BOLD, THEME};

pub(super) const BRASS: i32 = 0xffca78;
pub(super) const SKY: i32 = 0x98caff;
pub(super) const MINT: i32 = 0x7ce4b5;
pub(super) const CORAL: i32 = 0xff8787;
pub(super) const RULE: i32 = 0x354e66;
pub(super) const BAND: i32 = 0x1b3046;

/// Retain the selected number format where it fits. Never cut off the exponent.
pub(super) fn amount(g: &GameState, n: f64, decimals: usize, width: i32) -> String {
    fit_amount(fmt(g, n, decimals), n, width)
}

pub(super) fn fit_amount(text: String, n: f64, width: i32) -> String {
    if text.len() <= width.max(1) as usize || !n.is_finite() {
        return text;
    }
    let tier = (n.log10().floor() / 3.0) as usize;
    if let Some(suffix) = ["", "k", "M", "B", "T", "Qa", "Qi", "Sx", "Sp", "Oc", "No"].get(tier) {
        if tier > 0 {
            let short = n / 1000_f64.powi(tier as i32);
            let digits = if short < 10.0 { 2 } else if short < 100.0 { 1 } else { 0 };
            let compact = format!("{short:.digits$}{suffix}");
            if compact.len() <= width.max(1) as usize {
                return compact;
            }
        }
    }
    let digits = (width - if n >= 1e100 { 6 } else { 5 }).clamp(0, 3) as usize;
    format!("{n:.digits$e}")
}

pub(super) fn meter(screen: &mut ScreenBuffer, x: i32, y: i32, w: i32, fraction: f64, color: i32) {
    if w < 1 { return; }
    let n = (fraction.clamp(0.0, 1.0) * w as f64).floor() as i32;
    screen.draw_h_line(x, y, n, color, None, '━');
    screen.draw_h_line(x + n, y, w - n, RULE, None, '─');
    if fraction > 0.0 && n < w {
        screen.set_cell(x + n, y, '╸', color, None, 0);
    }
}

pub(super) fn heading(screen: &mut ScreenBuffer, x: i32, y: i32, w: i32, label: &str) {
    let n = screen.draw_text(x, y, label, BRASS, None, ATTR_BOLD, w.max(0) as usize) as i32;
    if w > n + 1 {
        screen.draw_h_line(x + n + 1, y, w - n - 1, RULE, None, '─');
    }
}

pub(super) fn pair(screen: &mut ScreenBuffer, x: i32, y: i32, w: i32, key: &str, value: &str, color: i32) {
    let room = w - display_width(value) as i32 - 1;
    screen.draw_text(x, y, key, THEME.text_muted, None, 0, room.max(0) as usize);
    screen.draw_right(x, y, w, value, color, None, ATTR_BOLD);
}
