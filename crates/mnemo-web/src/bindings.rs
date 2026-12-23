//! What JavaScript sees.

use std::collections::BTreeMap;

use mnemo_3d::Model;
use mnemo_lesson::animations::{self, Animation, Geom, Paint, Shape};
use mnemo_lesson::reply::Block;
use mnemo_lesson::scenes::{self, Scene};
use serde_json::{json, Value};
use wasm_bindgen::prelude::*;
use web_sys::CanvasRenderingContext2d;

use crate::engine::Engine;
use crate::{api, look, three};

#[wasm_bindgen(start)]
fn start() {
    console_error_panic_hook::set_once();
}

#[wasm_bindgen]
pub struct Mnemo {
    engine: Engine,
    unreadable: Vec<String>,
}

#[wasm_bindgen]
impl Mnemo {
    /// `saved`: a JSON object of each thing's name and its saved text.
    #[wasm_bindgen(constructor)]
    pub fn new(saved: &str) -> Mnemo {
        let saved: BTreeMap<String, String> = serde_json::from_str(saved).unwrap_or_default();
        let (engine, unreadable) = Engine::open(&saved);
        Mnemo { engine, unreadable }
    }

    /// The names of saved things that couldn't be read.
    pub fn unreadable(&self) -> Vec<String> {
        self.unreadable.clone()
    }

    pub fn call(&mut self, name: &str, args: &str) -> Result<String, JsError> {
        let args: Value = serde_json::from_str(args).unwrap_or(Value::Null);
        api::call(&mut self.engine, name, args)
            .map(|v| v.to_string())
            .map_err(|e| JsError::new(&e))
    }

    /// The next bytes of the reply.
    pub fn feed(&mut self, bytes: &[u8]) -> String {
        self.engine.feed(bytes).to_string()
    }

    pub fn picture(&self, m: usize, b: usize) -> Option<Picture> {
        match api::block(&self.engine, m, b)? {
            Block::Scene(s) => Some(Picture(Drawn::Scene(s))),
            Block::Animation(a) | Block::Predict(a) => Some(Picture(Drawn::Loop(a))),
            _ => None,
        }
    }

    pub fn model(&self, m: usize, b: usize) -> Option<Stage> {
        match api::block(&self.engine, m, b)? {
            Block::Model(m) => Some(Stage(three::Stage::model(&m))),
            _ => None,
        }
    }

    pub fn palace_stage(&self, house: Option<usize>, item: Option<usize>) -> Stage {
        Stage(three::Stage::palace(&self.engine.palace, house, item))
    }
}

/// The models Mnemo comes with: each one's title and name for [`sample`].
#[wasm_bindgen]
pub fn samples() -> String {
    let made = mnemo_3d::maker::samples::ALL
        .iter()
        .filter_map(|(name, text)| {
            let m = Model::parse(text).ok()?;
            Some(json!({ "name": name, "title": m.title, "note": m.note }))
        });
    std::iter::once(json!({
        "name": "engine",
        "title": "Four-cylinder engine",
        "note": "Run it slowly, cut it open and pull it apart.",
    }))
    .chain(made)
    .collect::<Value>()
    .to_string()
}

#[wasm_bindgen]
pub fn sample(name: &str) -> Option<Stage> {
    if name == "engine" {
        return Some(Stage(three::Stage::engine()));
    }
    let (_, text) = mnemo_3d::maker::samples::ALL
        .iter()
        .find(|(n, _)| *n == name)?;
    Model::parse(text)
        .ok()
        .map(|m| Stage(three::Stage::model(&m)))
}

/// Something on the 3D stage: see `three.rs`.
#[wasm_bindgen]
pub struct Stage(three::Stage);

#[wasm_bindgen]
impl Stage {
    pub fn info(&self) -> String {
        self.0.info().to_string()
    }
    pub fn positions(&self, part: usize) -> Vec<f32> {
        self.0.positions(part)
    }
    pub fn normals(&self, part: usize) -> Vec<f32> {
        self.0.normals(part)
    }
    pub fn colours(&self, part: usize) -> Vec<f32> {
        self.0.colours(part)
    }
    pub fn indices(&self, part: usize) -> Vec<u32> {
        self.0.indices(part)
    }
    pub fn matrices(&self) -> Vec<f32> {
        self.0.matrices()
    }
    pub fn states(&self) -> Vec<f32> {
        self.0.states()
    }
    pub fn step(&mut self, dt: f32) {
        self.0.step(dt)
    }
    pub fn reset(&mut self) {
        self.0.reset()
    }
    pub fn explode(&mut self, t: f32) {
        self.0.explode = t.clamp(0.0, 1.0)
    }
    pub fn set(&mut self, slider: &str, value: f32) -> bool {
        self.0.set(slider, value)
    }
    pub fn nudge(&mut self, part: usize, x: f32, y: f32, z: f32) {
        self.0.nudge(part, glam::Vec3::new(x, y, z))
    }
    pub fn speed(&self, part: usize) -> Option<f32> {
        self.0.speed(part)
    }
}

enum Drawn {
    Scene(Box<Scene>),
    Loop(Animation),
}

/// A lesson's picture, drawn on a canvas.
#[wasm_bindgen]
pub struct Picture(Drawn);

#[wasm_bindgen]
impl Picture {
    /// The box it is drawn in.
    pub fn size(&self) -> Vec<f32> {
        vec![animations::DESIGN_SIZE.0, animations::DESIGN_SIZE.1]
    }

    /// Draws step `beat` after `secs`, coming from a step that was on for `before` seconds,
    /// with a ring round the thing called `picked`.
    pub fn draw(
        &self,
        ctx: &CanvasRenderingContext2d,
        beat: usize,
        secs: f32,
        before: f32,
        picked: Option<String>,
    ) {
        match &self.0 {
            Drawn::Scene(s) => {
                paint(ctx, &s.bare(beat, secs, before));
                if let Some(name) = picked {
                    let things = s.things_at(s.hold_after(beat, secs, before));
                    if let Some(thing) = things.iter().find(|x| x.visible && x.label == name) {
                        paint(ctx, &scenes::ring(thing));
                    }
                }
            }
            Drawn::Loop(a) => paint(ctx, &animations::draw(*a, secs)),
        }
    }

    /// The named thing at a point of the picture's box.
    pub fn thing_at(&self, beat: usize, secs: f32, x: f32, y: f32) -> Option<String> {
        match &self.0 {
            Drawn::Scene(s) => s
                .thing_at(s.hold_after(beat, secs, 0.0), (x, y))
                .map(|t| t.label),
            Drawn::Loop(_) => None,
        }
    }
}

fn paint(ctx: &CanvasRenderingContext2d, shapes: &[Shape]) {
    let css = |c: &mnemo_lesson::Color| {
        let [r, g, b] = look::graphite([c.r, c.g, c.b]).map(|v| (v * 255.0).round());
        format!("rgba({r},{g},{b},{:.3})", c.a)
    };
    ctx.set_line_cap("round");
    ctx.set_line_join("round");
    for s in shapes {
        match s {
            Shape::Path { geom, paint, color } => {
                ctx.begin_path();
                match geom {
                    Geom::Poly { pts, closed } => {
                        for (i, (x, y)) in pts.iter().enumerate() {
                            if i == 0 {
                                ctx.move_to(*x as f64, *y as f64);
                            } else {
                                ctx.line_to(*x as f64, *y as f64);
                            }
                        }
                        if *closed {
                            ctx.close_path();
                        }
                    }
                    Geom::Circle { c, r } => {
                        let _ = ctx.arc(
                            c.0 as f64,
                            c.1 as f64,
                            r.max(0.0) as f64,
                            0.0,
                            std::f64::consts::TAU,
                        );
                    }
                    Geom::Rect { x, y, w, h, radius } => {
                        let (w, h) = (w.max(0.0), h.max(0.0));
                        let r = radius.clamp(0.0, w.min(h) / 2.0);
                        let _ = ctx.round_rect_with_f64(
                            *x as f64, *y as f64, w as f64, h as f64, r as f64,
                        );
                    }
                }
                match paint {
                    Paint::Fill => {
                        ctx.set_fill_style_str(&css(color));
                        ctx.fill();
                    }
                    Paint::Stroke { width, dashed } => {
                        ctx.set_stroke_style_str(&css(color));
                        ctx.set_line_width(*width as f64);
                        let dash = js_sys::Array::new();
                        if *dashed {
                            dash.push(&4.0.into());
                            dash.push(&4.0.into());
                        }
                        let _ = ctx.set_line_dash(&dash);
                        ctx.stroke();
                    }
                }
            }
            Shape::Text {
                at,
                text,
                size,
                color,
                centred,
            } => {
                ctx.set_font(&format!(
                    "500 {size}px \"Hanken Grotesk Variable\", sans-serif"
                ));
                ctx.set_text_baseline("middle");
                ctx.set_text_align(if *centred { "center" } else { "left" });
                ctx.set_fill_style_str(&css(color));
                let _ = ctx.fill_text(text, at.0 as f64, at.1 as f64);
            }
        }
    }
}
