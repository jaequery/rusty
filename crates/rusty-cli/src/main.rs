//! `rusty`: create, develop, build and run Rusty apps.

mod build;
mod capture;
mod dev;
mod diag;
mod doctor;
mod new;
mod project;
mod routes;
mod tailwind;

use std::process::ExitCode;

use clap::{ArgAction, Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "rusty",
    version,
    about = "Rusty: a Next.js-style web framework for Rust, built for AI agents",
    after_help = "Run `rusty new my-app && cd my-app && rusty dev`, then open http://localhost:3000"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create a new project in ./<name>
    New {
        /// Project directory (and crate) name
        name: String,
        /// Starter template
        #[arg(long, default_value = "minimal")]
        template: String,
    },
    /// Run the dev server with live reload
    Dev {
        /// Port to listen on
        #[arg(long, short, default_value_t = 3000, env = "PORT")]
        port: u16,
        /// Print one JSON event per line (ready, change, build with diagnostics, css, stopping)
        #[arg(long)]
        json: bool,
    },
    /// Build CSS (minified) and a release binary
    Build {
        /// Print a JSON report with coded diagnostics on stdout
        #[arg(long)]
        json: bool,
    },
    /// Print the route table (the same JSON as /_rusty/routes.json with --json)
    Routes {
        /// Print JSON
        #[arg(long)]
        json: bool,
    },
    /// Check the toolchain, Tailwind, project layout, routes and build (read-only); exit 0 or 1
    Doctor {
        /// Print a JSON report
        #[arg(long)]
        json: bool,
    },
    /// Run the release binary from `rusty build`
    Start {
        /// Port to listen on
        #[arg(long, short, default_value_t = 3000, env = "PORT")]
        port: u16,
    },
    /// Save a site's look (screenshots, layout outline, design tokens) to design/refs/<domain>/
    ///
    /// Drives a headless Chrome or Chromium (system install, Playwright's, or RUSTY_CHROME). Never
    /// copies the site's text, images, logos or fonts.
    Capture {
        /// The page to capture, e.g. https://example.com
        url: String,
        /// Print one JSON object (`ok`, `dir`, `files` or `error.code`) instead of text
        #[arg(long)]
        json: bool,
        /// Obey the site's robots.txt (on by default; `--respect-robots=false` to skip)
        #[arg(long, default_value_t = true, action = ArgAction::Set, num_args = 0..=1, default_missing_value = "true")]
        respect_robots: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::New { name, template } => new::run(&name, &template),
        Command::Dev { port, json } => dev::run(port, json),
        Command::Build { json } => build::run(json),
        Command::Routes { json } => routes::run(json),
        Command::Doctor { json } => doctor::run(json),
        Command::Start { port } => build::start(port),
        Command::Capture {
            url,
            json,
            respect_robots,
        } => {
            return capture::main(capture::Options {
                url,
                json,
                respect_robots,
            })
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        // An empty message: the command already reported the failure (e.g. as JSON).
        Err(e) if e.is_empty() => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("rusty: error: {e}");
            if let Some(code) = rusty_build::errors::find_code(&e) {
                if !e.contains("\n  docs: ") {
                    let hint = rusty_build::errors::hint(code);
                    if !hint.is_empty() {
                        eprintln!("  hint: {hint}");
                    }
                    eprintln!("  docs: {}", rusty_build::errors::docs(code));
                }
            }
            ExitCode::FAILURE
        }
    }
}

/// A CLI error: a message, usually starting with a `[RUSTY-Exxx]` code.
pub type Result<T = ()> = std::result::Result<T, String>;
