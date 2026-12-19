//! One frame can be on the wire while the game draws the next. Deltas must
//! arrive in order: never drop one and never queue a backlog of stale frames.
use std::io::{self, Write};
use std::sync::mpsc::{self, Sender, SyncSender};
use super::input::RawMessage;
use std::thread::{self, JoinHandle};

const BULK: usize = 32 * 1024;

// On Windows the system processor count can include CPUs this process
// cannot run on. A zero affinity mask is possible across processor groups.
fn cpu_budget() -> usize {
    let available = thread::available_parallelism().map_or(1, usize::from);
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessAffinityMask};
        let (mut process, mut system) = (0, 0);
        // SAFETY: both output masks are live and the handle is for this process.
        let ok = unsafe { GetProcessAffinityMask(GetCurrentProcess(), &mut process, &mut system) };
        if ok != 0 && process != 0 {
            return available.min(process.count_ones() as usize);
        }
    }
    available
}

fn workers_for(available: usize) -> usize {
    std::env::var("RAYON_NUM_THREADS").ok()
        .and_then(|n| n.parse::<std::num::NonZeroUsize>().ok())
        .map_or(available.min(6), usize::from)
}

pub(crate) fn render_workers() -> usize {
    workers_for(cpu_budget())
}

struct Pipe {
    send: SyncSender<(String, bool)>,
    worker: JoinHandle<io::Result<()>>,
}

#[derive(Default)]
pub struct FrameWriter {
    pipe: Option<Pipe>,
}

impl FrameWriter {
    /// A queued frame consumes the buffer until OutputReady. While waiting
    /// the main loop can still receive input and run the simulation.
    pub fn present(&mut self, frame: &mut Option<String>, probe: bool, events: &Sender<RawMessage>) -> io::Result<()> {
        if self.pipe.is_none() {
            // Text-only sessions don't need a worker or a second buffer.
            let text = frame.as_ref().unwrap();
            if text.len() < BULK {
                return write_frame(text, probe, &mut Vec::new());
            }
            let (send, jobs) = mpsc::sync_channel::<(String, bool)>(1);
            let events = events.clone();
            let worker = thread::Builder::new().name("tty-output".into()).spawn(move || {
                // If rendering can occupy every CPU, let the bounded writer
                // drain before the next render, at the reader's priority.
                #[cfg(windows)]
                {
                    let available = cpu_budget();
                    if workers_for(available) >= available {
                        super::prioritize_terminal_io();
                    }
                }
                let mut wide = Vec::new();
                let mut spare = String::new();
                while let Ok((next, probe)) = jobs.recv() {
                    // Taking the queued job frees exactly one slot.
                    let _ = events.send(RawMessage::OutputReady(spare));
                    write_frame(&next, probe, &mut wide)?;
                    spare = next;
                }
                Ok(())
            })?;
            self.pipe = Some(Pipe { send, worker });
        }
        let pipe = self.pipe.as_ref().unwrap();
        pipe.send.send((frame.take().unwrap(), probe)).map_err(|_| io::ErrorKind::BrokenPipe)?;
        Ok(())
    }

    pub fn failed(&self) -> bool {
        self.pipe.as_ref().is_some_and(|pipe| pipe.worker.is_finished())
    }
}

impl Drop for FrameWriter {
    fn drop(&mut self) {
        // Finish the last write before Kitty cleanup and alternate-screen exit.
        if let Some(pipe) = self.pipe.take() {
            drop(pipe.send);
            let _ = pipe.worker.join();
        }
    }
}

fn write_frame(frame: &str, probe: bool, _wide: &mut Vec<u16>) -> io::Result<()> {
    let mut out = io::stdout().lock();
    if probe {
        out.write_all(b"\x1b[16t")?;
    }
    #[cfg(windows)]
    if frame.len() >= BULK {
        out.flush()?;
        return write_console(frame, _wide);
    }
    out.write_all(frame.as_bytes())?;
    out.flush()
}

// TerminalGuard has already verified that stdout is a VT console. Bypass
// std's small UTF-8 conversions for multi-megabyte graphics packets without
// changing the console code page or assuming all text is ASCII.
#[cfg(windows)]
fn write_console(mut frame: &str, wide: &mut Vec<u16>) -> io::Result<()> {
    use windows_sys::Win32::System::Console::{GetStdHandle, WriteConsoleW, STD_OUTPUT_HANDLE};
    let handle = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    while !frame.is_empty() {
        let n = frame.floor_char_boundary(64 * 1024);
        let chunk = &frame[..n];
        wide.clear();
        if chunk.is_ascii() {
            wide.extend(chunk.as_bytes().iter().map(|&b| u16::from(b)));
        } else {
            wide.extend(chunk.encode_utf16());
        }
        let mut rest = wide.as_slice();
        while !rest.is_empty() {
            let mut written = 0;
            // SAFETY: rest is live for this synchronous call and at most 64K units.
            let ok = unsafe {
                WriteConsoleW(handle, rest.as_ptr(), rest.len() as u32, &mut written, std::ptr::null())
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            if written == 0 {
                return Err(io::ErrorKind::WriteZero.into());
            }
            rest = &rest[written as usize..];
        }
        frame = &frame[n..];
    }
    Ok(())
}
