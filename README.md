# donny
<p align="center">
  <img src="https://810fh1z8xm.ufs.sh/f/0EUYIx36G3RZS3pfCckb7tJxHGqAU5u2prynkIX64MCWcFhL" width="300"/>
</p>

`donny` is a fast terminal markdown viewer written in Rust. It renders CommonMark with GitHub Flavored Markdown extensions into a scrollable TUI with headings, lists, blockquotes, tables, code fences, syntax highlighting, alerts, footnotes, and other common extensions.

## Usage

```bash
cargo run -- path/to/file.md
```

Release build:

```bash
cargo build --release
./target/release/donny path/to/file.md
```

## Install

Install the CLI into your user cargo bin:

```bash
cargo install --path . --force
```

Add the short alias command:

```bash
ln -sf ~/.cargo/bin/donny ~/.cargo/bin/dn
```

If `~/.cargo/bin` is not already on your `PATH`, add this to `~/.zshrc`:

```bash
export PATH="$HOME/.cargo/bin:$PATH"
```

Then reload your shell:

```bash
source ~/.zshrc
```

After that, both commands work:

```bash
donny README.md
dn README.md
```

## Controls

- `q`, `Esc`, or `Ctrl+C`: quit
- `j` / `k`, arrow keys, or mouse wheel / trackpad scroll: scroll
- `Space` / `PageDown`: page down
- `PageUp`: page up
- `g` / `Home`: top
- `G` / `End`: bottom

## Development

```bash
cargo fmt
cargo test
```
