//! Presentation hints only. Neither keyboard focus nor a covered corner means
//! the whole game is hidden. Unknown visibility must keep the display live.
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Visibility {
    reported: Option<bool>,
    check_at: Option<Instant>,
    tab_hidden: bool,
    pointer_in_view: bool,
    window_hidden: bool,
}

impl Visibility {
    pub fn report(&mut self, visible: bool) {
        self.reported = Some(visible);
    }

    pub fn focus(&mut self, focused: bool, now: Instant) {
        self.tab_hidden = false;
        self.pointer_in_view = false;
        self.window_hidden = false;
        // On Alt+Tab, the foreground HWND may still be changing when the
        // console sends focus-out. Don't classify that as a tab switch.
        self.check_at = (!focused && cfg!(windows)).then_some(now + Duration::from_millis(150));
    }

    pub fn pointer_activity(&mut self) {
        // An inactive split pane can still receive hover reports. That's
        // stronger evidence than the Windows Terminal tab heuristic.
        if self.tab_hidden || self.check_at.is_some() {
            self.pointer_in_view = true;
            self.tab_hidden = false;
            self.window_hidden = false;
            self.check_at = Some(Instant::now() + Duration::from_millis(150));
        }
    }

    pub fn visible(&mut self, now: Instant) -> bool {
        #[cfg(not(windows))]
        let _ = now;
        if let Some(visible) = self.reported {
            return visible;
        }
        #[cfg(windows)]
        if self.check_at.is_some_and(|due| now >= due) {
            self.observe(windows::observe(), now);
        }
        !self.window_hidden && !self.tab_hidden
    }

    fn observe(&mut self, state: Host, now: Instant) {
        let state = if self.pointer_in_view && state == Host::OtherTab { Host::Exposed } else { state };
        self.window_hidden = state == Host::Covered;
        self.tab_hidden = state == Host::OtherTab;
        // A tab becomes active via focus-in or direct input. A covering
        // window can move away without sending either event.
        self.check_at = match state {
            Host::Covered | Host::Exposed => Some(now + Duration::from_millis(150)),
            Host::OtherTab | Host::Unknown => None,
        };
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Host {
    Unknown,
    Exposed,
    Covered,
    OtherTab,
}

#[cfg(windows)]
mod windows {
    use super::Host;
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
    use windows_sys::Win32::System::Console::GetConsoleWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongW, IsIconic, IsWindowVisible,
        GWL_EXSTYLE, GW_OWNER, WS_EX_LAYERED, WS_EX_TRANSPARENT,
    };

    fn bounds(hwnd: HWND) -> Option<RECT> {
        let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: DWM writes one RECT to the supplied buffer; a stale handle
        // simply fails the query. Unlike GetWindowRect this excludes shadows.
        let hr = unsafe {
            DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                std::ptr::addr_of_mut!(rect).cast(), std::mem::size_of::<RECT>() as u32)
        };
        (hr >= 0 && rect.right > rect.left && rect.bottom > rect.top).then_some(rect)
    }

    fn covers(front: RECT, back: RECT) -> bool {
        front.left <= back.left && front.top <= back.top
            && front.right >= back.right && front.bottom >= back.bottom
    }

    pub(super) fn observe() -> Host {
        // SAFETY: read-only queries of borrowed HWNDs. GetConsoleWindow in
        // ConPTY is a hidden proxy, not the window whose bounds we need.
        unsafe {
            let console = GetConsoleWindow();
            if console.is_null() { return Host::Unknown; }
            let owner = GetWindow(console, GW_OWNER);
            let window = if owner.is_null() { console } else { owner };
            let mut class = [0u16; 64];
            let n = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32) as usize;
            let wt = class[..n].iter().copied().eq("CASCADIA_HOSTING_WINDOW_CLASS".encode_utf16());
            if !wt && !class[..n].iter().copied().eq("ConsoleWindowClass".encode_utf16()) {
                return Host::Unknown;
            }
            if IsIconic(window) != 0 || IsWindowVisible(window) == 0 { return Host::Covered; }
            let front = GetForegroundWindow();
            if wt && front == window {
                // The terminal is still active but this session lost focus.
                return Host::OtherTab;
            }
            if !front.is_null() && front != window && IsIconic(front) == 0 && IsWindowVisible(front) != 0
                && GetWindowLongW(front, GWL_EXSTYLE) as u32 & (WS_EX_LAYERED | WS_EX_TRANSPARENT) == 0
            {
                if let (Some(a), Some(b)) = (bounds(front), bounds(window)) {
                    if covers(a, b) { return Host::Covered; }
                }
            }
        }
        Host::Exposed
    }

    #[test]
    fn only_full_coverage_hides_a_window() {
        let game = RECT { left: -700, top: 40, right: 0, bottom: 780 };
        assert!(covers(game, game));
        assert!(covers(RECT { top: 0, ..game }, game));
        assert!(!covers(RECT { left: -699, ..game }, game));
        assert!(!covers(RECT { top: 41, ..game }, game));
        assert!(!covers(RECT { left: 0, right: 800, ..game }, game));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_loss_alone_never_hides_and_reports_take_priority() {
        let now = Instant::now();
        let mut v = Visibility::default();
        v.focus(false, now);
        assert!(v.visible(now));
        v.observe(Host::Exposed, now);
        assert!(v.visible(now));
        v.observe(Host::Covered, now);
        assert!(!v.visible(now));
        v.observe(Host::Exposed, now);
        assert!(v.visible(now));
        v.observe(Host::OtherTab, now);
        assert!(!v.visible(now + Duration::from_secs(2)));
        v.pointer_activity();
        v.observe(Host::OtherTab, now);
        assert!(v.visible(now));
        v.focus(false, now);
        v.observe(Host::OtherTab, now);
        v.focus(true, now);
        assert!(v.visible(now));
        v.report(false);
        v.focus(true, now);
        assert!(!v.visible(now));
        v.report(true);
        assert!(v.visible(now));
    }
}
