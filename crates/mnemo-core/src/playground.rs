//! The code playground (to-do item 11): short JavaScript programs run inside Mnemo, in a
//! sandbox, so a programming lesson can be tried and changed right in the chat.
//!
//! The sandbox is the QuickJS engine (through `rquickjs`) with nothing added but
//! `console`: no files, no network, no processes, no timers. A run stops after
//! [`TIME_LIMIT`], at [`MEMORY_LIMIT`] of memory or at a deep recursion, and keeps at most
//! [`MAX_LINES`] lines of output, so a loop that never ends or a runaway program can't
//! hang or fill the app. Python is not run: that would need the learner's own Python,
//! outside any sandbox.
//!
//! In a browser the page runs it itself, in a worker with the same limits.
//!
//! A reply's ```` ```playground ```` block holds the program as plain code (not JSON), so
//! Claude writes it as it would any code block.

#[cfg(not(target_arch = "wasm32"))]
use std::cell::RefCell;
#[cfg(not(target_arch = "wasm32"))]
use std::rc::Rc;
use web_time::Duration;
#[cfg(not(target_arch = "wasm32"))]
use web_time::Instant;

#[cfg(not(target_arch = "wasm32"))]
use rquickjs::{CatchResultExt, CaughtError, Context, Function, Runtime, Value};

/// Longest a run may take.
pub const TIME_LIMIT: Duration = Duration::from_secs(3);

/// Most memory a run may use.
pub const MEMORY_LIMIT: usize = 64 * 1024 * 1024;

/// Most lines of output kept.
pub const MAX_LINES: usize = 200;

/// Longest line of output kept, in characters.
pub const MAX_LINE: usize = 400;

/// Longest program read from a reply, in characters.
pub const MAX_CODE: usize = 20_000;

/// How a run went.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Run {
    /// What it printed with `console.log` (and its other levels), line by line.
    pub output: Vec<String>,
    /// The value of the last line, when it has one (as a console shows it).
    pub value: Option<String>,
    /// The error that stopped it, in the engine's words.
    pub error: Option<String>,
    /// Lines left out past [`MAX_LINES`].
    pub cut: usize,
    pub took: Duration,
}

impl Run {
    /// The run as text: output, then the value or the error (for the learner to send).
    pub fn text(&self) -> String {
        let mut lines = self.output.clone();
        if self.cut > 0 {
            lines.push(format!("… {} more lines", self.cut));
        }
        if let Some(v) = &self.value {
            lines.push(format!("→ {v}"));
        }
        if let Some(e) = &self.error {
            lines.push(format!("Error: {e}"));
        }
        if lines.is_empty() {
            lines.push("(no output)".to_string());
        }
        lines.join("\n")
    }
}

/// Shows any value the way a console would: strings as they are, the rest as JSON when it
/// can be, else as JavaScript writes it.
#[cfg(not(target_arch = "wasm32"))]
const PRELUDE: &str = r#"
(() => {
  const out = globalThis.__mnemo_out;
  delete globalThis.__mnemo_out;
  const show = (v) => {
    if (typeof v === "string") return v;
    if (typeof v === "function") return v.toString();
    if (v === undefined) return "undefined";
    if (typeof v === "bigint") return v.toString() + "n";
    if (v instanceof Error) return String(v);
    try { const j = JSON.stringify(v); if (j !== undefined) return j; } catch (e) {}
    return String(v);
  };
  globalThis.__mnemo_show = show;
  const log = (...a) => out(a.map(show).join(" "));
  globalThis.console = { log, info: log, warn: log, error: log, debug: log };
})();
"#;

/// Runs `code` in a fresh sandbox.
#[cfg(not(target_arch = "wasm32"))]
pub fn run(code: &str) -> Run {
    let start = Instant::now();
    let mut result = Run::default();
    let Ok(rt) = Runtime::new() else {
        result.error = Some("The JavaScript engine couldn't start.".to_string());
        return result;
    };
    rt.set_memory_limit(MEMORY_LIMIT);
    rt.set_max_stack_size(1024 * 1024);
    rt.set_interrupt_handler(Some(Box::new(move || start.elapsed() > TIME_LIMIT)));
    let Ok(ctx) = Context::full(&rt) else {
        result.error = Some("The JavaScript engine couldn't start.".to_string());
        return result;
    };
    let lines: Rc<RefCell<(Vec<String>, usize)>> = Rc::default();
    let sink = lines.clone();
    let outcome = ctx.with(|ctx| -> Result<Option<String>, String> {
        let out = Function::new(ctx.clone(), move |line: String| {
            let mut l = sink.borrow_mut();
            if l.0.len() < MAX_LINES {
                l.0.push(line.chars().take(MAX_LINE).collect());
            } else {
                l.1 += 1;
            }
        })
        .map_err(|e| e.to_string())?;
        ctx.globals()
            .set("__mnemo_out", out)
            .map_err(|e| e.to_string())?;
        ctx.eval::<(), _>(PRELUDE)
            .catch(&ctx)
            .map_err(|e| e.to_string())?;
        let value = ctx
            .eval::<Value, _>(code)
            .catch(&ctx)
            .map_err(|e| match e {
                CaughtError::Exception(x) => {
                    let name: String = x.get("name").unwrap_or_else(|_| "Error".to_string());
                    let mut said = format!("{name}: {}", x.message().unwrap_or_default());
                    // "at <eval> (eval_script:3:9)": the learner's line.
                    if let Some(line) = x
                        .stack()
                        .and_then(|s| s.split("eval_script:").nth(1).map(str::to_string))
                        .and_then(|s| s.split(':').next().map(str::to_string))
                    {
                        said.push_str(&format!(" (line {line})"));
                    }
                    said
                }
                other => other.to_string(),
            })?;
        if value.is_undefined() {
            return Ok(None);
        }
        let show: Function = ctx
            .globals()
            .get("__mnemo_show")
            .map_err(|e| e.to_string())?;
        let shown: String = show.call((value,)).unwrap_or_default();
        Ok(Some(shown.chars().take(MAX_LINE).collect()))
    });
    match outcome {
        Ok(v) => result.value = v,
        Err(e) => {
            result.error = Some(if start.elapsed() > TIME_LIMIT {
                format!(
                    "Stopped after {} seconds: a loop that never ends?",
                    TIME_LIMIT.as_secs()
                )
            } else if e.contains("out of memory") {
                "Stopped: it used too much memory.".to_string()
            } else {
                e
            })
        }
    }
    let (output, cut) = lines.take();
    result.output = output;
    result.cut = cut;
    result.took = start.elapsed();
    result
}

/// Reads a ```` ```playground ```` block: the program itself; `None` when empty or too long.
pub fn parse_block(body: &str) -> Option<String> {
    let code = body.trim_matches('\n').trim_end();
    (!code.trim().is_empty() && code.chars().count() <= MAX_CODE).then(|| code.to_string())
}

/// What the learner sends to ask about a run.
pub fn ask_about(code: &str, run: &Run) -> String {
    format!(
        "I ran this in the playground:\n\n```javascript\n{code}\n```\n\nIt gave:\n\n```\n{}\n```\n\nCan you explain what happened?",
        run.text()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_runs_and_prints() {
        let r = run("const xs = [3, 1, 2];\nconsole.log('sorted', xs.sort());\nxs.length * 2");
        assert_eq!(r.output, vec!["sorted [1,2,3]"]);
        assert_eq!(r.value.as_deref(), Some("6"));
        assert_eq!(r.error, None);
        assert!(r.text().ends_with("→ 6"));
        let r = run("console.log({a: 1}, undefined, 'x'); let y = 2;");
        assert_eq!(r.output, vec![r#"{"a":1} undefined x"#]);
        assert_eq!(r.value, None);
    }

    #[test]
    fn errors_and_runaway_programs_stop_cleanly() {
        let r = run("console.log('before'); null.x");
        assert_eq!(r.output, vec!["before"]);
        assert_eq!(
            r.error.as_deref(),
            Some("TypeError: cannot read property 'x' of null (line 1)")
        );
        let r = run("while (true) {}");
        assert!(r.error.as_deref().unwrap().contains("never ends"), "{r:?}");
        assert!(r.took < TIME_LIMIT + Duration::from_secs(2));
        let r = run("const f = (n) => f(n + 1); f(0)");
        assert!(r.error.is_some());
        let r = run("for (let i = 0; i < 500; i++) console.log(i)");
        assert_eq!((r.output.len(), r.cut), (MAX_LINES, 300));
        let r = run("typeof require + ' ' + typeof fetch + ' ' + typeof std");
        assert_eq!(r.value.as_deref(), Some("undefined undefined undefined"));
    }

    #[test]
    fn a_block_is_plain_code() {
        assert_eq!(
            parse_block("\nconsole.log(1)\n").as_deref(),
            Some("console.log(1)")
        );
        assert_eq!(parse_block("  \n"), None);
    }
}
