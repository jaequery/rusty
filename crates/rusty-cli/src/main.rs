//! `rusty`: create, develop, build and run Rusty apps.

mod build;
mod dev;
mod new;
mod project;
mod tailwind;

use std::process::ExitCode;

use clap::{Parser, Subcommand};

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
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::New { name, template } => new::run(&name, &template),
        Command::Dev { port } => dev::run(port),
        Command::Build => build::run().map(|_| ()),
        Command::Start { port } => build::start(port),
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
