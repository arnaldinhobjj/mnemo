//! Headless check of Mnemo's character: a contact sheet of every mood over time, without a
//! window or a GPU.
//!
//! Usage: cargo run -p mnemo-app --example mascot_frames -- <out_dir> [cell] [icon]
//!
//! Writes `mascot_night.png` (with the rim) and `mascot_paper.png` (without), one row a mood
//! in the order of `Mood::ALL`, twelve moments 0.3 seconds apart, then the picture
//! used when motion is off. `cell` is the pixels a cell (3, the default, is a widget 78 to
//! 103 px tall). With `icon`, also writes the 512 px app icon.

use mnemo_app::mascot::{color, encode_png, sprite, still, to_rgba, Mood, Sprite, COLS, ROWS};

const MOMENTS: usize = 12;
const NIGHT: [u8; 3] = [0x1E, 0x21, 0x50];
const PAPER: [u8; 3] = [0xF6, 0xF7, 0xFC];

struct Sheet {
    w: u32,
    h: u32,
    px: Vec<u8>,
}

impl Sheet {
    fn new(w: u32, h: u32, [r, g, b]: [u8; 3]) -> Self {
        let px = [r, g, b, 255].repeat((w * h) as usize);
        Sheet { w, h, px }
    }
    fn paste(&mut self, s: &Sprite, cell: u32, rim: bool, x: u32, y: u32) {
        let (w, _, px) = to_rgba(s, cell, rim);
        for (i, p) in px.chunks(4).enumerate().filter(|(_, p)| p[3] > 0) {
            let (c, r) = (x + i as u32 % w, y + i as u32 / w);
            let at = ((r * self.w + c) * 4) as usize;
            self.px[at..at + 4].copy_from_slice(p);
        }
    }
    fn save(&self, path: &str) {
        std::fs::write(path, encode_png(self.w, self.h, &self.px)).unwrap();
        println!("{path}");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = args.first().cloned().unwrap_or_else(|| ".".into());
    let cell: u32 = args.get(1).and_then(|c| c.parse().ok()).unwrap_or(3);
    std::fs::create_dir_all(&out).unwrap();

    let (w, h) = (COLS as u32 * cell, ROWS as u32 * cell);
    for (name, back, rim) in [("night", NIGHT, true), ("paper", PAPER, false)] {
        let mut sheet = Sheet::new(w * (MOMENTS as u32 + 1), h * Mood::ALL.len() as u32, back);
        for (row, mood) in Mood::ALL.into_iter().enumerate() {
            for k in 0..MOMENTS {
                // A made-up voice, from silent to loud.
                let level = [0.0, 0.2, 0.5, 1.0, 0.6, 0.1][k % 6];
                let s = sprite(mood, k as f32 * 0.3, level);
                sheet.paste(&s, cell, rim, k as u32 * w, row as u32 * h);
            }
            sheet.paste(&still(mood), cell, rim, MOMENTS as u32 * w, row as u32 * h);
        }
        sheet.save(&format!("{out}/mascot_{name}.png"));
    }
    if args.iter().any(|a| a == "icon") {
        icon().save(&format!("{out}/icon_512.png"));
    }
}

/// The head alone on the night board, 512 px square.
fn icon() -> Sheet {
    const SIDE: i32 = 512;
    // The head is 16 cells wide and 14 high, from cell (6, 4) of the grid.
    const HEAD: (i32, i32) = (16, 14);
    const CELL: i32 = 24;
    let corner = ((SIDE - HEAD.0 * CELL) / 2, (SIDE - HEAD.1 * CELL) / 2);
    let head = still(Mood::Idle);
    let at = |x: i32, y: i32| {
        let (c, r) = (
            (x - corner.0).div_euclid(CELL),
            (y - corner.1).div_euclid(CELL),
        );
        if (0..HEAD.0).contains(&c) && (0..HEAD.1).contains(&r) {
            color(head.at(c + 6, r + 4))
        } else {
            None
        }
    };
    let mut sheet = Sheet::new(SIDE as u32, SIDE as u32, NIGHT);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let near =
                |d: i32| (-1..=1).any(|i| (-1..=1).any(|j| at(x + i * d, y + j * d).is_some()));
            let rgb = at(x, y).or_else(|| near(8).then_some([0x8F, 0xA6, 0xE8]));
            if let Some(rgb) = rgb {
                let i = ((y * SIDE + x) * 4) as usize;
                sheet.px[i..i + 3].copy_from_slice(&rgb);
            }
        }
    }
    sheet
}
