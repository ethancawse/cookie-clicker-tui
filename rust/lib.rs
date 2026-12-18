//! CPU terminal renderer. No console, JavaScript runtime or GPU is required to
//! compose pixels or produce a synchronized frame for a terminal writer.
mod composite;
mod sixel;
mod terminal;

pub use composite::{Blit, Surface};
pub use terminal::{Frame, Graphics, Terminal};
