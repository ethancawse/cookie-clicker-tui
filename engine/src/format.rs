//! Exact ports of Cookie Clicker formatting, base64, JS escape/unescape, time phrasing,
//! and bakery name generation (`base64.js`, `main.js:170-277`, `main.js:6477-6532`).

use crate::loc::Loc;
use crate::prng::SeedRng;

const FORMAT_LONG_HEAD: [&str; 10] = [
    " thousand",
    " million",
    " billion",
    " trillion",
    " quadrillion",
    " quintillion",
    " sextillion",
    " septillion",
    " octillion",
    " nonillion",
];

const LONG_PREFIXES: [&str; 10] = [
    "", "un", "duo", "tre", "quattuor", "quin", "sex", "septen", "octo", "novem",
];

const LONG_SUFFIXES: [&str; 9] = [
    "decillion",
    "vigintillion",
    "trigintillion",
    "quadragintillion",
    "quinquagintillion",
    "sexagintillion",
    "septuagintillion",
    "octogintillion",
    "nonagintillion",
];

fn long_notation(base: usize) -> Option<String> {
    if base < FORMAT_LONG_HEAD.len() {
        return Some(FORMAT_LONG_HEAD[base].to_string());
    }
    let idx = base - FORMAT_LONG_HEAD.len();
    let suf = idx / 10;
    let pre = idx % 10;
    if suf < LONG_SUFFIXES.len() {
        Some(format!(" {}{}", LONG_PREFIXES[pre], LONG_SUFFIXES[suf]))
    } else {
        None
    }
}

/// JS-exact `Math.round(x)`: ties go toward +infinity (i.e. `(x + 0.5).floor()`).
#[inline]
pub fn js_round(x: f64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    (x + 0.5).floor()
}

fn format_js_float_3(val: f64) -> String {
    let rounded = js_round(val * 1000.0) / 1000.0;
    if rounded == 0.0 {
        return "0".to_string();
    }
    let s = format!("{rounded:.3}");
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    trimmed.to_string()
}

fn add_commas(s: &str) -> String {
    // Only add commas to the integer part before any '.' or ' ' (matching JS regex /\B(?=(\d{3})+(?!\d))/g)
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + 8);
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            let run = &s[start..i];
            // Check if this digit run is immediately preceded by '.' (fractional part)
            let is_frac = start > 0 && bytes[start - 1] == b'.';
            if is_frac || run.len() <= 3 {
                out.push_str(run);
            } else {
                let len = run.len();
                for (k, ch) in run.chars().enumerate() {
                    if k > 0 && (len - k) % 3 == 0 {
                        out.push(',');
                    }
                    out.push(ch);
                }
            }
        } else {
            let ch = s[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Exact port of `Beautify(val, floats)` (`main.js:222-237`).
/// `raw_format` corresponds to `Game.prefs.format != 0` (when true, disables short words like "million").
pub fn beautify(mut val: f64, floats: usize, raw_format: bool) -> String {
    if !val.is_finite() {
        return if val.is_nan() {
            "NaN".to_string()
        } else if val.is_sign_negative() {
            "-Infinity".to_string()
        } else {
            "Infinity".to_string()
        };
    }
    let mut negative = val < 0.0;
    let mut decimal = String::new();
    let fixed_str = format!("{:.prec$}", val, prec = floats);
    let fixed_num: f64 = fixed_str.parse().unwrap_or(val);
    if floats > 0 && val.abs() < 1000.0 && fixed_num.floor() != fixed_num {
        if let Some((_, frac)) = fixed_str.split_once('.') {
            decimal.push('.');
            decimal.push_str(frac);
        }
    }
    val = val.abs().floor();
    if floats > 0 && (fixed_num - (val + 1.0)).abs() < 1e-9 {
        val += 1.0;
    }

    let output = if raw_format {
        if val >= 1e21 {
            format_js_precision_3(val)
        } else {
            add_commas(&format_js_float_3(val))
        }
    } else if val >= 1_000_000.0 {
        let mut v = val / 1000.0;
        let mut base = 0usize;
        while js_round(v) >= 1000.0 {
            v /= 1000.0;
            base += 1;
        }
        match long_notation(base) {
            Some(not) => format!("{}{}", add_commas(&format_js_float_3(v)), not),
            None => "Infinity".to_string(),
        }
    } else {
        add_commas(&format_js_float_3(val))
    };

    if output == "0" {
        negative = false;
    }
    if negative {
        format!("-{output}{decimal}")
    } else {
        format!("{output}{decimal}")
    }
}

fn format_js_precision_3(val: f64) -> String {
    let s = format!("{val:.2e}");
    if let Some((m, e)) = s.split_once('e') {
        if e.starts_with('-') {
            format!("{m}e{e}")
        } else {
            format!("{m}e+{e}")
        }
    } else {
        s
    }
}

/// Exact port of `shortenNumber(val)` (`main.js:238-255`).
pub fn shorten_number(val: f64) -> f64 {
    if val >= 1_000_000.0 && val.is_finite() {
        // JS only uses scientific notation for >= 1e21
        if val < 1e21 {
            return val;
        }
        let s = format!("{val:.15e}");
        if let Some((mant, exp)) = s.split_once('e') {
            let trimmed_m = mant.trim_end_matches('0').trim_end_matches('.');
            let mut out = String::new();
            for (i, ch) in trimmed_m.chars().enumerate() {
                out.push(if i < 6 { ch } else { '0' });
            }
            out.push('e');
            out.push_str(exp);
            return out.parse::<f64>().unwrap_or(val);
        }
    }
    val
}

/// Exact port of `Game.sayTime(time, detail)` (`main.js:6477-6532`).
/// `time` is in frames where `fps = 30.0` frames == 1 second.
pub fn say_time(time: f64, detail: i32, fps: f64, loc: &Loc, raw_format: bool) -> String {
    if time <= 0.0 || !time.is_finite() {
        return String::new();
    }
    let t = time.floor();
    let day_f = fps * 60.0 * 60.0 * 24.0;
    let hour_f = fps * 60.0 * 60.0;
    let min_f = fps * 60.0;

    if detail == -1 {
        let days = if t >= day_f { (t / day_f).floor() } else { 0.0 };
        let mut hours = if t >= hour_f { (t / hour_f).floor() } else { 0.0 };
        let mut minutes = if t >= min_f { (t / min_f).floor() } else { 0.0 };
        let mut seconds = if t >= fps { (t / fps).floor() } else { 0.0 };
        hours -= days * 24.0;
        minutes -= hours * 60.0 + days * 24.0 * 60.0;
        seconds -= minutes * 60.0 + hours * 3600.0 + days * 86400.0;
        if days > 10.0 {
            hours = 0.0;
        }
        if days > 0.0 {
            minutes = 0.0;
            seconds = 0.0;
        }
        if hours > 0.0 {
            seconds = 0.0;
        }
        let mut bits = Vec::new();
        if days > 0.0 {
            bits.push(loc.plural("%1 day", days, &beautify(days, 0, raw_format)));
        }
        if hours > 0.0 {
            bits.push(loc.plural("%1 hour", hours, &beautify(hours, 0, raw_format)));
        }
        if minutes > 0.0 {
            bits.push(loc.plural("%1 minute", minutes, &beautify(minutes, 0, raw_format)));
        }
        if seconds > 0.0 {
            bits.push(loc.plural("%1 second", seconds, &beautify(seconds, 0, raw_format)));
        }
        if bits.is_empty() {
            loc.t("less than 1 second")
        } else {
            bits.join(", ")
        }
    } else if t >= day_f && detail < 2 {
        let v = (t / day_f).floor();
        loc.plural("%1 day", v, &beautify(v, 0, raw_format))
    } else if t >= hour_f && detail < 3 {
        let v = (t / hour_f).floor();
        loc.plural("%1 hour", v, &beautify(v, 0, raw_format))
    } else if t >= min_f && detail < 4 {
        let v = (t / min_f).floor();
        loc.plural("%1 minute", v, &beautify(v, 0, raw_format))
    } else if t >= fps && detail < 5 {
        let v = (t / fps).floor();
        loc.plural("%1 second", v, &beautify(v, 0, raw_format))
    } else {
        loc.t("less than 1 second")
    }
}

/* ============================================================================
   Base64 (`utf8_to_b64` / `b64_to_utf8`) & JS `escape` / `unescape`
   ============================================================================ */

const B64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        out.push(B64_TABLE[(b0 >> 2) as usize] as char);
        out.push(B64_TABLE[(((b0 & 3) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64_TABLE[(((b1 & 15) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64_TABLE[(b2 & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn base64_decode(input: &str) -> Option<Vec<u8>> {
    let mut vals = Vec::with_capacity(input.len());
    for b in input.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => 64,
            _ => continue, // matches Base64.decode stripping non-base64 chars
        };
        vals.push(v);
    }
    let mut out = Vec::with_capacity(vals.len() * 3 / 4);
    let mut i = 0;
    while i + 1 < vals.len() {
        let e1 = vals[i];
        let e2 = vals[i + 1];
        let e3 = if i + 2 < vals.len() { vals[i + 2] } else { 64 };
        let e4 = if i + 3 < vals.len() { vals[i + 3] } else { 64 };
        if e1 == 64 || e2 == 64 {
            break;
        }
        out.push((e1 << 2) | (e2 >> 4));
        if e3 != 64 {
            out.push(((e2 & 15) << 4) | (e3 >> 2));
        }
        if e4 != 64 {
            out.push(((e3 & 3) << 6) | e4);
        }
        i += 4;
    }
    Some(out)
}

/// Exact match for Cookie Clicker's `utf8_to_b64(str)` (`main.js:126`).
pub fn utf8_to_b64(input: &str) -> String {
    base64_encode(input.as_bytes())
}

/// Exact match for Cookie Clicker's `b64_to_utf8(str)` (`main.js:127`).
pub fn b64_to_utf8(input: &str) -> Option<String> {
    let bytes = base64_decode(input)?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Exact JS `escape(str)` (ECMA-262 Annex B.2.1.1) used in Cookie Clicker's `WriteSave`.
pub fn js_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for u in input.encode_utf16() {
        let ok = matches!(
            u,
            0x30..=0x39 // 0-9
            | 0x41..=0x5A // A-Z
            | 0x61..=0x7A // a-z
            | 0x40 // @
            | 0x2A // *
            | 0x5F // _
            | 0x2B // +
            | 0x2D // -
            | 0x2E // .
            | 0x2F // /
        );
        if ok {
            out.push(u as u8 as char);
        } else if u < 0x100 {
            out.push_str(&format!("%{:02X}", u));
        } else {
            out.push_str(&format!("%u{:04X}", u));
        }
    }
    out
}

/// Exact JS `unescape(str)` (ECMA-262 Annex B.2.1.2) used in Cookie Clicker's `LoadSave`.
pub fn js_unescape(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut units: Vec<u16> = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 5 < bytes.len() && bytes[i + 1] == b'u' {
                if let Ok(val) = u16::from_str_radix(&input[i + 2..i + 6], 16) {
                    units.push(val);
                    i += 6;
                    continue;
                }
            } else if i + 2 < bytes.len() {
                if let Ok(val) = u16::from_str_radix(&input[i + 1..i + 3], 16) {
                    units.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        // Regular UTF-8 char -> UTF-16 code units
        let ch = input[i..].chars().next().unwrap();
        let mut buf = [0u16; 2];
        for u in ch.encode_utf16(&mut buf) {
            units.push(*u);
        }
        i += ch.len_utf8();
    }
    String::from_utf16_lossy(&units)
}

/// `Game.makeSeed()` (`main.js:1728`): 5 random lowercase ASCII letters.
pub fn make_seed(rng: &mut SeedRng) -> String {
    const CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyz";
    let mut s = String::with_capacity(5);
    for _ in 0..5 {
        let idx = rng.next_usize(CHARS.len());
        s.push(CHARS[idx] as char);
    }
    s
}

/// Exact Cookie Clicker `Game.RandomBakeryName()` word lists (`main.js:2174-2240`).
const BAKERY_FIRST: &[&str] = &[
    "Magic", "Fantastic", "Fancy", "Sassy", "Snazzy", "Pretty", "Cute", "Pirate", "Ninja",
    "Zombie", "Robot", "Radical", "Urban", "Cool", "Hella", "Sweet", "Awful", "Double",
    "Triple", "Turbo", "Techno", "Disco", "Electro", "Dancing", "Wonder", "Mutant", "Space",
    "Science", "Medieval", "Future", "Captain", "Bearded", "Lovely", "Tiny", "Big", "Fire",
    "Water", "Frozen", "Metal", "Plastic", "Solid", "Liquid", "Moldy", "Shiny", "Happy",
    "Happy Little", "Slimy", "Tasty", "Delicious", "Hungry", "Greedy", "Lethal", "Professor",
    "Doctor", "Power", "Chocolate", "Crumbly", "Choklit", "Righteous", "Glorious", "Mnemonic",
    "Psychic", "Frenetic", "Hectic", "Crazy", "Royal", "El", "Von",
];

const BAKERY_SECOND: &[&str] = &[
    "Cookie", "Biscuit", "Muffin", "Scone", "Cupcake", "Pancake", "Chip", "Sprocket", "Gizmo",
    "Puppet", "Mitten", "Sock", "Teapot", "Mystery", "Baker", "Cook", "Grandma", "Click",
    "Clicker", "Spaceship", "Factory", "Portal", "Machine", "Experiment", "Monster", "Panic",
    "Burglar", "Bandit", "Booty", "Potato", "Pizza", "Burger", "Sausage", "Meatball",
    "Spaghetti", "Macaroni", "Kitten", "Puppy", "Giraffe", "Zebra", "Parrot", "Dolphin",
    "Duckling", "Sloth", "Turtle", "Goblin", "Pixie", "Gnome", "Computer", "Pirate", "Ninja",
    "Zombie", "Robot",
];

pub fn random_bakery_name(rng: &mut SeedRng) -> String {
    let b = rng.choose(BAKERY_SECOND).copied().unwrap_or("Cookie");
    if rng.next_f64() > 0.05 {
        let a = rng.choose(BAKERY_FIRST).copied().unwrap_or("Magic");
        format!("{a} {b}")
    } else {
        format!("Mc{b}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beautify_matches_cookie_clicker() {
        assert_eq!(beautify(0.0, 0, false), "0");
        assert_eq!(beautify(15.0, 0, false), "15");
        assert_eq!(beautify(12345.0, 0, false), "12,345");
        assert_eq!(beautify(12.5, 1, false), "12.5");
        assert_eq!(beautify(1_000_000.0, 0, false), "1 million");
        assert_eq!(beautify(1_543_210.0, 0, false), "1.543 million");
        assert_eq!(beautify(1.2345e30, 0, false), "1.235 nonillion");
        assert_eq!(beautify(1.2345e33, 0, false), "1.234 decillion");
        assert_eq!(beautify(-500.0, 0, false), "-500");
    }

    #[test]
    fn escape_and_base64_roundtrip() {
        let orig = "2.053||test|Ethan's bakery!END!";
        let b64 = utf8_to_b64(orig);
        let esc = js_escape(&format!("{b64}!END!"));
        let unesc = js_unescape(&esc);
        let raw = unesc.strip_suffix("!END!").unwrap();
        assert_eq!(b64_to_utf8(raw).unwrap(), orig);
    }
}
