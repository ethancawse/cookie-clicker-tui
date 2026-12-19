//! Full raw terminal input parser (SGR 1006 mouse, X10 mouse fallback, bracketed paste,
//! DA1 Sixel & CSI 16t cell-size probes, Kitty graphics probe, CSI-u, modifyOtherKeys, UTF-8)
//! plus cross-platform raw TTY guard.

use std::io::{self, IsTerminal, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

pub const KITTY_QUERY: &str = "\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\";

pub const ENTER_SEQ: &str = concat!(
    "\x1b[?1049h", // Alternate screen buffer
    "\x1b[?25l",   // Hide cursor
    "\x1b[?1000h", // Basic mouse click reporting
    "\x1b[?1002h", // Button-event drag reporting
    "\x1b[?1003h", // Any-event hover reporting (live tooltips)
    "\x1b[?1004h", // Report focus changes for background music.
    "\x1b[?2033h", // Report view visibility independently of keyboard focus.
    "\x1b[?1006h", // SGR extended mouse coordinates (>223 cols)
    "\x1b[?2004h", // Bracketed paste mode
);

pub const EXIT_SEQ: &str = concat!(
    "\x1b[?2004l",
    "\x1b[?1006l",
    "\x1b[?2033l",
    "\x1b[?1004l",
    "\x1b[?1003l",
    "\x1b[?1002l",
    "\x1b[?1000l",
    "\x1b[?25h",
    "\x1b[0m",
    "\x1b[?1049l",
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyEvent {
    pub name: String,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub ch: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseKind {
    Down,
    Up,
    Drag,
    Move,
    WheelUp,
    WheelDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MouseEvent {
    pub kind: MouseKind,
    pub button: i8, // 0=left, 1=mid, 2=right, -1=none
    pub x: i32,
    pub y: i32,
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GraphicsReport {
    pub sixel: Option<bool>,
    pub kitty: Option<bool>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputEvent {
    Key(KeyEvent),
    Mouse(MouseEvent),
    Paste(String),
    Graphics(GraphicsReport),
    Focus(bool),
    Visible(bool),
    Resize(usize, usize),
}

pub struct InputParser {
    pending: Vec<u8>,
    in_paste: bool,
    paste_buf: Vec<u8>,
    pending_esc_at: Option<Instant>,
    pub events: Vec<InputEvent>,
}

impl Default for InputParser {
    fn default() -> Self {
        Self::new()
    }
}

impl InputParser {
    pub fn new() -> Self {
        Self {
            pending: Vec::new(),
            in_paste: false,
            paste_buf: Vec::new(),
            pending_esc_at: None,
            events: Vec::new(),
        }
    }

    pub fn feed_str(&mut self, s: &str) {
        self.feed_bytes(s.as_bytes());
    }

    pub fn feed_bytes(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        self.pending_esc_at = None;
        // Parse complete packets in place. Only a split packet needs buffering.
        if self.pending.is_empty() {
            let tail = self.parse(bytes);
            self.pending.extend_from_slice(tail);
        } else {
            let mut joined = std::mem::take(&mut self.pending);
            joined.extend_from_slice(bytes);
            let remaining = self.parse(&joined).len();
            joined.drain(..joined.len() - remaining);
            self.pending = joined;
        }
    }

    pub fn flush_escape_if_elapsed(&mut self, now: Instant) {
        if let Some(t) = self.pending_esc_at {
            if now.duration_since(t) >= Duration::from_millis(30) {
                self.pending.clear();
                self.pending_esc_at = None;
                self.events.push(InputEvent::Key(KeyEvent {
                    name: "escape".to_string(),
                    ctrl: false,
                    shift: false,
                    alt: false,
                    ch: String::new(),
                }));
            }
        }
    }

    pub fn drain_events(&mut self) -> Vec<InputEvent> {
        std::mem::take(&mut self.events)
    }

    fn parse<'a>(&mut self, mut buf: &'a [u8]) -> &'a [u8] {
        const PASTE_END: &[u8] = b"\x1b[201~";
        while !buf.is_empty() {
            if self.in_paste {
                if let Some(end) = buf.windows(PASTE_END.len()).position(|w| w == PASTE_END) {
                    self.paste_buf.extend_from_slice(&buf[..end]);
                    buf = &buf[end + PASTE_END.len()..];
                    self.in_paste = false;
                    let pasted = String::from_utf8(std::mem::take(&mut self.paste_buf))
                        .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned());
                    self.events.push(InputEvent::Paste(pasted));
                    continue;
                }
                // Keep enough bytes for a split terminator; decode only once at the end.
                let split = buf.len().saturating_sub(PASTE_END.len() - 1);
                self.paste_buf.extend_from_slice(&buf[..split]);
                return &buf[split..];
            }

            if buf[0] == b'\x1b' {
                if buf.len() == 1 {
                    self.pending_esc_at = Some(Instant::now());
                    break;
                }
                if buf == b"\x1bO" {
                    break;
                }

                // APC / Kitty graphics response: \x1b_ ... \x1b\\
                if buf.starts_with(b"\x1b_") {
                    if let Some(end) = buf[2..].windows(2).position(|w| w == b"\x1b\\") {
                        if let Some(rest) = buf[2..2 + end].strip_prefix(b"Gi=31;") {
                            self.events.push(InputEvent::Graphics(GraphicsReport {
                                kitty: Some(rest == b"OK"),
                                ..Default::default()
                            }));
                        }
                        buf = &buf[2 + end + 2..];
                        continue;
                    }
                    if buf.len() > 4096 {
                        return &[];
                    }
                    break;
                }

                if buf.starts_with(b"\x1b[200~") {
                    buf = &buf[6..];
                    self.in_paste = true;
                    continue;
                }

                // SGR 1006 Mouse: \x1b[<btn;x;yM or m
                if buf.starts_with(b"\x1b[<") {
                    if let Some((consumed, btn, x, y, is_press)) = parse_sgr_mouse(buf) {
                        buf = &buf[consumed..];
                        self.emit_sgr_mouse(btn, x - 1, y - 1, is_press);
                        continue;
                    }
                    if buf.len() < 24 && buf[3..].iter().all(|&b| b.is_ascii_digit() || b == b';') {
                        break;
                    }
                }

                // X10 is exactly three raw bytes, even when they resemble UTF-8.
                if buf.starts_with(b"\x1b[M") {
                    if buf.len() < 6 {
                        break;
                    }
                    let cb = i32::from(buf[3]) - 32;
                    let cx = i32::from(buf[4]) - 33;
                    let cy = i32::from(buf[5]) - 33;
                    buf = &buf[6..];
                    self.emit_sgr_mouse(cb, cx, cy, cb & 3 != 3);
                    continue;
                }

                // CSI sequences: \x1b[ <params> <final>
                if buf[1] == b'[' {
                    if let Some((consumed, params, final_ch)) = parse_csi(buf) {
                        self.emit_csi_key(params, final_ch);
                        buf = &buf[consumed..];
                        continue;
                    }
                    if buf.len() < 128
                        && buf[2..].iter().all(|&b| b.is_ascii_digit() || b == b';' || b == b'?')
                    {
                        break;
                    }
                }

                // SS3 sequences: \x1bO <char>
                if buf[1] == b'O' {
                    let code = buf[2] as char;
                    buf = &buf[3..];
                    let name = match code {
                        'A' => Some("up"),
                        'B' => Some("down"),
                        'C' => Some("right"),
                        'D' => Some("left"),
                        'H' => Some("home"),
                        'F' => Some("end"),
                        'P' => Some("f1"),
                        'Q' => Some("f2"),
                        'R' => Some("f3"),
                        'S' => Some("f4"),
                        _ => None,
                    };
                    if let Some(n) = name {
                        self.events.push(InputEvent::Key(KeyEvent {
                            name: n.to_string(),
                            ctrl: false,
                            shift: false,
                            alt: false,
                            ch: String::new(),
                        }));
                    }
                    continue;
                }
            }

            // Decode only the next text character, never a following mouse packet.
            let alt = buf[0] == b'\x1b';
            let text = &buf[usize::from(alt)..];
            let width = match text[0] {
                0xc2..=0xdf => 2,
                0xe0..=0xef => 3,
                0xf0..=0xf4 => 4,
                _ => 1,
            };
            let ch = match std::str::from_utf8(&text[..width.min(text.len())]) {
                Ok(s) => s.chars().next().unwrap(),
                Err(e) => match e.error_len() {
                    Some(len) => {
                        buf = &text[len..];
                        continue;
                    }
                    None => break,
                },
            };
            buf = &text[width..];
            if alt {
                self.events.push(InputEvent::Key(KeyEvent {
                    name: ch.to_lowercase().to_string(),
                    ctrl: false,
                    shift: false,
                    alt: true,
                    ch: ch.to_string(),
                }));
                continue;
            }
            let cp = ch as u32;
            if cp == 3 {
                self.events.push(InputEvent::Key(KeyEvent {
                    name: "c".to_string(),
                    ctrl: true,
                    shift: false,
                    alt: false,
                    ch: String::new(),
                }));
            } else if cp == 13 || cp == 10 {
                self.events.push(InputEvent::Key(KeyEvent {
                    name: "enter".to_string(),
                    ctrl: false,
                    shift: false,
                    alt: false,
                    ch: "\n".to_string(),
                }));
            } else if cp == 9 {
                self.events.push(InputEvent::Key(KeyEvent {
                    name: "tab".to_string(),
                    ctrl: false,
                    shift: false,
                    alt: false,
                    ch: "\t".to_string(),
                }));
            } else if cp == 127 || cp == 8 {
                self.events.push(InputEvent::Key(KeyEvent {
                    name: "backspace".to_string(),
                    ctrl: false,
                    shift: false,
                    alt: false,
                    ch: String::new(),
                }));
            } else if cp == 32 {
                self.events.push(InputEvent::Key(KeyEvent {
                    name: "space".to_string(),
                    ctrl: false,
                    shift: false,
                    alt: false,
                    ch: " ".to_string(),
                }));
            } else if (1..=26).contains(&cp) {
                let letter = ((cp as u8) + 96) as char;
                self.events.push(InputEvent::Key(KeyEvent {
                    name: letter.to_string(),
                    ctrl: true,
                    shift: false,
                    alt: false,
                    ch: String::new(),
                }));
            } else if cp >= 32 {
                let low = ch.to_lowercase().to_string();
                let is_shift = low != ch.to_string();
                self.events.push(InputEvent::Key(KeyEvent {
                    name: low,
                    ctrl: false,
                    shift: is_shift,
                    alt: false,
                    ch: ch.to_string(),
                }));
            }
        }
        buf
    }

    fn emit_sgr_mouse(&mut self, btn: i32, x: i32, y: i32, is_press: bool) {
        let shift = (btn & 4) != 0;
        let alt = (btn & 8) != 0;
        let ctrl = (btn & 16) != 0;
        let is_move = (btn & 32) != 0;
        let is_wheel = (btn & 64) != 0;
        let base_btn = (btn & 3) as i8;

        if is_wheel {
            self.events.push(InputEvent::Mouse(MouseEvent {
                kind: if base_btn == 0 {
                    MouseKind::WheelUp
                } else {
                    MouseKind::WheelDown
                },
                button: base_btn,
                x,
                y,
                shift,
                alt,
                ctrl,
            }));
            return;
        }
        if is_move {
            let dragging = base_btn != 3;
            self.events.push(InputEvent::Mouse(MouseEvent {
                kind: if dragging {
                    MouseKind::Drag
                } else {
                    MouseKind::Move
                },
                button: if dragging { base_btn } else { -1 },
                x,
                y,
                shift,
                alt,
                ctrl,
            }));
            return;
        }
        self.events.push(InputEvent::Mouse(MouseEvent {
            kind: if is_press {
                MouseKind::Down
            } else {
                MouseKind::Up
            },
            button: base_btn,
            x,
            y,
            shift,
            alt,
            ctrl,
        }));
    }

    fn emit_csi_key(&mut self, params: &str, final_ch: char) {
        // DA1 Sixel report: \x1b[?61;4;...c
        if final_ch == 'c' && params.starts_with('?') {
            let has_sixel = params[1..].split(';').skip(1).any(|p| p == "4");
            self.events.push(InputEvent::Graphics(GraphicsReport {
                sixel: Some(has_sixel),
                ..Default::default()
            }));
            return;
        }
        // Cell pixel dimensions: \x1b[6;<height>;<width>t
        if final_ch == 't' {
            let nums: Vec<u32> = params.split(';').filter_map(|s| s.parse().ok()).collect();
            if nums.len() == 3 && nums[0] == 6 {
                let (h, w) = (nums[1], nums[2]);
                if (4..=32).contains(&w) && (6..=64).contains(&h) {
                    self.events.push(InputEvent::Graphics(GraphicsReport {
                        width: Some(w),
                        height: Some(h),
                        ..Default::default()
                    }));
                }
            }
            return;
        }
        if final_ch == 'n' {
            if let Some(state) = params.strip_prefix("?999;") {
                // Only state 2 means definitely hidden. Unknown states are visible.
                self.events.push(InputEvent::Visible(state != "2"));
                return;
            }
        }
        if params.is_empty() && (final_ch == 'I' || final_ch == 'O') {
            self.events.push(InputEvent::Focus(final_ch == 'I'));
            return;
        }

        let parts: Vec<i32> = if params.is_empty() {
            Vec::new()
        } else {
            params
                .split(';')
                .map(|s| s.parse::<i32>().unwrap_or(0))
                .collect()
        };
        let mod_bits = if parts.len() >= 2 { parts[1] - 1 } else { 0 };
        let shift = (mod_bits & 1) != 0;
        let alt = (mod_bits & 2) != 0;
        let ctrl = (mod_bits & 4) != 0;

        // CSI u / Kitty keyboard protocol: \x1b[<cp>;<mod>u
        if final_ch == 'u' && !parts.is_empty() {
            self.emit_codepoint_key(parts[0] as u32, ctrl, shift, alt);
            return;
        }

        // XTerm modifyOtherKeys: \x1b[27;<mod>;<cp>~
        if final_ch == '~' && parts.len() == 3 && parts[0] == 27 {
            let m2 = parts[1] - 1;
            self.emit_codepoint_key(
                parts[2] as u32,
                (m2 & 4) != 0,
                (m2 & 1) != 0,
                (m2 & 2) != 0,
            );
            return;
        }

        if final_ch == 'Z' {
            self.events.push(InputEvent::Key(KeyEvent {
                name: "tab".to_string(),
                ctrl: false,
                shift: true,
                alt: false,
                ch: String::new(),
            }));
            return;
        }

        let alpha_name = match final_ch {
            'A' => Some("up"),
            'B' => Some("down"),
            'C' => Some("right"),
            'D' => Some("left"),
            'H' => Some("home"),
            'F' => Some("end"),
            'P' => Some("f1"),
            'Q' => Some("f2"),
            'R' => Some("f3"),
            'S' => Some("f4"),
            _ => None,
        };
        if let Some(name) = alpha_name {
            self.events.push(InputEvent::Key(KeyEvent {
                name: name.to_string(),
                ctrl,
                shift,
                alt,
                ch: String::new(),
            }));
            return;
        }

        if final_ch == '~' && !parts.is_empty() {
            let tilde_name = match parts[0] {
                1 | 7 => Some("home"),
                2 => Some("insert"),
                3 => Some("delete"),
                4 | 8 => Some("end"),
                5 => Some("pageup"),
                6 => Some("pagedown"),
                15 => Some("f5"),
                17 => Some("f6"),
                18 => Some("f7"),
                19 => Some("f8"),
                20 => Some("f9"),
                21 => Some("f10"),
                23 => Some("f11"),
                24 => Some("f12"),
                _ => None,
            };
            if let Some(name) = tilde_name {
                self.events.push(InputEvent::Key(KeyEvent {
                    name: name.to_string(),
                    ctrl,
                    shift,
                    alt,
                    ch: String::new(),
                }));
            }
        }
    }

    fn emit_codepoint_key(&mut self, cp: u32, ctrl: bool, shift: bool, alt: bool) {
        match cp {
            27 => self.events.push(InputEvent::Key(KeyEvent {
                name: "escape".to_string(),
                ctrl,
                shift,
                alt,
                ch: String::new(),
            })),
            13 => self.events.push(InputEvent::Key(KeyEvent {
                name: "enter".to_string(),
                ctrl,
                shift,
                alt,
                ch: "\n".to_string(),
            })),
            9 => self.events.push(InputEvent::Key(KeyEvent {
                name: "tab".to_string(),
                ctrl,
                shift,
                alt,
                ch: "\t".to_string(),
            })),
            127 | 8 => self.events.push(InputEvent::Key(KeyEvent {
                name: "backspace".to_string(),
                ctrl,
                shift,
                alt,
                ch: String::new(),
            })),
            32 => self.events.push(InputEvent::Key(KeyEvent {
                name: "space".to_string(),
                ctrl,
                shift,
                alt,
                ch: " ".to_string(),
            })),
            _ => {
                if let Some(c) = char::from_u32(cp) {
                    if cp >= 32 {
                        let low = c.to_lowercase().to_string();
                        let is_shift = shift || low != c.to_string();
                        self.events.push(InputEvent::Key(KeyEvent {
                            name: low,
                            ctrl,
                            shift: is_shift,
                            alt,
                            ch: if ctrl || alt {
                                String::new()
                            } else {
                                c.to_string()
                            },
                        }));
                    }
                }
            }
        }
    }
}

fn parse_sgr_mouse(bytes: &[u8]) -> Option<(usize, i32, i32, i32, bool)> {
    if bytes.len() < 8 || &bytes[..3] != b"\x1b[<" {
        return None;
    }
    let mut i = 3;
    let mut nums = [0i32; 3];
    for slot in 0..3 {
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == start {
            return None;
        }
        nums[slot] = std::str::from_utf8(&bytes[start..i]).ok()?.parse().ok()?;
        if slot < 2 {
            if bytes.get(i) != Some(&b';') {
                return None;
            }
            i += 1;
        }
    }
    let final_b = *bytes.get(i)?;
    if final_b != b'M' && final_b != b'm' {
        return None;
    }
    Some((i + 1, nums[0], nums[1], nums[2], final_b == b'M'))
}

fn parse_csi(bytes: &[u8]) -> Option<(usize, &str, char)> {
    if bytes.len() < 3 || &bytes[..2] != b"\x1b[" {
        return None;
    }
    let mut i = 2;
    while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b';' || bytes[i] == b'?') {
        i += 1;
    }
    let f = *bytes.get(i)? as char;
    if f.is_ascii_alphabetic() || f == '~' {
        Some((i + 1, std::str::from_utf8(&bytes[2..i]).ok()?, f))
    } else {
        None
    }
}

pub enum RawMessage {
    Bytes(Vec<u8>, f64),
    Resize(usize, usize),
    OutputReady(String),
    Closed,
}

/// Manages raw TTY mode (Windows VT input + Unix termios), alternate screen, mouse tracking,
/// and spawns the background stdin reader + resize detector.
pub struct TerminalGuard {
    active: bool,
    stop_flag: Arc<AtomicBool>,
    #[cfg(windows)]
    console: Option<ConsoleModes>,
}

#[cfg(windows)]
struct ConsoleModes {
    input: u32,
    output: u32,
    code_page: u32,
}

#[cfg(windows)]
impl ConsoleModes {
    fn enter() -> io::Result<Self> {
        use windows_sys::Win32::System::Console::*;
        unsafe {
            let h_in = GetStdHandle(STD_INPUT_HANDLE);
            let h_out = GetStdHandle(STD_OUTPUT_HANDLE);
            let mut input = 0;
            let mut output = 0;
            let code_page = GetConsoleCP();
            if code_page == 0
                || GetConsoleMode(h_in, &mut input) == 0
                || GetConsoleMode(h_out, &mut output) == 0
            {
                return Err(io::Error::last_os_error());
            }
            // Snapshot before any changes. Crossterm's Windows raw mode would
            // change the input flags before we can save them for exact rollback.
            let saved = Self { input, output, code_page };
            let raw = (input & !(ENABLE_LINE_INPUT | ENABLE_ECHO_INPUT
                | ENABLE_PROCESSED_INPUT | ENABLE_QUICK_EDIT_MODE))
                | ENABLE_VIRTUAL_TERMINAL_INPUT | ENABLE_EXTENDED_FLAGS;
            let vt = output | ENABLE_PROCESSED_OUTPUT | ENABLE_VIRTUAL_TERMINAL_PROCESSING
                | DISABLE_NEWLINE_AUTO_RETURN;
            // ReadFile uses the console input code page, not Rust's UTF-8 default.
            if SetConsoleMode(h_in, raw) == 0
                || SetConsoleMode(h_out, vt) == 0
                || (code_page != 65001 && SetConsoleCP(65001) == 0)
            {
                return Err(io::Error::last_os_error());
            }
            Ok(saved)
        }
    }
}

#[cfg(windows)]
impl Drop for ConsoleModes {
    fn drop(&mut self) {
        use windows_sys::Win32::System::Console::*;
        unsafe {
            SetConsoleMode(GetStdHandle(STD_INPUT_HANDLE), self.input);
            SetConsoleMode(GetStdHandle(STD_OUTPUT_HANDLE), self.output);
            if self.code_page != 65001 {
                SetConsoleCP(self.code_page);
            }
        }
    }
}

impl TerminalGuard {
    pub fn enter() -> io::Result<(Self, Receiver<RawMessage>, Sender<RawMessage>)> {
        let mut stdout = io::stdout();
        if !io::stdin().is_terminal() || !stdout.is_terminal() {
            return Err(io::Error::new(io::ErrorKind::NotConnected, "interactive terminal required"));
        }
        #[cfg(not(windows))]
        crossterm::terminal::enable_raw_mode()?;
        // Arm cleanup before writing even the first escape sequence: write_all
        // can fail after the terminal has already switched screens.
        let guard = Self {
            active: true,
            stop_flag: Arc::new(AtomicBool::new(false)),
            #[cfg(windows)]
            console: Some(ConsoleModes::enter()?),
        };
        stdout.write_all(ENTER_SEQ.as_bytes())?;
        // Always probe Kitty, DA1 (Sixel), and cell pixel size at startup regardless
        // of the selected display mode so Full availability is always known accurately.
        stdout.write_all(KITTY_QUERY.as_bytes())?;
        stdout.write_all(b"\x1b[c\x1b[16t")?;
        stdout.flush()?;

        let (tx, rx) = mpsc::channel();
        // Start the blocking reader last so no later setup error leaves it behind.
        spawn_resize_watcher(tx.clone(), Arc::clone(&guard.stop_flag))?;
        spawn_stdin_reader(tx.clone(), Arc::clone(&guard.stop_flag))?;
        Ok((guard, rx, tx))
    }

    pub fn terminal_size() -> (usize, usize) {
        crossterm::terminal::size()
            .map(|(c, r)| (c as usize, r as usize))
            .unwrap_or((120, 36))
    }

    pub fn leave(&mut self) {
        if !self.active {
            return;
        }
        self.active = false;
        self.stop_flag.store(true, Ordering::Relaxed);
        let mut stdout = io::stdout();
        let _ = stdout.write_all(EXIT_SEQ.as_bytes());
        let _ = stdout.flush();
        #[cfg(windows)]
        drop(self.console.take());
        #[cfg(not(windows))]
        let _ = crossterm::terminal::disable_raw_mode();
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        self.leave();
    }
}

fn spawn_stdin_reader(tx: Sender<RawMessage>, stop: Arc<AtomicBool>) -> io::Result<()> {
    thread::Builder::new()
        .name("tty-stdin".to_string())
        .spawn(move || {
            #[cfg(windows)]
            {
                use windows_sys::Win32::Storage::FileSystem::ReadFile;
                use windows_sys::Win32::System::Console::{GetStdHandle, STD_INPUT_HANDLE};
                // On a busy core the renderer can delay a read until separate
                // key repeats get the same timestamp and hit the click limit.
                super::prioritize_terminal_io();
                let h_in = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
                let mut buf = [0u8; 4096];
                while !stop.load(Ordering::Relaxed) {
                    let mut read_n = 0u32;
                    let ok = unsafe {
                        ReadFile(
                            h_in,
                            buf.as_mut_ptr(),
                            buf.len() as u32,
                            &mut read_n,
                            std::ptr::null_mut(),
                        )
                    };
                    if ok == 0 || read_n == 0 {
                        let _ = tx.send(RawMessage::Closed);
                        break;
                    }
                    let received = cookie_engine::state::now_ms();
                    if tx
                        .send(RawMessage::Bytes(buf[..read_n as usize].to_vec(), received))
                        .is_err()
                    {
                        break;
                    }
                }
            }
            #[cfg(not(windows))]
            {
                use std::io::Read;
                let mut stdin = io::stdin();
                let mut buf = [0u8; 4096];
                while !stop.load(Ordering::Relaxed) {
                    match stdin.read(&mut buf) {
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                        Ok(0) | Err(_) => {
                            let _ = tx.send(RawMessage::Closed);
                            break;
                        }
                        Ok(n) => {
                            if tx.send(RawMessage::Bytes(buf[..n].to_vec(), cookie_engine::state::now_ms())).is_err() {
                                break;
                            }
                        }
                    }
                }
            }
        })
        .map(|_| ())
}

fn publish_size(
    tx: &Sender<RawMessage>,
    last: &mut Option<(u16, u16)>,
    size: (u16, u16),
) -> Result<(), mpsc::SendError<RawMessage>> {
    if *last != Some(size) {
        tx.send(RawMessage::Resize(size.0.into(), size.1.into()))?;
        *last = Some(size);
    }
    Ok(())
}

fn spawn_resize_watcher(tx: Sender<RawMessage>, stop: Arc<AtomicBool>) -> io::Result<()> {
    thread::Builder::new()
        .name("tty-resize".to_string())
        .spawn(move || {
            // App creation can take time: publish the first observed size too.
            let mut last = None;
            while !stop.load(Ordering::Relaxed) {
                if let Ok(size) = crossterm::terminal::size() {
                    if publish_size(&tx, &mut last, size).is_err() {
                        break;
                    }
                }
                thread::sleep(Duration::from_millis(80));
            }
        })
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn x10_coordinates_are_bytes_even_across_reads() {
        let mut parser = InputParser::new();
        for byte in b"\x1b[M \x80!\x1b[M \xc3\xa9q" {
            parser.feed_bytes(std::slice::from_ref(byte));
        }
        assert!(matches!(parser.events.as_slice(), [
            InputEvent::Mouse(MouseEvent { kind: MouseKind::Down, x: 95, y: 0, .. }),
            InputEvent::Mouse(MouseEvent { x: 162, y: 136, .. }),
            InputEvent::Key(k),
        ] if k.ch == "q"));
    }

    #[test]
    fn escape_timer_only_applies_to_a_lone_escape() {
        let mut parser = InputParser::new();
        parser.feed_str("\x1b");
        parser.feed_bytes(&[0xc3]);
        parser.flush_escape_if_elapsed(Instant::now() + Duration::from_secs(1));
        parser.feed_bytes(&[0xa9, 0x1b]);
        parser.flush_escape_if_elapsed(Instant::now() + Duration::from_secs(1));
        assert!(matches!(parser.events.as_slice(), [InputEvent::Key(a), InputEvent::Key(b)]
            if a.alt && a.ch == "é" && !b.alt && b.name == "escape"));
    }

    #[test]
    fn fragmented_paste_keeps_unicode_and_escape_sequences_literal() {
        let mut parser = InputParser::new();
        for byte in "\x1b[200~雪\x1b[M abcafé\x1b[201~z".bytes() {
            parser.feed_bytes(&[byte]);
        }
        assert!(matches!(parser.events.as_slice(), [InputEvent::Paste(s), InputEvent::Key(k)]
            if s == "雪\x1b[M abcafé" && k.ch == "z"));
    }

    #[test]
    fn fragmented_visibility_reports_are_independent_of_focus() {
        let mut parser = InputParser::new();
        for b in b"\x1b[O\x1b[?999;2n\x1b[?999;1n\x1b[?999;9n\x1b[I" {
            parser.feed_bytes(std::slice::from_ref(b));
        }
        assert_eq!(parser.events, [
            InputEvent::Focus(false), InputEvent::Visible(false),
            InputEvent::Visible(true), InputEvent::Visible(true), InputEvent::Focus(true),
        ]);
    }

    #[test]
    fn fragmented_graphics_replies_and_sgr_stay_separate() {
        let mut parser = InputParser::new();
        for byte in b"\x1b_Gi=31;OK\x1b\\\x1b[?61;4c\x1b[6;18;9t\x1b[<0;97;12M" {
            parser.feed_bytes(std::slice::from_ref(byte));
        }
        assert!(matches!(parser.events.as_slice(), [
            InputEvent::Graphics(GraphicsReport { kitty: Some(true), .. }),
            InputEvent::Graphics(GraphicsReport { sixel: Some(true), .. }),
            InputEvent::Graphics(GraphicsReport { width: Some(9), height: Some(18), .. }),
            InputEvent::Mouse(MouseEvent { x: 96, y: 11, .. }),
        ]));
    }

    #[test]
    fn watcher_reports_initial_size_shrink_and_restoration() {
        let (tx, rx) = mpsc::channel();
        let mut last = None;
        for size in [(80, 25), (80, 25), (12, 6), (80, 25)] {
            publish_size(&tx, &mut last, size).unwrap();
        }
        assert!(matches!(rx.try_recv(), Ok(RawMessage::Resize(80, 25))));
        assert!(matches!(rx.try_recv(), Ok(RawMessage::Resize(12, 6))));
        assert!(matches!(rx.try_recv(), Ok(RawMessage::Resize(80, 25))));
        assert!(rx.try_recv().is_err());
    }
}
