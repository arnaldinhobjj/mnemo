//! Mnemo desktop app: renderer, 3D viewer widget and UI.

pub mod animations;
pub mod eightbit;
pub mod engine_sound;
pub mod marking;
pub mod mascot;
pub mod model_view;
pub mod narration;
pub mod notify;
pub mod pixel;
pub mod recap_play;
pub mod renderer;
pub mod research;
pub mod scenes;
pub mod sketch;
pub mod stroke;
pub mod talk;
pub mod team;
pub mod verify;
pub mod video_jobs;
pub mod video_player;
pub mod viewer;
pub mod voice;

/// The face for words drawn inside pictures: the app's reading face (`ui::BODY`).
pub const LABELS: iced::Font = iced::Font::with_name("Atkinson Hyperlegible Next");
