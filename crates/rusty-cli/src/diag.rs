//! Coded diagnostics: every error the CLI reports, with its `RUSTY-*` code, the file and
//! line, a hint and a docs anchor. Printed for people, or as JSON for `--json`.

use rusty_build::errors;
use serde_json::{json, Value};

/// One problem, ready to print or serialize.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// Stable code: `RUSTY-E070`.
    pub code: String,
    /// What is wrong.
    pub message: String,
    /// File relative to the project, when known.
    pub file: Option<String>,
    /// 1-based line, when known.
    pub line: Option<usize>,
    /// 1-based column, when known.
    pub column: Option<usize>,
    /// The compiler's own code (`E0308`) for compile errors.
    pub rustc_code: Option<String>,
}

impl Diagnostic {
    /// A diagnostic from a CLI error message such as `[RUSTY-E020] no Rusty project here`.
    pub fn from_message(message: &str) -> Self {
        let code = errors::find_code(message)
            .unwrap_or("RUSTY-E023")
            .to_string();
        Diagnostic {
            message: strip_code(message, &code),
            code,
            file: None,
            line: None,
            column: None,
            rustc_code: None,
        }
    }

    /// From a routing error found by `rusty-build`.
    pub fn from_build_error(e: &rusty_build::BuildError) -> Self {
        Diagnostic {
            code: e.code.to_string(),
            message: e.message.clone(),
            file: Some(e.file.clone()),
            line: (e.line > 0).then_some(e.line),
            column: None,
            rustc_code: None,
        }
    }

    /// From one line a failed build script printed: `error: [RUSTY-E005] app/x/page.rs:3: message`
    /// (the format of `rusty_build::BuildError`).
    pub fn from_build_script_line(line: &str) -> Option<Self> {
        let rest = line.trim().strip_prefix("error: [")?;
        let (code, rest) = rest.split_once("] ")?;
        if errors::find_code(&format!("[{code}]")) != Some(code) {
            return None;
        }
        let (location, message) = rest.split_once(": ")?;
        let (file, line) = match location.rsplit_once(':') {
            Some((f, l)) if l.chars().all(|c| c.is_ascii_digit()) && !l.is_empty() => {
                (f.to_string(), l.parse().ok())
            }
            _ => (location.to_string(), None),
        };
        Some(Diagnostic {
            code: code.to_string(),
            message: message.to_string(),
            file: Some(file),
            line,
            column: None,
            rustc_code: None,
        })
    }

    /// From a `compiler-message` of `cargo --message-format=json`. Only errors; paths under
    /// `root_prefix` (the project root plus a separator) become relative.
    pub fn from_rustc(message: &Value, root_prefix: &str) -> Option<Self> {
        if message["level"].as_str() != Some("error") {
            return None;
        }
        let spans = message["spans"].as_array()?;
        let span = spans
            .iter()
            .find(|s| s["is_primary"].as_bool() == Some(true))
            .or_else(|| spans.first())?;
        let text = message["message"].as_str().unwrap_or("compile error");
        // `view!` and `#[component]` errors carry their own RUSTY-V code.
        let code = errors::find_code(text).unwrap_or("RUSTY-E070").to_string();
        let file = span["file_name"].as_str().unwrap_or("");
        Some(Diagnostic {
            message: strip_code(text, &code),
            file: Some(file.strip_prefix(root_prefix).unwrap_or(file).to_string()),
            line: span["line_start"].as_u64().map(|l| l as usize),
            column: span["column_start"].as_u64().map(|c| c as usize),
            rustc_code: message["code"]["code"].as_str().map(str::to_string),
            code,
        })
    }

    /// How to fix it.
    pub fn hint(&self) -> &'static str {
        errors::hint(&self.code)
    }

    /// `AGENTS.md#rusty-e070`.
    pub fn docs(&self) -> String {
        errors::docs(&self.code)
    }

    /// `app/page.rs:10:23`, or just the file, or nothing.
    pub fn location(&self) -> Option<String> {
        let file = self.file.as_ref()?;
        Some(match (self.line, self.column) {
            (Some(l), Some(c)) => format!("{file}:{l}:{c}"),
            (Some(l), None) => format!("{file}:{l}"),
            _ => file.clone(),
        })
    }

    /// Three lines for people: the coded headline, the hint and the docs anchor.
    pub fn human(&self) -> String {
        let mut head = format!("[{}]", self.code);
        if let Some(loc) = self.location() {
            head.push_str(&format!(" {loc}:"));
        }
        head.push_str(&format!(" {}", self.message));
        if let Some(rc) = &self.rustc_code {
            head.push_str(&format!(" (rustc {rc})"));
        }
        let mut out = head;
        if !self.hint().is_empty() {
            out.push_str(&format!("\n  hint: {}", self.hint()));
        }
        out.push_str(&format!("\n  docs: {}", self.docs()));
        out
    }

    /// The JSON form used by `--json` output.
    pub fn to_json(&self) -> Value {
        json!({
            "code": self.code,
            "message": self.message,
            "file": self.file,
            "line": self.line,
            "column": self.column,
            "rustc_code": self.rustc_code,
            "hint": self.hint(),
            "docs": self.docs(),
        })
    }
}

/// The JSON array of `diagnostics`.
pub fn to_json(diagnostics: &[Diagnostic]) -> Value {
    Value::Array(diagnostics.iter().map(Diagnostic::to_json).collect())
}

/// Removes a leading `[CODE] ` from a message.
fn strip_code(message: &str, code: &str) -> String {
    let tag = format!("[{code}]");
    match message.find(&tag) {
        Some(0) => message[tag.len()..].trim_start().to_string(),
        _ => message.to_string(),
    }
}

/// Coded diagnostics from the stderr of a failed build (build-script errors), without duplicates.
pub fn from_stderr(stderr: &str) -> Vec<Diagnostic> {
    let mut out: Vec<Diagnostic> = Vec::new();
    for line in stderr.lines() {
        if let Some(d) = Diagnostic::from_build_script_line(line) {
            if !out.contains(&d) {
                out.push(d);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rustc_errors_get_rusty_e050_with_file_and_line() {
        let msg = json!({
            "level": "error",
            "message": "mismatched types",
            "code": { "code": "E0308" },
            "spans": [
                { "file_name": "/p/demo/app/page.rs", "line_start": 10, "column_start": 23, "is_primary": true }
            ]
        });
        let d = Diagnostic::from_rustc(&msg, "/p/demo/").unwrap();
        assert_eq!(d.code, "RUSTY-E070");
        assert_eq!(d.location().as_deref(), Some("app/page.rs:10:23"));
        assert_eq!(d.rustc_code.as_deref(), Some("E0308"));
        assert!(d.human().starts_with(
            "[RUSTY-E070] app/page.rs:10:23: mismatched types (rustc E0308)\n  hint: "
        ));
        let j = d.to_json();
        assert_eq!(j["docs"], "AGENTS.md#rusty-e070");
        assert_eq!(j["line"], 10);
    }

    #[test]
    fn view_errors_keep_their_code() {
        let msg = json!({
            "level": "error",
            "message": "[RUSTY-V002] unexpected `Hello` in view!",
            "code": null,
            "spans": [{ "file_name": "app/page.rs", "line_start": 4, "column_start": 9, "is_primary": true }]
        });
        let d = Diagnostic::from_rustc(&msg, "/p/").unwrap();
        assert_eq!(d.code, "RUSTY-V002");
        assert_eq!(d.message, "unexpected `Hello` in view!");
        // Warnings and span-less summaries are not diagnostics.
        assert!(
            Diagnostic::from_rustc(&json!({"level":"warning","message":"x","spans":[{}]}), "")
                .is_none()
        );
        assert!(Diagnostic::from_rustc(
            &json!({"level":"error","message":"aborting","spans":[]}),
            ""
        )
        .is_none());
    }

    #[test]
    fn parses_build_script_errors() {
        let stderr = "  --- stderr\n  error: [RUSTY-E005] app/[b]/page.rs: route `/:b` conflicts with `/:a` from app/[a]/page.rs; rename one of the folders\n  hint: x\nerror: [RUSTY-E004] app/page.rs:2: `fn page` must be public\nerror: [RUSTY-E004] app/page.rs:2: `fn page` must be public\n";
        let ds = from_stderr(stderr);
        assert_eq!(ds.len(), 2);
        assert_eq!(ds[0].code, "RUSTY-E005");
        assert_eq!(ds[0].file.as_deref(), Some("app/[b]/page.rs"));
        assert_eq!(ds[0].line, None);
        assert_eq!(ds[1].location().as_deref(), Some("app/page.rs:2"));
    }

    #[test]
    fn cli_messages_keep_their_code() {
        let d = Diagnostic::from_message("[RUSTY-E024] no release build: run `rusty build` first");
        assert_eq!(d.code, "RUSTY-E024");
        assert_eq!(d.message, "no release build: run `rusty build` first");
        assert!(!d.hint().is_empty());
    }
}
