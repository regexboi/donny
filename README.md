# donny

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
