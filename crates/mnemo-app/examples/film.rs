//! Draws an 8-bit explainer video without a window, an AI or a voice.
//!
//! ```text
//! cargo run -p mnemo-app --example film -- <out_dir> [film file]
//! ```
//!
//! Writes `film.mp4` (needs ffmpeg) and `frames.png`, 12 moments of it on one sheet. The
//! film file holds what goes in a reply's ```` ```video ```` block; without one, the sample.

use mnemo_app::{eightbit, mascot, video_jobs};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().expect("an output folder"));
    std::fs::create_dir_all(&dir).unwrap();
    let text = args.next().map_or(eightbit::SAMPLE.to_string(), |f| {
        std::fs::read_to_string(f).unwrap()
    });
    let board = mnemo_core::video::parse_block(&text).expect("a film");
    let film = board.film.clone().expect("a film, not a storyboard");
    let reel = eightbit::Reel::new(&board.title, &film, |_| None, |_| {}).expect("scenes");
    let (cols, rows, k) = (3, 4, 2);
    let (w, h) = (eightbit::W * k, eightbit::H * k);
    let mut sheet = vec![255u8; (w * cols * h * rows * 4) as usize];
    for i in 0..cols * rows {
        let t = reel.seconds() * (i as f32 + 0.6) / (cols * rows) as f32;
        let f = reel.frame(t);
        for y in 0..h {
            for x in 0..w {
                let at = (((i / cols) * h + y) * w * cols + (i % cols) * w + x) * 4;
                let at = at as usize;
                sheet[at..at + 3].copy_from_slice(&f.at(x / k, y / k));
            }
        }
    }
    let png = mascot::encode_png((w * cols) as u32, (h * rows) as u32, &sheet);
    std::fs::write(dir.join("frames.png"), png).unwrap();
    println!("{:.1} s, {} frames", reel.seconds(), reel.frames());
    if let Some(ffmpeg) = video_jobs::ffmpeg() {
        let out = dir.join("film.mp4");
        let go = AtomicBool::new(false);
        video_jobs::film(&ffmpeg, &board, &out, None, &go, &mut |_| {}).unwrap();
        println!("{}", out.display());
    }
}
