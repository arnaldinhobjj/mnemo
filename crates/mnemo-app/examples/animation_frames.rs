//! Headless check of the chat's teaching animations: renders every animation (or the ones
//! named) at evenly spaced moments through one loop, without opening a window or needing a
//! GPU, and writes for each:
//!
//! - `<name>.png`: a contact sheet, frames left to right then top to bottom, each with its
//!   time and the caption the chat shows at that moment;
//! - `<name>_<k>.svg`: every frame as a standalone SVG.
//!
//! Usage: cargo run -p mnemo-app --example animation_frames -- <out_dir> [frames] [name…]
//! (frames defaults to 8; names are those of `Animation::name`, e.g. `cam-valve`, a sample
//! scene as `scene:<name>` (`scene:photosynthesis`, `scene:moon-phases`, `scene:heart`), or
//! a file holding a scene block's body as `scene:<path>`; `scenes` renders every sample,
//! `kinds` every kind of thing a scene can show). Add `board` as a name to see the frames
//! as the board shows them: on its finer pixel grid, and also one PNG a beat at 900 × 560
//! (`<name>_board_<k>.png`), with the text in the app's font and the first thing ringed.

use mnemo_app::animations::{frame, frame_on, svg_elements, to_svg, Animation, Shape, DESIGN_SIZE};
use mnemo_app::pixel;
use mnemo_app::scenes::{self, Scene};

/// A named animation or a scene: what the contact sheet needs from either.
enum Clip {
    Named(Animation),
    Scene(String, Box<Scene>),
}

impl Clip {
    fn name(&self) -> String {
        match self {
            Clip::Named(a) => a.name().to_string(),
            Clip::Scene(n, _) => format!("scene-{n}"),
        }
    }
    fn period(&self) -> f32 {
        match self {
            Clip::Named(a) => a.period(),
            Clip::Scene(_, s) => s.period(),
        }
    }
    fn draw(&self, t: f32, board: bool) -> Vec<Shape> {
        match self {
            Clip::Named(a) if board => frame_on(*a, t, pixel::BOARD_COLS),
            Clip::Scene(_, s) if board => s.board_frame(t),
            Clip::Named(a) => frame(*a, t),
            Clip::Scene(_, s) => s.frame(t),
        }
    }
    fn caption(&self, t: f32) -> String {
        match self {
            Clip::Named(a) => a.caption(t),
            Clip::Scene(_, s) => s.caption(t),
        }
    }
}

fn clip(name: &str) -> Vec<Clip> {
    if name == "scenes" {
        return scenes::SAMPLES
            .iter()
            .map(|(n, _)| Clip::Scene(n.to_string(), Box::new(scenes::sample(n).unwrap())))
            .collect();
    }
    if name == "kinds" {
        return scenes::gallery()
            .into_iter()
            .enumerate()
            .map(|(i, s)| Clip::Scene(format!("kinds-{}", i + 1), Box::new(s)))
            .collect();
    }
    if let Some(s) = name.strip_prefix("scene:") {
        let scene = scenes::sample(s).or_else(|| {
            let body = std::fs::read_to_string(s).ok()?;
            Scene::parse(&body)
        });
        let stem = std::path::Path::new(s)
            .file_stem()
            .map_or(s.to_string(), |f| f.to_string_lossy().into_owned());
        return vec![Clip::Scene(
            stem,
            Box::new(scene.unwrap_or_else(|| panic!("no scene {s}"))),
        )];
    }
    vec![Clip::Named(
        Animation::from_name(name).unwrap_or_else(|| panic!("unknown animation {name}")),
    )]
}
use resvg::{tiny_skia, usvg};

const COLUMNS: usize = 4;
/// The app's own text font.
const FONT: &str = "Atkinson Hyperlegible Next";
const CAPTION_H: f32 = 56.0;

fn main() {
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap_or_else(|| ".".into());
    let frames: usize = args.next().and_then(|n| n.parse().ok()).unwrap_or(8).max(1);
    let mut names: Vec<String> = args.collect();
    let board = names.iter().any(|n| n == "board");
    names.retain(|n| n != "board");
    let chosen: Vec<Clip> = if names.is_empty() {
        Animation::ALL.into_iter().map(Clip::Named).collect()
    } else {
        names.iter().flat_map(|n| clip(n)).collect()
    };
    std::fs::create_dir_all(&out).unwrap();

    let mut options = usvg::Options::default();
    options.fontdb_mut().load_system_fonts();
    let font = include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext-Regular.ttf");
    options.fontdb_mut().load_font_data(font.to_vec());

    let (w, h) = DESIGN_SIZE;
    for anim in chosen {
        let cols = COLUMNS.min(frames);
        let rows = frames.div_ceil(cols);
        let cell_h = h + CAPTION_H;
        let mut sheet = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{sw}\" height=\"{sh}\">\n\
             <rect width=\"{sw}\" height=\"{sh}\" fill=\"white\"/>\n",
            sw = w * cols as f32,
            sh = cell_h * rows as f32,
        );
        for k in 0..frames {
            let t = anim.period() * k as f32 / frames as f32;
            let shapes = anim.draw(t, board);
            std::fs::write(
                format!("{out}/{}_{k}.svg", anim.name()),
                to_svg(&shapes, 1.0),
            )
            .unwrap();
            let (x, y) = ((k % cols) as f32 * w, (k / cols) as f32 * cell_h);
            sheet.push_str(&format!(
                "<g transform=\"translate({x},{y})\">\n\
                 <rect x=\"0.5\" y=\"0.5\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"#ddd\"/>\n{}",
                w - 1.0,
                cell_h - 1.0,
                svg_elements(&shapes)
            ));
            // Time and caption under the drawing, wrapped by hand (SVG has no wrapping).
            let mut lines = vec![format!("t = {t:.2} s")];
            let mut line = String::new();
            for word in anim.caption(t).split_whitespace() {
                if line.len() + word.len() > 62 {
                    lines.push(std::mem::take(&mut line));
                }
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(word);
            }
            lines.push(line);
            for (i, l) in lines.iter().take(5).enumerate() {
                sheet.push_str(&format!(
                    "<text x=\"6\" y=\"{}\" font-family=\"sans-serif\" font-size=\"8.5\" fill=\"#555\">{}</text>\n",
                    h + 10.0 + i as f32 * 10.5,
                    l.replace('&', "&amp;").replace('<', "&lt;")
                ));
            }
            sheet.push_str("</g>\n");
        }
        sheet.push_str("</svg>\n");

        let tree = usvg::Tree::from_str(&sheet, &options).expect("valid SVG");
        let scale = 2.0;
        let size = tree.size();
        let mut pixmap = tiny_skia::Pixmap::new(
            (size.width() * scale).ceil() as u32,
            (size.height() * scale).ceil() as u32,
        )
        .unwrap();
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );
        let path = format!("{out}/{}.png", anim.name());
        pixmap.save_png(&path).unwrap();
        println!("{path}  ({frames} frames, {:.1} s loop)", anim.period());
        if let (true, Clip::Scene(_, s)) = (board, &anim) {
            for k in 0..s.beats() {
                // Held a little longer than the beat itself, as a long sentence would.
                let (start, end) = s.beat_span(k);
                let t = s.hold(k, end - start + 1.0);
                let mut shapes = s.board_frame(t);
                if let Some(thing) = s.things_at(t).iter().find(|t| t.visible && k == 1) {
                    // Under the words, as the app draws it.
                    let (words, mut pixels): (Vec<_>, Vec<_>) = shapes
                        .into_iter()
                        .partition(|s| matches!(s, Shape::Text { .. }));
                    pixels.extend(scenes::ring(thing));
                    pixels.extend(words);
                    shapes = pixels;
                }
                let svg = to_svg(&shapes, 2.8).replace("sans-serif", FONT);
                let tree = usvg::Tree::from_str(&svg, &options).expect("valid SVG");
                let mut pixmap = tiny_skia::Pixmap::new(900, 560).unwrap();
                let place = tiny_skia::Transform::from_translate(2.0, 0.0);
                resvg::render(&tree, place, &mut pixmap.as_mut());
                let path = format!("{out}/{}_board_{k}.png", anim.name());
                pixmap.save_png(&path).unwrap();
            }
        }
    }
}
