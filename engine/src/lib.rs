//! Pure-Rust standalone Cookie Clicker v2.053 engine (zero external crate dependencies, zero JS runtime).

pub mod ascend;
pub mod buffs;
pub mod data;
pub mod format;
pub mod gains;
pub mod loc;
pub mod logic;
pub mod lumps;
pub mod minigames;
pub mod prng;
pub mod save;
pub mod shimmers;
pub mod specials;
pub mod state;
pub mod tooltips;
pub mod wrinklers;

pub use state::GameState;
