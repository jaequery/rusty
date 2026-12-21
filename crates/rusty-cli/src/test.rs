//! `rusty test [--json] [cargo test args] [-- test binary args]`: builds the tests, runs
//! `cargo test`, and reports every failure as a coded diagnostic.
//!
//! A compile error is reported like `rusty dev` does (`RUSTY-E070` with file:line, `view!`
//! codes, routing codes). A failed test becomes `RUSTY-E130`, or the code its panic message
//! starts with (`RUSTY-E131` snapshot, `RUSTY-E132` response assertion, ...), with the
//! panic's file:line.
//!
//! With `--json`, one JSON object per line, diagnostics in the `rusty dev --json` shape:
//! `{"event":"building","root":..}`, `{"event":"build","ok":false,"diagnostics":[..]}` (then
//! it stops) or `{"event":"build","ok":true,"ms":..}`, one
//! `{"event":"test","name":..,"ok":true|false,"ignored":bool,"diagnostics":[..]}` per test,
//! and `{"event":"done","ok":..,"passed":..,"failed":..,"ignored":..,"ms":..}`.

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::Stdio;
use std::time::Instant;

use serde_json::json;

use crate::diag::{self, Diagnostic};
use crate::project;
use crate::Result;

/// The outcome of one test, as libtest printed it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// `module::test_name`.
    pub name: String,
    /// `ok`, `FAILED` or `ignored`.
    pub result: String,
}

/// What a `cargo test` run printed: every test's outcome and the failures' diagnostics.
#[derive(Debug, Default)]
pub struct Report {
    pub outcomes: Vec<Outcome>,
    /// Test name → its diagnostic.
    pub failures: Vec<(String, Diagnostic)>,
}

pub fn run(json: bool, args: &[String]) -> Result {
    let root = project::root()?;
    let started = Instant::now();
    let emit = |value: serde_json::Value| {
        if json {
            println!("{value}");
        }
    };
    emit(json!({"event": "building", "root": root}));
    if !json {
        eprintln!("rusty test: building the tests of {}", root.display());
    }
    // `cargo test` arguments come before `--`; the rest go to the test binaries.
    let split = args.iter().position(|a| a == "--").unwrap_or(args.len());
    let cargo_args: Vec<&str> = args[..split].iter().map(String::as_str).collect();
    let mut no_run = vec!["--no-run"];
    no_run.extend(&cargo_args);
    let mut cmd = project::cargo_command();
    cmd.current_dir(&root).env("RUSTY_ROOT", &root);
    let build = project::cargo_test_build(cmd, &root, &no_run)?;
    if !build.diagnostics.is_empty() {
        if json {
            emit(
                json!({"event": "build", "ok": false, "diagnostics": diag::to_json(&build.diagnostics)}),
            );
            return Err(String::new());
        }
        let n = build.diagnostics.len();
        return Err(format!(
            "[RUSTY-E023] the tests do not compile ({n} error{})",
            if n == 1 { "" } else { "s" }
        ));
    }
    emit(json!({"event": "build", "ok": true, "ms": started.elapsed().as_millis() as u64}));

    let report = run_tests(&root, args, json)?;
    for o in &report.outcomes {
        let diagnostics: Vec<Diagnostic> = report
            .failures
            .iter()
            .filter(|(name, _)| *name == o.name)
            .map(|(_, d)| d.clone())
            .collect();
        emit(json!({
            "event": "test",
            "name": o.name,
            "ok": o.result != "FAILED",
            "ignored": o.result == "ignored",
            "diagnostics": diag::to_json(&diagnostics),
        }));
    }
    let count = |r: &str| report.outcomes.iter().filter(|o| o.result == r).count();
    let (passed, ignored) = (count("ok"), count("ignored"));
    // A crashed test binary prints no outcome for its tests, only a failure.
    let failed = count("FAILED").max(report.failures.len());
    let ok = failed == 0;
    emit(json!({
        "event": "done",
        "ok": ok,
        "passed": passed,
        "failed": failed,
        "ignored": ignored,
        "ms": started.elapsed().as_millis() as u64,
    }));
    if ok {
        if !json {
            eprintln!("rusty test: {passed} passed, {ignored} ignored");
        }
        return Ok(());
    }
    if json {
        return Err(String::new());
    }
    eprintln!();
    for (name, d) in &report.failures {
        eprintln!("rusty test: `{name}` failed\n{}\n", d.human());
    }
    Err(format!(
        "[RUSTY-E130] {failed} test{} failed, {passed} passed",
        if failed == 1 { "" } else { "s" }
    ))
}

/// Runs `cargo test` (already built), echoing its output unless `json`, and parses it.
fn run_tests(root: &Path, args: &[String], json: bool) -> Result<Report> {
    let mut cmd = project::cargo_command();
    cmd.current_dir(root)
        .env("RUSTY_ROOT", root)
        .arg("test")
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if json {
        // Not a terminal, but make sure: colors would end up in the messages.
        cmd.env("CARGO_TERM_COLOR", "never");
    }
    let mut child = cmd.spawn().map_err(|e| {
        format!("[RUSTY-E021] cannot run cargo: {e}. Install Rust from https://rustup.rs")
    })?;
    let stderr = child.stderr.take().expect("piped stderr");
    let echo_err = std::thread::spawn(move || {
        let mut captured = String::new();
        for line in BufReader::new(stderr)
            .lines()
            .map_while(std::result::Result::ok)
        {
            if !json {
                eprintln!("{line}");
            }
            captured.push_str(&line);
            captured.push('\n');
        }
        captured
    });
    let mut out = String::new();
    let stdout = child.stdout.take().expect("piped stdout");
    for line in BufReader::new(stdout)
        .lines()
        .map_while(std::result::Result::ok)
    {
        if !json {
            println!("{line}");
        }
        out.push_str(&line);
        out.push('\n');
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let captured = echo_err.join().unwrap_or_default();
    let mut report = parse(&out);
    if !status.success() && report.failures.is_empty() {
        // Not a test failure: a crash, a bad argument, ...
        let first = captured
            .lines()
            .chain(out.lines())
            .map(str::trim)
            .find(|l| l.starts_with("error"))
            .unwrap_or("see the cargo test output");
        report.failures.push((
            "cargo test".into(),
            Diagnostic::from_message(&format!("[RUSTY-E130] cargo test failed: {first}")),
        ));
    }
    Ok(report)
}

/// Parses libtest's human output (`test x ... ok`, the `---- x stdout ----` sections).
pub fn parse(output: &str) -> Report {
    let mut report = Report::default();
    let mut section: Option<(String, Vec<&str>)> = None;
    let finish = |section: Option<(String, Vec<&str>)>, report: &mut Report| {
        if let Some((name, lines)) = section {
            report.failures.push((name.clone(), failure(&name, &lines)));
        }
    };
    for line in output.lines() {
        if let Some(name) = line
            .strip_prefix("---- ")
            .and_then(|l| l.strip_suffix(" stdout ----"))
        {
            finish(section.take(), &mut report);
            section = Some((name.to_string(), Vec::new()));
            continue;
        }
        if line == "failures:" || line.starts_with("test result: ") {
            finish(section.take(), &mut report);
            continue;
        }
        if let Some((_, lines)) = section.as_mut() {
            lines.push(line);
            continue;
        }
        if let Some(rest) = line.strip_prefix("test ") {
            if let Some((name, result)) = rest.rsplit_once(" ... ") {
                let result = result.trim();
                let result = if result.starts_with("ignored") {
                    "ignored"
                } else {
                    result
                };
                if matches!(result, "ok" | "FAILED" | "ignored") {
                    report.outcomes.push(Outcome {
                        name: name.trim().to_string(),
                        result: result.to_string(),
                    });
                }
            }
        }
    }
    finish(section, &mut report);
    report
}

/// The diagnostic of one failed test from the lines of its `---- name stdout ----` section.
fn failure(name: &str, lines: &[&str]) -> Diagnostic {
    let panic_at = lines
        .iter()
        .position(|l| l.starts_with("thread '") && l.contains(" panicked at "));
    let (location, message) = match panic_at {
        Some(i) => {
            let line = lines[i];
            let at = &line[line.find(" panicked at ").unwrap_or(0) + " panicked at ".len()..];
            let location = at.trim_end_matches(':').to_string();
            let body: Vec<&str> = lines[i + 1..]
                .iter()
                .copied()
                .take_while(|l| !l.starts_with("note: run with `RUST_BACKTRACE"))
                .collect();
            (Some(location), body.join("\n").trim().to_string())
        }
        // A test returning `Err(..)`: libtest prints the error.
        None => (None, lines.join("\n").trim().to_string()),
    };
    let message = if message.is_empty() {
        "the test failed".to_string()
    } else {
        message
    };
    let mut d = Diagnostic::from_message(&message);
    if rusty_build::errors::find_code(&message).is_none() {
        d.code = "RUSTY-E130".into();
    }
    d.message = format!("{name}: {}", d.message);
    if let Some(location) = location {
        let mut parts = location.rsplitn(3, ':');
        let column = parts.next().and_then(|c| c.parse().ok());
        let line = parts.next().and_then(|l| l.parse().ok());
        match (parts.next(), line, column) {
            (Some(file), Some(line), Some(column)) => {
                d.file = Some(file.to_string());
                d.line = Some(line);
                d.column = Some(column);
            }
            _ => d.file = Some(location),
        }
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    const OUTPUT: &str = "
running 4 tests
test home_page ... ok
test slow ... ignored, needs a network
test snapshot_of_about ... FAILED
test api::create ... FAILED

failures:

---- snapshot_of_about stdout ----
rusty: some log line

thread 'snapshot_of_about' (13115) panicked at tests/app.rs:21:5:
[RUSTY-E131] snapshot tests/snapshots/app__snapshot_of_about.snap.html does not match (- snapshot, + now):
  - <h1>
  + <h2>
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- api::create stdout ----

thread 'api::create' panicked at tests/app.rs:40:9:
assertion `left == right` failed
  left: 1
 right: 2


failures:
    api::create
    snapshot_of_about

test result: FAILED. 1 passed; 2 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.01s
";

    #[test]
    fn parses_outcomes_and_failures() {
        let report = parse(OUTPUT);
        let results: Vec<(&str, &str)> = report
            .outcomes
            .iter()
            .map(|o| (o.name.as_str(), o.result.as_str()))
            .collect();
        assert_eq!(
            results,
            [
                ("home_page", "ok"),
                ("slow", "ignored"),
                ("snapshot_of_about", "FAILED"),
                ("api::create", "FAILED")
            ]
        );
        assert_eq!(report.failures.len(), 2);
        let (name, snap) = &report.failures[0];
        assert_eq!(name, "snapshot_of_about");
        assert_eq!(snap.code, "RUSTY-E131");
        assert_eq!(snap.location().as_deref(), Some("tests/app.rs:21:5"));
        assert!(
            snap.message
                .starts_with("snapshot_of_about: snapshot tests/snapshots/"),
            "{}",
            snap.message
        );
        assert!(
            snap.message.ends_with("  - <h1>\n  + <h2>"),
            "{}",
            snap.message
        );
        let (name, plain) = &report.failures[1];
        assert_eq!(name, "api::create");
        assert_eq!(plain.code, "RUSTY-E130");
        assert_eq!(plain.location().as_deref(), Some("tests/app.rs:40:9"));
        assert_eq!(
            plain.message,
            "api::create: assertion `left == right` failed\n  left: 1\n right: 2"
        );
        // The JSON shape is the one `rusty dev --json` uses.
        let j = plain.to_json();
        assert_eq!(j["docs"], "AGENTS.md#rusty-e130");
        assert_eq!(j["line"], 40);
        assert!(!j["hint"].as_str().unwrap().is_empty());
    }

    #[test]
    fn a_test_returning_err_has_no_location() {
        let report = parse("---- t stdout ----\nError: Bad(\"x\")\n\nfailures:\n    t\n");
        assert_eq!(report.failures[0].1.message, "t: Error: Bad(\"x\")");
        assert_eq!(report.failures[0].1.file, None);
    }
}
