use std::path::PathBuf;

use anyhow::{Context, Result};

pub mod app;
pub mod markdown;

pub fn run(path: PathBuf) -> Result<()> {
    let source = std::fs::read_to_string(&path)
        .with_context(|| format!("failed to read {}", path.display()))?;
    let mut app = app::App::new(path, source)?;
    app.run()
}
