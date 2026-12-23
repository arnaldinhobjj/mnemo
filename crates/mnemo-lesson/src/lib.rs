//! The parts of a Mnemo lesson that need no window: what the tutor is told, reading its
//! replies, drawing its scenes and animations as plain shapes, and running a review. The Mac
//! app (`mnemo-app`) and the web app (`mnemo-web`) both stand on these, so they teach alike.

pub mod animations;
pub mod interruption;
pub mod marks;
pub mod pixel;
pub mod reply;
pub mod review;
pub mod scenes;
pub mod stroke;
pub mod tutor;

/// The colour every picture is made of.
pub use iced_core::Color;
