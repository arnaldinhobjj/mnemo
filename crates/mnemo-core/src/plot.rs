//! Graphs in the chat: a reply's `plot` block (curves of `y = f(x)`, labelled points and
//! sliders for the values in them) and the expressions they are drawn from. The learner can
//! drag a slider to see the curve move, and type a function of their own to add to the
//! graph (a small graphing calculator).

use serde::{Deserialize, Serialize};

/// How wide the x range may get, so a stray number can't make a graph of nothing.
const MAX_SPAN: f64 = 1.0e6;
/// Most curves, points and sliders on one graph.
pub const MAX_CURVES: usize = 6;
const MAX_POINTS: usize = 12;
const MAX_SLIDERS: usize = 3;

/// One graph, as the tutor wrote it.
#[derive(Debug, Clone, PartialEq)]
pub struct Plot {
    pub title: String,
    pub curves: Vec<Curve>,
    /// The x range shown.
    pub x: (f64, f64),
    /// The y range shown; `None` fits it to the curves.
    pub y: Option<(f64, f64)>,
    pub points: Vec<Mark>,
    pub sliders: Vec<Slider>,
}

/// A curve `y = expr`, with what it shows written next to it.
#[derive(Debug, Clone, PartialEq)]
pub struct Curve {
    /// The expression as written ("a*x^2 + 1").
    pub text: String,
    pub expr: Expr,
    pub label: String,
}

/// A labelled point. Its x and y are numbers or expressions in the sliders ("c"), so a
/// marked vertex moves with its curve.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub x: Coord,
    pub y: Coord,
    pub label: String,
}

/// A point's x or y: a number, or what it was written as and its expression.
#[derive(Debug, Clone, PartialEq)]
pub enum Coord {
    Num(f64),
    Expr(String, Expr),
}

impl Coord {
    fn read(v: &serde_json::Value, names: &[&str]) -> Option<Coord> {
        match v {
            serde_json::Value::Number(n) => n.as_f64().filter(|f| f.is_finite()).map(Coord::Num),
            serde_json::Value::String(s) => {
                let e = parse(s, names).ok()?;
                Some(Coord::Expr(s.trim().to_string(), e))
            }
            _ => None,
        }
    }

    fn json(&self) -> serde_json::Value {
        match self {
            Coord::Num(n) => serde_json::json!(n),
            Coord::Expr(t, _) => serde_json::json!(t),
        }
    }

    /// Its value with the sliders at `vars` (an expression's x is 0).
    pub fn at(&self, vars: &[(String, f64)]) -> f64 {
        match self {
            Coord::Num(n) => *n,
            Coord::Expr(_, e) => e.eval(0.0, vars),
        }
    }
}

#[derive(Deserialize, Serialize)]
struct RawMark {
    x: serde_json::Value,
    y: serde_json::Value,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    label: String,
}

/// A value in the curves the learner can change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Slider {
    /// The name used in the expressions (one letter other than x and e).
    pub name: String,
    pub min: f64,
    pub max: f64,
    pub value: f64,
}

#[derive(Deserialize, Serialize)]
struct Raw {
    #[serde(default)]
    title: String,
    #[serde(default)]
    functions: Vec<RawCurve>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    x: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    y: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    points: Vec<RawMark>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    sliders: Vec<Slider>,
}

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum RawCurve {
    Plain(String),
    Labelled {
        #[serde(rename = "y")]
        expr: String,
        #[serde(default)]
        label: String,
    },
}

/// Reads a `plot` block's JSON. Curves that don't parse are left out; a graph with nothing
/// to draw and no way to add to it is still a graph (the learner types functions into it).
pub fn parse_block(json: &str) -> Option<Plot> {
    let raw: Raw = serde_json::from_str(json.trim()).ok()?;
    let sliders: Vec<Slider> = raw
        .sliders
        .into_iter()
        .filter(|s| {
            s.name.chars().count() == 1
                && s.name != "x"
                && s.name != "e"
                && s.name.chars().all(|c| c.is_ascii_alphabetic())
                && s.min.is_finite()
                && s.max.is_finite()
                && s.min < s.max
        })
        .map(|mut s| {
            s.value = if s.value.is_finite() {
                s.value.clamp(s.min, s.max)
            } else {
                s.min
            };
            s
        })
        .take(MAX_SLIDERS)
        .collect();
    let names: Vec<&str> = sliders.iter().map(|s| s.name.as_str()).collect();
    let curves = raw
        .functions
        .into_iter()
        .filter_map(|c| {
            let (text, label) = match c {
                RawCurve::Plain(t) => (t, String::new()),
                RawCurve::Labelled { expr, label } => (expr, label),
            };
            Curve::new(&text, label, &names).ok()
        })
        .take(MAX_CURVES)
        .collect();
    let x = match raw.x {
        Some([a, b]) if a.is_finite() && b.is_finite() && a < b && b - a <= MAX_SPAN => (a, b),
        _ => (-10.0, 10.0),
    };
    let y = match raw.y {
        Some([a, b]) if a.is_finite() && b.is_finite() && a < b && b - a <= MAX_SPAN => {
            Some((a, b))
        }
        _ => None,
    };
    Some(Plot {
        title: raw.title.trim().to_string(),
        curves,
        x,
        y,
        points: raw
            .points
            .iter()
            .filter_map(|p| {
                Some(Mark {
                    x: Coord::read(&p.x, &names)?,
                    y: Coord::read(&p.y, &names)?,
                    label: p.label.trim().to_string(),
                })
            })
            .take(MAX_POINTS)
            .collect(),
        sliders,
    })
}

impl Plot {
    /// The block's JSON again, as the chat keeps it (after the learner added a curve).
    pub fn to_json(&self) -> String {
        let raw = Raw {
            title: self.title.clone(),
            functions: self
                .curves
                .iter()
                .map(|c| {
                    if c.label.is_empty() {
                        RawCurve::Plain(c.text.clone())
                    } else {
                        RawCurve::Labelled {
                            expr: c.text.clone(),
                            label: c.label.clone(),
                        }
                    }
                })
                .collect(),
            x: Some([self.x.0, self.x.1]),
            y: self.y.map(|(a, b)| [a, b]),
            points: self
                .points
                .iter()
                .map(|m| RawMark {
                    x: m.x.json(),
                    y: m.y.json(),
                    label: m.label.clone(),
                })
                .collect(),
            sliders: self.sliders.clone(),
        };
        serde_json::to_string(&raw).unwrap_or_default()
    }

    /// The slider names, for reading a new curve.
    pub fn names(&self) -> Vec<&str> {
        self.sliders.iter().map(|s| s.name.as_str()).collect()
    }

    /// The y range to show: the block's own, or one that fits the curves (with the
    /// sliders at `values`) and the points, with a little room.
    pub fn y_range(&self, values: &[f64]) -> (f64, f64) {
        if let Some(y) = self.y {
            return y;
        }
        let vars = self.vars(values);
        let mut ys: Vec<f64> = self
            .points
            .iter()
            .map(|p| p.y.at(&vars))
            .filter(|y| y.is_finite())
            .collect();
        for c in &self.curves {
            for i in 0..=100 {
                let x = self.x.0 + (self.x.1 - self.x.0) * f64::from(i) / 100.0;
                let y = c.expr.eval(x, &vars);
                if y.is_finite() {
                    ys.push(y);
                }
            }
        }
        if ys.is_empty() {
            return (-10.0, 10.0);
        }
        ys.sort_by(f64::total_cmp);
        // Leaves out the top and bottom few samples, so 1/x doesn't flatten everything.
        let cut = if ys.len() > 40 { ys.len() / 50 } else { 0 };
        let (lo, hi) = (ys[cut], ys[ys.len() - 1 - cut]);
        let (lo, hi) = (lo.min(0.0), hi.max(0.0));
        let pad = ((hi - lo) * 0.1).max(1.0);
        (lo - pad, hi + pad)
    }

    /// The sliders' names with `values` (the slider's own value where `values` is short).
    pub fn vars(&self, values: &[f64]) -> Vec<(String, f64)> {
        self.sliders
            .iter()
            .enumerate()
            .map(|(i, s)| (s.name.clone(), values.get(i).copied().unwrap_or(s.value)))
            .collect()
    }

    /// What the graph shows, in words (for Claude and for a screen reader).
    pub fn describe(&self) -> String {
        let curves: Vec<String> = self
            .curves
            .iter()
            .map(|c| format!("y = {}", c.text))
            .collect();
        format!(
            "{}: {} for x from {} to {}",
            if self.title.is_empty() {
                "Graph"
            } else {
                &self.title
            },
            if curves.is_empty() {
                "no curves yet".to_string()
            } else {
                curves.join(", ")
            },
            self.x.0,
            self.x.1
        )
    }
}

impl Curve {
    /// A curve from what the learner or the tutor wrote ("y = 2x + 1", "sin(x)").
    pub fn new(text: &str, label: String, names: &[&str]) -> Result<Curve, String> {
        let text = strip_lhs(text);
        let expr = parse(&text, names)?;
        Ok(Curve {
            text,
            expr,
            label: label.trim().to_string(),
        })
    }
}

/// "y = …", "f(x) = …" and "y=…" all mean the right-hand side.
fn strip_lhs(text: &str) -> String {
    let t = text.trim();
    match t.split_once('=') {
        Some((lhs, rhs)) => {
            let lhs = lhs.trim().replace(' ', "");
            if lhs == "y" || (lhs.len() <= 5 && lhs.ends_with("(x)")) {
                rhs.trim().to_string()
            } else {
                t.to_string()
            }
        }
        None => t.to_string(),
    }
}

/// A parsed expression in x and the slider names.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Num(f64),
    X,
    Var(String),
    Neg(Box<Expr>),
    Bin(Op, Box<Expr>, Box<Expr>),
    Call(Func, Box<Expr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Func {
    Sin,
    Cos,
    Tan,
    Sqrt,
    Abs,
    Ln,
    Log,
    Exp,
}

impl Func {
    fn named(name: &str) -> Option<Func> {
        Some(match name {
            "sin" => Func::Sin,
            "cos" => Func::Cos,
            "tan" => Func::Tan,
            "sqrt" => Func::Sqrt,
            "abs" => Func::Abs,
            "ln" => Func::Ln,
            "log" => Func::Log,
            "exp" => Func::Exp,
            _ => return None,
        })
    }

    fn apply(self, v: f64) -> f64 {
        match self {
            Func::Sin => v.sin(),
            Func::Cos => v.cos(),
            Func::Tan => v.tan(),
            Func::Sqrt => v.sqrt(),
            Func::Abs => v.abs(),
            Func::Ln => v.ln(),
            Func::Log => v.log10(),
            Func::Exp => v.exp(),
        }
    }
}

impl Expr {
    /// The value at `x`, with the named values; NaN where it is undefined.
    pub fn eval(&self, x: f64, vars: &[(String, f64)]) -> f64 {
        match self {
            Expr::Num(n) => *n,
            Expr::X => x,
            Expr::Var(name) => vars
                .iter()
                .find(|(n, _)| n == name)
                .map_or(f64::NAN, |(_, v)| *v),
            Expr::Neg(e) => -e.eval(x, vars),
            Expr::Bin(op, a, b) => {
                let (a, b) = (a.eval(x, vars), b.eval(x, vars));
                match op {
                    Op::Add => a + b,
                    Op::Sub => a - b,
                    Op::Mul => a * b,
                    Op::Div => a / b,
                    Op::Pow => a.powf(b),
                }
            }
            Expr::Call(f, e) => f.apply(e.eval(x, vars)),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Name(String),
    Sym(char),
}

fn tokens(text: &str) -> Result<Vec<Tok>, String> {
    let mut out = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || c == '.' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let s: String = chars[start..i].iter().collect();
            out.push(Tok::Num(
                s.parse().map_err(|_| format!("“{s}” isn't a number"))?,
            ));
        } else if c.is_alphabetic() {
            let start = i;
            while i < chars.len() && chars[i].is_alphabetic() {
                i += 1;
            }
            out.push(Tok::Name(chars[start..i].iter().collect::<String>()));
        } else if "+-*/^()".contains(c) {
            out.push(Tok::Sym(c));
            i += 1;
        } else if c == '×' || c == '·' {
            out.push(Tok::Sym('*'));
            i += 1;
        } else if c == '÷' {
            out.push(Tok::Sym('/'));
            i += 1;
        } else if c == '−' {
            out.push(Tok::Sym('-'));
            i += 1;
        } else if c == '²' {
            out.push(Tok::Sym('^'));
            out.push(Tok::Num(2.0));
            i += 1;
        } else if c == '³' {
            out.push(Tok::Sym('^'));
            out.push(Tok::Num(3.0));
            i += 1;
        } else if c == 'π' {
            out.push(Tok::Name("pi".into()));
            i += 1;
        } else {
            return Err(format!("Mnemo can't read “{c}” in a function"));
        }
    }
    Ok(out)
}

/// Reads an expression in x: numbers, + − × ÷ ^, brackets, sin cos tan sqrt abs ln log exp,
/// pi and e, the slider `names`, and a number or bracket written straight before a name
/// ("2x", "3(x+1)").
pub fn parse(text: &str, names: &[&str]) -> Result<Expr, String> {
    let toks = tokens(text)?;
    if toks.is_empty() {
        return Err("Type a function of x, such as x^2 - 3".into());
    }
    let mut p = Parser { toks, at: 0, names };
    let e = p.sum()?;
    if p.at < p.toks.len() {
        return Err("Mnemo couldn't read the end of that function".into());
    }
    Ok(e)
}

struct Parser<'a> {
    toks: Vec<Tok>,
    at: usize,
    names: &'a [&'a str],
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.at)
    }

    fn sym(&mut self, c: char) -> bool {
        if self.peek() == Some(&Tok::Sym(c)) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn sum(&mut self) -> Result<Expr, String> {
        let mut e = self.product()?;
        loop {
            if self.sym('+') {
                e = Expr::Bin(Op::Add, Box::new(e), Box::new(self.product()?));
            } else if self.sym('-') {
                e = Expr::Bin(Op::Sub, Box::new(e), Box::new(self.product()?));
            } else {
                return Ok(e);
            }
        }
    }

    fn product(&mut self) -> Result<Expr, String> {
        let mut e = self.unary()?;
        loop {
            if self.sym('*') {
                e = Expr::Bin(Op::Mul, Box::new(e), Box::new(self.unary()?));
            } else if self.sym('/') {
                e = Expr::Bin(Op::Div, Box::new(e), Box::new(self.unary()?));
            } else if matches!(
                self.peek(),
                Some(Tok::Name(_) | Tok::Num(_) | Tok::Sym('('))
            ) {
                // Written side by side: "2x", "x(x+1)", "3 sin(x)".
                e = Expr::Bin(Op::Mul, Box::new(e), Box::new(self.power()?));
            } else {
                return Ok(e);
            }
        }
    }

    fn unary(&mut self) -> Result<Expr, String> {
        if self.sym('-') {
            Ok(Expr::Neg(Box::new(self.unary()?)))
        } else if self.sym('+') {
            self.unary()
        } else {
            self.power()
        }
    }

    fn power(&mut self) -> Result<Expr, String> {
        let base = self.primary()?;
        if self.sym('^') {
            // Right to left: 2^3^2 is 2^9; "x^-1" is allowed.
            let exp = self.unary()?;
            Ok(Expr::Bin(Op::Pow, Box::new(base), Box::new(exp)))
        } else {
            Ok(base)
        }
    }

    fn primary(&mut self) -> Result<Expr, String> {
        match self.toks.get(self.at).cloned() {
            Some(Tok::Num(n)) => {
                self.at += 1;
                Ok(Expr::Num(n))
            }
            Some(Tok::Sym('(')) => {
                self.at += 1;
                let e = self.sum()?;
                if !self.sym(')') {
                    return Err("A bracket isn't closed".into());
                }
                Ok(e)
            }
            Some(Tok::Name(name)) => {
                self.at += 1;
                self.name(&name.to_lowercase())
            }
            Some(Tok::Sym(c)) => Err(format!("Mnemo didn't expect “{c}” there")),
            None => Err("The function stops too early".into()),
        }
    }

    /// A run of letters: a function, a constant, x, a slider, or several of them side by
    /// side ("ax" is a times x).
    fn name(&mut self, name: &str) -> Result<Expr, String> {
        if let Some(f) = Func::named(name) {
            let arg = if self.peek() == Some(&Tok::Sym('(')) {
                self.primary()?
            } else {
                // "sin x", "sin 2x".
                self.power()?
            };
            return Ok(Expr::Call(f, Box::new(arg)));
        }
        match name {
            "x" => return Ok(Expr::X),
            "pi" => return Ok(Expr::Num(std::f64::consts::PI)),
            "e" => return Ok(Expr::Num(std::f64::consts::E)),
            n if self.names.contains(&n) => return Ok(Expr::Var(n.to_string())),
            _ => {}
        }
        // Letters run together ("ax", "sinx", "pix"): the first known piece now, the rest
        // as the next name, so a power binds to the last letter only ("ax^2" is a·x²).
        for f in ["sqrt", "sin", "cos", "tan", "abs", "exp", "log", "ln"] {
            if let (Some(rest), Some(func)) = (name.strip_prefix(f), Func::named(f)) {
                if !rest.is_empty() {
                    self.toks.insert(self.at, Tok::Name(rest.to_string()));
                    return Ok(Expr::Call(func, Box::new(self.power()?)));
                }
            }
        }
        let splits: Vec<usize> = name.char_indices().skip(1).map(|(i, _)| i).collect();
        for &split in splits.iter().rev() {
            let (head, tail) = name.split_at(split);
            if let Ok(h) = Parser::single(head, self.names) {
                self.toks.insert(self.at, Tok::Name(tail.to_string()));
                return Ok(h);
            }
        }
        Err(format!(
            "Mnemo doesn't know “{name}”: use x{}",
            if self.names.is_empty() {
                String::new()
            } else {
                format!(", {}", self.names.join(", "))
            }
        ))
    }

    fn single(name: &str, names: &[&str]) -> Result<Expr, ()> {
        match name {
            "x" => Ok(Expr::X),
            "pi" => Ok(Expr::Num(std::f64::consts::PI)),
            "e" => Ok(Expr::Num(std::f64::consts::E)),
            n if names.contains(&n) => Ok(Expr::Var(n.to_string())),
            _ => Err(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str, x: f64) -> f64 {
        parse(text, &[]).unwrap().eval(x, &[])
    }

    #[test]
    fn expressions_read_the_way_they_are_written_by_hand() {
        assert_eq!(at("2x + 1", 3.0), 7.0);
        assert_eq!(at("x^2 - 3", 2.0), 1.0);
        assert_eq!(at("-x^2", 3.0), -9.0, "the minus applies after the power");
        assert_eq!(at("2^3^2", 0.0), 512.0, "powers go right to left");
        assert_eq!(at("3(x+1)", 1.0), 6.0);
        assert_eq!(at("x(x-1)", 3.0), 6.0);
        assert!((at("sin(pi/2)", 0.0) - 1.0).abs() < 1e-12);
        assert!((at("2 sin x", std::f64::consts::FRAC_PI_2) - 2.0).abs() < 1e-12);
        assert_eq!(at("sqrt(x)", 9.0), 3.0);
        assert_eq!(at("sqrtx", 16.0), 4.0);
        assert_eq!(at("x² + 1", 2.0), 5.0);
        assert_eq!(at("6 ÷ x", 2.0), 3.0);
        assert!(at("1/x", 0.0).is_infinite());
        assert!(at("sqrt(x)", -1.0).is_nan());
        assert!(parse("2x +", &[]).is_err());
        assert!(parse("(x", &[]).is_err());
        assert!(parse("q*x", &[]).unwrap_err().contains("“q”"));
        assert!(parse("éx", &[]).is_err());
        assert_eq!(at("pix", 2.0), 2.0 * std::f64::consts::PI);
    }

    #[test]
    fn sliders_are_names_in_the_curves() {
        let e = parse("ax^2 + b", &["a", "b"]).unwrap();
        let vars = vec![("a".to_string(), 2.0), ("b".to_string(), 1.0)];
        assert_eq!(e.eval(3.0, &vars), 19.0);
        assert_eq!(strip_lhs("y = 2x"), "2x");
        assert_eq!(strip_lhs("f(x)=x^2"), "x^2");
    }

    #[test]
    fn a_block_reads_its_curves_points_and_sliders_and_writes_them_back() {
        let json = r#"{"title": "Moving a parabola", "functions": ["a*x^2", {"y": "x + b", "label": "line"}, "nonsense("],
            "x": [-4, 4], "points": [{"x": 0, "y": "b", "label": "vertex"}, {"x": 1, "y": 1}, {"x": "q", "y": 1}],
            "sliders": [{"name": "a", "min": -2, "max": 2, "value": 1}, {"name": "b", "min": 0, "max": 5, "value": 9}, {"name": "x", "min": 0, "max": 1, "value": 0}]}"#;
        let p = parse_block(json).unwrap();
        assert_eq!(
            p.curves.len(),
            2,
            "the curve that doesn't parse is left out"
        );
        assert_eq!(p.curves[1].label, "line");
        assert_eq!(p.sliders.len(), 2, "x can't be a slider");
        assert_eq!(p.sliders[1].value, 5.0, "a value is kept in its range");
        assert_eq!(p.x, (-4.0, 4.0));
        assert_eq!(p.points.len(), 2, "a point in an unknown name is left out");
        assert_eq!(
            p.points[0].y.at(&p.vars(&[1.0, 3.0])),
            3.0,
            "the vertex moves with b"
        );
        let again = parse_block(&p.to_json()).unwrap();
        assert_eq!(again, p);
        assert!(p.describe().contains("y = a*x^2, y = x + b"));
        let (lo, hi) = p.y_range(&[1.0, 0.0]);
        assert!(lo < 0.0 && hi >= 16.0, "{lo} {hi}");
        let empty = parse_block(r#"{"title": "Your graph"}"#).unwrap();
        assert!(empty.curves.is_empty());
        assert_eq!(empty.x, (-10.0, 10.0));
    }
}
