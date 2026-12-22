//! `rusty`: create, develop, build and run Rusty apps.

mod build;
mod bundles;
mod capture;
mod db;
mod dev;
mod diag;
mod docker;
mod doctor;
mod esbuild;
mod hosting;
mod hot;
mod images;
mod islands;
mod js;
mod new;
mod npm;
mod project;
mod release;
mod routes;
mod speed;
mod tailwind;
mod test;
mod workers;

use std::process::ExitCode;

use clap::{ArgAction, Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(
    name = "rusty",
    version = env!("RUSTY_LONG_VERSION"),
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
        /// Starter template: minimal, blog, api-sqlite or i18n
        #[arg(long, default_value = "minimal")]
        template: String,
    },
    /// For Rusty itself: rebuild the prebuilt Worker bundles `rusty new` ships
    #[command(hide = true)]
    TemplateBundles {
        /// Only the named templates (default: all)
        templates: Vec<String>,
        /// Build nothing; fail when a bundle does not match its template or this version
        #[arg(long)]
        check: bool,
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
    /// Build CSS (minified), JS bundles (js/), islands (WASM) and a release binary, or a Cloudflare Worker with `--target workers`
    Build {
        /// What to build for: the native server, or Cloudflare Workers (wasm32)
        #[arg(long, value_enum, default_value_t = Target::Native)]
        target: Target,
        /// Print a JSON report with coded diagnostics on stdout (native target)
        #[arg(long)]
        json: bool,
        /// Also write the whole app as static files (HTML, Markdown twins, 404.html, assets) for any file server
        #[arg(long = "static")]
        static_export: bool,
        /// With --static: the output folder (replaced)
        #[arg(long, default_value = "dist", requires = "static_export")]
        out: std::path::PathBuf,
        /// With --static: write /docs/intro as docs/intro/index.html instead of docs/intro.html
        #[arg(long, requires = "static_export")]
        trailing_slash: bool,
        /// With --static: the Host header pages are rendered with (for absolute URLs)
        #[arg(long, default_value = "localhost", requires = "static_export")]
        host: String,
        /// Do not rebuild a committed deploy/ (the Worker bundle) that is out of date
        #[arg(long)]
        no_bundle: bool,
        /// With `--target workers`: only the quick, unoptimized build `rusty preview` serves (.rusty/preview/; deploy/ is left alone)
        #[arg(long)]
        preview: bool,
    },
    /// Run the app's tests (`cargo test`) and report failures as coded diagnostics
    ///
    /// Arguments go to `cargo test`: `rusty test home_page`, `rusty test --test app -- --nocapture`.
    /// Write tests with `rusty::test` (feature `test`); RUSTY_UPDATE_SNAPSHOTS=1 accepts new snapshots.
    Test {
        /// Print one JSON event per line (building, build, test, done) with coded diagnostics
        #[arg(long)]
        json: bool,
        /// Arguments for `cargo test` (a name filter, `--test app`, `-- --nocapture`)
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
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
        /// Check only the rules of a host instead: the Worker bundle, its size, wrangler.jsonc, migrations, cookies
        #[arg(long, value_enum)]
        hosting: Option<doctor::Hosting>,
    },
    /// Print the `docker build` and `docker run` commands for the project's Dockerfile
    Docker {
        /// Print JSON: `image`, `build`, `run`, `rusty_src`
        #[arg(long)]
        json: bool,
    },
    /// Add npm packages for the browser (package.json + lockfile, via npm, pnpm or bun)
    ///
    /// Import them from entries in js/ and mount those with <JsIsland module=".." /> in a page.
    Add {
        /// Packages: `name` or `name@version`
        #[arg(required = true)]
        packages: Vec<String>,
    },
    /// Remove npm packages added with `rusty add`
    Remove {
        /// Package names
        #[arg(required = true)]
        packages: Vec<String>,
    },
    /// Run the release binary from `rusty build`
    Start {
        /// Port to listen on
        #[arg(long, short, default_value_t = 3000, env = "PORT")]
        port: u16,
    },
    /// Build for Workers and run it locally with `wrangler dev` and a local D1
    Preview {
        /// Runtime to preview (only `workers`; use `rusty start` for native)
        #[arg(long, value_enum, default_value_t = Target::Workers)]
        target: Target,
        /// Port to listen on
        #[arg(long, short, default_value_t = 8787)]
        port: u16,
    },
    /// The app's database (`rusty::db`)
    Db {
        #[command(subcommand)]
        command: DbCommand,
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

#[derive(Subcommand)]
enum DbCommand {
    /// Apply new `migrations/*.sql` files, in name order, to the native SQLite database
    Migrate,
    /// Add a migration creating the `rusty_sessions` table (for `RUSTY_SESSION_STORE=db`)
    AddSessions,
}

/// A build target.
#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Target {
    /// The tokio + hyper server (`rusty start`, Docker)
    Native,
    /// Cloudflare Workers (wasm32, workers-rs), as Fredrin hosting runs it
    Workers,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::New { name, template } => new::run(&name, &template),
        Command::TemplateBundles { templates, check } => bundles::run(&templates, check),
        Command::Dev { port, json } => dev::run(port, json),
        Command::Build {
            target: Target::Native,
            preview: true,
            ..
        } => Err("[RUSTY-E085] `--preview` is a Workers build: add `--target workers`".into()),
        Command::Build {
            target: Target::Native,
            json,
            static_export,
            out,
            trailing_slash,
            host,
            no_bundle,
            ..
        } => build::run(
            json,
            !no_bundle,
            static_export.then_some(build::StaticExport {
                out,
                trailing_slash,
                host,
            }),
        ),
        Command::Build {
            target: Target::Workers,
            static_export: true,
            ..
        } => Err(
            "[RUSTY-E121] `--static` writes plain files; it does not combine with `--target workers`"
                .into(),
        ),
        Command::Build {
            target: Target::Workers,
            json: false,
            preview,
            ..
        } => {
            if preview {
                project::root().and_then(|root| workers::build_preview(&root))
            } else {
                workers::build().map(|_| ())
            }
        }
        Command::Build {
            target: Target::Workers,
            json: true,
            ..
        } => Err("`--json` is not supported with `--target workers` yet".into()),
        Command::Test { json, args } => test::run(json, &args),
        Command::Routes { json } => routes::run(json),
        Command::Doctor { json, hosting } => doctor::run(json, hosting),
        Command::Docker { json } => docker::run(json),
        Command::Add { packages } => npm::add(&packages),
        Command::Remove { packages } => npm::remove(&packages),
        Command::Start { port } => build::start(port),
        Command::Preview {
            target: Target::Workers,
            port,
        } => workers::preview(port),
        Command::Preview {
            target: Target::Native,
            ..
        } => Err(
            "[RUSTY-E085] `rusty preview` runs the Workers build; for native, run `rusty build` then `rusty start`"
                .into(),
        ),
        Command::Db {
            command: DbCommand::Migrate,
        } => db::migrate(),
        Command::Db {
            command: DbCommand::AddSessions,
        } => db::add_sessions(),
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
