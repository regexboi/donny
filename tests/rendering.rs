use donny::markdown::render_markdown;

#[test]
fn renders_fixture_without_exceeding_viewport_width() {
    let source = include_str!("../fixtures/kitchen-sink.md");
    let rendered = render_markdown(source, 72).expect("fixture renders");

    assert!(rendered.line_count() > 20);
    assert!(rendered.max_line_width() <= 72);
}

#[test]
fn preserves_key_markdown_features_in_fixture_output() {
    let source = include_str!("../fixtures/kitchen-sink.md");
    let rendered = render_markdown(source, 72).expect("fixture renders");
    let plain = rendered.plain_text();

    assert!(plain.contains("Donny Kitchen Sink"));
    assert!(plain.contains("nested bullet"));
    assert!(plain.contains("1. ordered"));
    assert!(plain.contains("[x] shipped"));
    assert!(plain.contains(": Description details"));
    assert!(plain.contains("docs/start"));
    assert!(plain.contains("```rust"));
    assert!(plain.contains("e^{i\\pi} + 1 = 0"));
    assert!(plain.contains("[!WARNING] Heads up"));
    assert!(plain.contains("Footnote content lives here."));
}

#[test]
fn matches_kitchen_sink_snapshot() {
    let source = include_str!("../fixtures/kitchen-sink.md");
    let rendered = render_markdown(source, 72).expect("fixture renders");
    let expected = include_str!("snapshots/kitchen-sink-72.txt");

    assert_eq!(rendered.plain_text().trim_end(), expected.trim_end());
}
