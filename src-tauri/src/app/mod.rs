//! Application layer: the use cases of the copilot. It talks to the outside
//! world only through the traits in `ports`, so it knows nothing about Tauri,
//! Soniox, Claude or the OS audio APIs.

mod copilot;
pub mod ports;

pub use copilot::{Copilot, Deps};
