pub mod font;
pub mod input;
pub mod output;
pub mod richtext;
pub mod screen;
pub mod sprites;
pub mod text;
pub mod visibility;

#[cfg(windows)]
fn prioritize_terminal_io() {
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL,
    };
    // Best effort: the host may disallow scheduling changes.
    // SAFETY: the pseudo-handle always refers to this calling thread.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL) };
}
