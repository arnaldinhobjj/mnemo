//! Drawing on the board, on its own.
//!
//! - `cargo run -p mnemo-app --example sketch_board -- <out.png>` writes the picture the tutor
//!   would get for a scene with a circle and an arrow drawn on it (no window or GPU).
//! - Without a file it opens a window to draw in; **Ask about this** writes `sketch.png` in
//!   the folder it was started from and prints what was marked.

use iced::widget::{canvas, column, container, stack};
use iced::{keyboard, Element, Length, Point, Size};
use mnemo_app::picture::Drawn;
use mnemo_app::scenes::{self, Scene};
use mnemo_app::sketch::{self, Background, Msg, Pen, Sketch};

struct Board {
    scene: Scene,
    sketch: Sketch,
}

fn scene() -> Scene {
    scenes::sample("photosynthesis").expect("a bundled sample")
}

fn update(board: &mut Board, msg: Msg) {
    if board.sketch.update(msg) {
        let shapes = board.scene.frame(2.0);
        let picture = board
            .sketch
            .to_png(Background::Shapes(&shapes), Size::new(1000.0, 640.0));
        match picture.map(|png| std::fs::write("sketch.png", png)) {
            Ok(Ok(())) => println!("circled {:?}", board.sketch.circled()),
            other => println!("{other:?}"),
        }
    }
}

fn view(board: &Board) -> Element<'_, Msg> {
    let picture: Element<'_, Msg> = canvas(board.scene.diagram(2.0))
        .width(Length::Fill)
        .height(Length::Fill)
        .into();
    column![
        stack![picture, sketch::layer(&board.sketch, |m| m)],
        container(sketch::toolbar(&board.sketch, |m| m)).center_x(Length::Fill)
    ]
    .spacing(8)
    .padding(8)
    .into()
}

fn window() -> iced::Result {
    let start = || {
        let mut sketch = Sketch::default();
        let _ = sketch.update(Msg::Open);
        Board {
            scene: scene(),
            sketch,
        }
    };
    iced::application(start, update, view)
        .window_size((1000.0, 700.0))
        .subscription(|_| {
            keyboard::listen().filter_map(|event| match event {
                keyboard::Event::KeyPressed { key, modifiers, .. } => sketch::key(&key, modifiers),
                _ => None,
            })
        })
        .run()
}

fn draw(sketch: &mut Sketch, pts: impl IntoIterator<Item = (f32, f32)>) {
    for (i, (x, y)) in pts.into_iter().enumerate() {
        let p = Point::new(x, y);
        let _ = sketch.update(if i == 0 { Msg::Press(p) } else { Msg::Drag(p) });
    }
    let _ = sketch.update(Msg::Release);
}

fn main() -> iced::Result {
    let Some(out) = std::env::args().nth(1) else {
        return window();
    };
    let mut sketch = Sketch::default();
    // A hand's rough circle, then an arrow with its head drawn after it.
    draw(
        &mut sketch,
        (0..=48).map(|i| {
            let a = i as f32 / 46.0 * std::f32::consts::TAU;
            let r = 0.19 + 0.012 * (a * 2.0).sin() + 0.0004 * i as f32;
            (0.5 + r * a.cos() / 1.6, 0.55 + r * a.sin())
        }),
    );
    println!("circled {:?}", sketch.circled());
    let _ = sketch.update(Msg::Pen(Pen::Cyan));
    draw(
        &mut sketch,
        (0..=20).map(|i| {
            let t = i as f32 / 20.0;
            (0.42 - 0.24 * t, 0.12 + 0.05 * (t * 3.0).sin())
        }),
    );
    draw(&mut sketch, [(0.215, 0.08), (0.18, 0.127), (0.22, 0.17)]);
    println!("pointed {:?}", sketch.pointed());
    let shapes = scene().frame(2.0);
    let start = std::time::Instant::now();
    let png = sketch
        .to_png(Background::Shapes(&shapes), Size::new(1100.0, 640.0))
        .expect("a picture");
    println!("{out}: {} bytes in {:?}", png.len(), start.elapsed());
    std::fs::write(&out, png).expect("the file can be written");
    Ok(())
}
