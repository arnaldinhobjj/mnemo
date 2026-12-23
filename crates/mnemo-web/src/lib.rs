//! Mnemo in a web browser: the same teaching code as the Mac app, compiled to WebAssembly
//! and driven by the page in `web/`.
//!
//! - [`engine`]: lessons, checks, reviews, cards and the memory palace. The page calls it by
//!   name with JSON ([`api`]) and does the networking and the saving itself: the engine
//!   hands back the request to send, reads the reply as it arrives, and lists what changed.
//! - [`view`]: what the page shows, as JSON.
//! - [`three`]: 3D models and the palace as plain arrays for Three.js.
//! - `bindings` (in a browser only): the classes JavaScript sees, and scenes drawn on a
//!   canvas.
//!
//! The learner's Claude key never comes in here: the page adds it to the request.

pub mod api;
pub mod engine;
pub mod look;
pub mod three;
pub mod view;

#[cfg(target_arch = "wasm32")]
mod bindings;
