//! `rusty`: create, develop, build and run Rusty apps.

mod build;
mod capture;
mod dev;
mod new;
mod project;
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
    },
    /// Build CSS (minified) and a release binary
    Build,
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
        Command::Dev { port } => dev::run(port),
        Command::Build => build::run().map(|_| ()),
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
        Err(e) => {
            eprintln!("rusty: error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// A CLI error: a message, usually starting with a `[RUSTY-Exxx]` code.
pub type Result<T = ()> = std::result::Result<T, String>;
