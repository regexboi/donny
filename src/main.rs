use std::path::PathBuf;

use clap::Parser;

#[derive(Debug, Parser)]
#[command(name = "donny", about = "A fast terminal markdown viewer")]
struct Cli {
    /// Markdown file to render.
    path: PathBuf,
}

fn main() {
    let cli = Cli::parse();

    if let Err(err) = donny::run(cli.path) {
        eprintln!("error: {err:#}");
        std::process::exit(1);
    }
}
