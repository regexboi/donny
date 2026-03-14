# Donny v1 Plan

## Scope Decisions

- [x] Confirm v1 implementation language is Rust.
- [x] Freeze markdown target as CommonMark + GitHub Flavored Markdown (GFM).
- [x] Define which extensions are in v1 vs explicitly out of scope.
- [x] Define CLI contract: `donny path/to/file.md`.
- [x] Define v1 non-goals: editing, image rendering, full HTML/CSS rendering.

## Project Setup

- [x] Initialize Rust binary crate for `donny`.
- [x] Set up dependencies:
  - [x] `clap`
  - [x] `ratatui`
  - [x] `crossterm`
  - [x] `comrak`
  - [x] `syntect`
  - [x] `unicode-width`
  - [x] `unicode-segmentation`
  - [x] `anyhow` or `thiserror`
- [x] Set up formatting, linting, and test commands.
- [x] Add a small markdown fixture corpus for development and tests.

## Core Architecture

- [x] Define internal document/render model between markdown AST and terminal UI.
- [x] Decide file loading strategy for small vs large files.
- [x] Design layout caching strategy keyed by terminal width.
- [x] Design render pipeline to draw only visible rows.
- [x] Define theme/styling system for headings, tables, code blocks, links, and quotes.

## CLI + App Shell

- [x] Implement CLI argument parsing.
- [x] Implement file open/read/error handling.
- [x] Add startup path validation and friendly terminal errors.
- [x] Build base TUI app shell with event loop, resize handling, and quit flow.

## Markdown Parsing

- [x] Parse markdown with `comrak` using CommonMark + GFM options.
- [x] Verify support for:
  - [x] headings
  - [x] paragraphs
  - [x] emphasis / strong / strikethrough
  - [x] inline code
  - [x] links / autolinks
  - [x] blockquotes
  - [x] ordered and unordered lists
  - [x] nested lists
  - [x] task lists
  - [x] fenced and indented code blocks
  - [x] thematic breaks
  - [x] tables
  - [x] raw HTML passthrough policy

## Terminal Rendering

- [x] Render headings with distinct typography/styling.
- [x] Render wrapped paragraphs with correct unicode width handling.
- [x] Render nested lists with clean indentation rules.
- [x] Render blockquotes with visible structure.
- [x] Render code blocks with padding and visual separation.
- [x] Add syntax highlighting for fenced code blocks.
- [x] Render tables with alignment and width management.
- [x] Render links in a visually distinct way.
- [x] Render task list states clearly.
- [x] Handle overflow and narrow terminal widths gracefully.

## Navigation + Interaction

- [x] Implement vertical scrolling.
- [x] Implement page up/down and jump to top/bottom.
- [x] Preserve smooth behavior on large documents.
- [x] Recompute layout on terminal resize.
- [x] Decide whether `/search` is in v1 or deferred.

## Performance

- [ ] Benchmark parse, layout, and render time on large markdown files.
- [ ] Cache highlighted code blocks.
- [x] Avoid full rerender/reflow on every input event.
- [ ] Test large file behavior and memory usage.
- [ ] Set performance targets for startup and scroll latency.

## Testing

- [x] Add parser/renderer tests against representative markdown fixtures.
- [x] Add snapshot tests for terminal output/layout.
- [x] Add edge-case fixtures for nested blocks, unicode, and long lines.
- [x] Add regression tests for tables and code fences.
- [x] Validate behavior across different terminal widths.

## Packaging

- [x] Finalize binary name and versioning.
- [x] Add README usage instructions.
- [x] Add installation instructions.
- [x] Verify `cargo build --release` output and startup behavior.
- [ ] Decide on release/distribution approach.

## Nice-to-Haves After v1

- [ ] Theme selection.
- [ ] Search.
- [ ] Table-of-contents navigation.
- [ ] Link selection/opening.
- [ ] Alternate pager-style keybindings.
