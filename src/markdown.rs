use std::sync::OnceLock;

use anyhow::Result;
use comrak::{
    Arena, Options,
    nodes::{
        AlertType, AstNode, ListType, NodeAlert, NodeCode, NodeCodeBlock, NodeFootnoteDefinition,
        NodeHeading, NodeHtmlBlock, NodeLink, NodeList, NodeMath, NodeValue, NodeWikiLink,
        TableAlignment,
    },
    parse_document,
};
use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
};
use syntect::{
    easy::HighlightLines,
    highlighting::{Theme, ThemeSet},
    parsing::SyntaxSet,
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Debug)]
pub struct RenderedSpan {
    content: String,
    style: Style,
}

#[derive(Clone, Debug)]
pub struct RenderedLine {
    spans: Vec<RenderedSpan>,
}

#[derive(Clone, Debug)]
pub struct RenderedDocument {
    lines: Vec<RenderedLine>,
}

impl RenderedDocument {
    pub fn to_text(&self) -> Text<'static> {
        let lines = self
            .lines
            .iter()
            .map(|line| {
                let spans = line
                    .spans
                    .iter()
                    .map(|span| Span::styled(span.content.clone(), span.style))
                    .collect::<Vec<_>>();
                Line::from(spans)
            })
            .collect::<Vec<_>>();
        Text::from(lines)
    }

    pub fn plain_text(&self) -> String {
        self.lines
            .iter()
            .map(|line| {
                line.spans
                    .iter()
                    .map(|span| span.content.as_str())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    pub fn max_line_width(&self) -> usize {
        self.lines
            .iter()
            .map(|line| {
                line.spans
                    .iter()
                    .map(|span| UnicodeWidthStr::width(span.content.as_str()))
                    .sum::<usize>()
            })
            .max()
            .unwrap_or(0)
    }
}

#[derive(Clone)]
enum InlineToken {
    Text { content: String, style: Style },
    HardBreak,
}

#[derive(Clone, Default)]
struct BlockContext {
    prefix: String,
}

pub fn render_markdown(source: &str, width: usize) -> Result<RenderedDocument> {
    let arena = Arena::new();
    let root = parse_document(&arena, source, &markdown_options());
    let mut renderer = Renderer::new(width.max(20));
    renderer.render_children(root, BlockContext::default());
    renderer.trim_trailing_blank_lines();
    Ok(RenderedDocument {
        lines: renderer.lines,
    })
}

struct Renderer {
    width: usize,
    lines: Vec<RenderedLine>,
}

impl Renderer {
    fn new(width: usize) -> Self {
        Self {
            width,
            lines: Vec::new(),
        }
    }

    fn render_children<'a>(&mut self, node: &'a AstNode<'a>, context: BlockContext) {
        for child in node.children() {
            self.render_block(child, context.clone());
        }
    }

    fn render_block<'a>(&mut self, node: &'a AstNode<'a>, context: BlockContext) {
        match &node.data.borrow().value {
            NodeValue::Document => self.render_children(node, context),
            NodeValue::FrontMatter(front_matter) => {
                self.push_block_gap();
                let marker = "--- front matter ---".to_string();
                self.push_line(vec![RenderedSpan {
                    content: format!("{}{}", context.prefix, marker),
                    style: dim_style(),
                }]);
                for line in front_matter.lines() {
                    self.push_line(vec![RenderedSpan {
                        content: format!("{}{}", context.prefix, line),
                        style: dim_style(),
                    }]);
                }
            }
            NodeValue::Heading(heading) => self.render_heading(node, context, heading),
            NodeValue::Paragraph => {
                self.render_inline_block(node, &context.prefix, &context.prefix, base_style())
            }
            NodeValue::BlockQuote | NodeValue::MultilineBlockQuote(_) => {
                self.push_block_gap();
                let mut quoted = context.clone();
                quoted.prefix.push_str("| ");
                self.render_children(node, quoted);
            }
            NodeValue::List(list) => self.render_list(node, context, list),
            NodeValue::DescriptionList | NodeValue::DescriptionItem(_) => {
                self.render_children(node, context)
            }
            NodeValue::DescriptionTerm => {
                self.render_inline_block(node, &context.prefix, &context.prefix, heading_style(4))
            }
            NodeValue::DescriptionDetails => self.render_description_details(node, context),
            NodeValue::CodeBlock(code_block) => self.render_code_block(context, code_block),
            NodeValue::HtmlBlock(html) => self.render_html_block(context, html),
            NodeValue::ThematicBreak => self.render_rule(context),
            NodeValue::Table(table) => self.render_table(node, context, &table.alignments),
            NodeValue::FootnoteDefinition(def) => self.render_footnote(node, context, def),
            NodeValue::Alert(alert) => self.render_alert(node, context, alert),
            _ => {
                if node.first_child().is_some() {
                    self.render_children(node, context);
                }
            }
        }
    }

    fn render_heading<'a>(
        &mut self,
        node: &'a AstNode<'a>,
        context: BlockContext,
        heading: &NodeHeading,
    ) {
        self.push_block_gap();
        let style = heading_style(heading.level);
        self.render_inline_block(node, &context.prefix, &context.prefix, style);
    }

    fn render_list<'a>(&mut self, node: &'a AstNode<'a>, context: BlockContext, list: &NodeList) {
        self.push_block_gap();
        let mut index = list.start;

        for item in node.children() {
            if let NodeValue::TaskItem(checked) = &item.data.borrow().value {
                self.render_task_item(item, &context, *checked, list.tight);
            } else {
                let marker = match list.list_type {
                    ListType::Bullet => "- ".to_string(),
                    ListType::Ordered => format!("{index}. "),
                };
                self.render_list_item(item, &context, &marker, list.tight);
            }
            if matches!(list.list_type, ListType::Ordered) {
                index += 1;
            }
        }
    }

    fn render_list_item<'a>(
        &mut self,
        item: &'a AstNode<'a>,
        context: &BlockContext,
        marker: &str,
        tight: bool,
    ) {
        let child_prefix = format!("{}{}", context.prefix, " ".repeat(marker.chars().count()));
        let first_prefix = format!("{}{}", context.prefix, marker);
        let mut first_block = true;

        for child in item.children() {
            match &child.data.borrow().value {
                NodeValue::Paragraph if first_block => {
                    self.render_inline_block(child, &first_prefix, &child_prefix, base_style());
                }
                NodeValue::Paragraph => {
                    self.render_inline_block(child, &child_prefix, &child_prefix, base_style());
                }
                NodeValue::TaskItem(checked) if first_block => {
                    let task_marker = if checked.is_some() { "[x] " } else { "[ ] " };
                    let task_prefix = format!("{}{}", context.prefix, task_marker);
                    let task_child = format!(
                        "{}{}",
                        context.prefix,
                        " ".repeat(task_marker.chars().count())
                    );
                    self.render_inline_block(child, &task_prefix, &task_child, base_style());
                }
                _ => {
                    if first_block {
                        self.push_line(vec![RenderedSpan {
                            content: first_prefix.clone(),
                            style: list_marker_style(),
                        }]);
                    }
                    let nested = BlockContext {
                        prefix: child_prefix.clone(),
                    };
                    self.render_block(child, nested);
                }
            }

            if !tight {
                self.push_blank_line();
            }
            first_block = false;
        }

        if tight && !self.last_line_is_blank() {
            self.push_blank_line();
        }
    }

    fn render_task_item<'a>(
        &mut self,
        item: &'a AstNode<'a>,
        context: &BlockContext,
        checked: Option<char>,
        tight: bool,
    ) {
        let marker = if checked.is_some() { "[x] " } else { "[ ] " };
        let child_prefix = format!("{}{}", context.prefix, " ".repeat(marker.chars().count()));
        let first_prefix = format!("{}{}", context.prefix, marker);
        let mut first_block = true;

        for child in item.children() {
            match &child.data.borrow().value {
                NodeValue::Paragraph if first_block => {
                    self.render_inline_block(child, &first_prefix, &child_prefix, base_style());
                }
                NodeValue::Paragraph => {
                    self.render_inline_block(child, &child_prefix, &child_prefix, base_style());
                }
                _ => {
                    let nested = BlockContext {
                        prefix: child_prefix.clone(),
                    };
                    self.render_block(child, nested);
                }
            }

            if !tight {
                self.push_blank_line();
            }
            first_block = false;
        }

        if tight && !self.last_line_is_blank() {
            self.push_blank_line();
        }
    }

    fn render_code_block(&mut self, context: BlockContext, code_block: &NodeCodeBlock) {
        self.push_block_gap();
        let language = code_fence_language(code_block);
        let header = if language.is_empty() {
            "```".to_string()
        } else {
            format!("```{}", language)
        };
        self.push_line(vec![RenderedSpan {
            content: format!("{}{}", context.prefix, header),
            style: code_frame_style(),
        }]);

        let syntax_set = syntax_set();
        let syntax = syntax_set
            .find_syntax_by_token(&language)
            .unwrap_or_else(|| syntax_set.find_syntax_plain_text());
        let mut highlighter = HighlightLines::new(syntax, syntax_theme());
        let code = &code_block.literal;

        for line in code.lines() {
            let highlighted = highlighter
                .highlight_line(line, syntax_set)
                .unwrap_or_default();
            let mut spans = vec![RenderedSpan {
                content: format!("{}| ", context.prefix),
                style: code_frame_style(),
            }];
            if highlighted.is_empty() {
                spans.push(RenderedSpan {
                    content: String::new(),
                    style: code_text_style(),
                });
            } else {
                for (style, text) in highlighted {
                    spans.push(RenderedSpan {
                        content: text.to_string(),
                        style: syntect_style(style).patch(code_text_style()),
                    });
                }
            }
            self.push_line(spans);
        }

        self.push_line(vec![RenderedSpan {
            content: format!("{}{}", context.prefix, "```"),
            style: code_frame_style(),
        }]);
    }

    fn render_description_details<'a>(&mut self, node: &'a AstNode<'a>, context: BlockContext) {
        self.push_block_gap();
        let first_prefix = format!("{}: ", context.prefix);
        let rest_prefix = format!("{}  ", context.prefix);
        let mut first_block = true;

        for child in node.children() {
            match &child.data.borrow().value {
                NodeValue::Paragraph if first_block => {
                    self.render_inline_block(child, &first_prefix, &rest_prefix, base_style())
                }
                NodeValue::Paragraph => {
                    self.render_inline_block(child, &rest_prefix, &rest_prefix, base_style())
                }
                _ => {
                    let nested = BlockContext {
                        prefix: rest_prefix.clone(),
                    };
                    self.render_block(child, nested);
                }
            }
            first_block = false;
        }
    }

    fn render_alert<'a>(
        &mut self,
        node: &'a AstNode<'a>,
        context: BlockContext,
        alert: &NodeAlert,
    ) {
        self.push_block_gap();
        let title = alert
            .title
            .clone()
            .unwrap_or_else(|| alert.alert_type.default_title());
        let label = match alert.alert_type {
            AlertType::Note => "NOTE",
            AlertType::Tip => "TIP",
            AlertType::Important => "IMPORTANT",
            AlertType::Warning => "WARNING",
            AlertType::Caution => "CAUTION",
        };
        self.push_line(vec![RenderedSpan {
            content: format!("{}[!{label}] {title}", context.prefix),
            style: alert_style(alert.alert_type),
        }]);

        let nested = BlockContext {
            prefix: format!("{}! ", context.prefix),
        };
        self.render_children(node, nested);
    }

    fn render_html_block(&mut self, context: BlockContext, html: &NodeHtmlBlock) {
        self.push_block_gap();
        for line in html.literal.lines() {
            self.push_line(vec![RenderedSpan {
                content: format!("{}{}", context.prefix, line),
                style: html_style(),
            }]);
        }
    }

    fn render_rule(&mut self, context: BlockContext) {
        self.push_block_gap();
        let available = self
            .width
            .saturating_sub(display_width(&context.prefix))
            .max(3);
        self.push_line(vec![RenderedSpan {
            content: format!("{}{}", context.prefix, "-".repeat(available)),
            style: rule_style(),
        }]);
    }

    fn render_footnote<'a>(
        &mut self,
        node: &'a AstNode<'a>,
        context: BlockContext,
        definition: &NodeFootnoteDefinition,
    ) {
        self.push_block_gap();
        self.push_line(vec![RenderedSpan {
            content: format!("{}[^{}]", context.prefix, definition.name),
            style: heading_style(4),
        }]);

        let nested = BlockContext {
            prefix: format!("{}    ", context.prefix),
        };
        self.render_children(node, nested);
    }

    fn render_table<'a>(
        &mut self,
        node: &'a AstNode<'a>,
        context: BlockContext,
        alignments: &[TableAlignment],
    ) {
        self.push_block_gap();
        let rows = node.children().collect::<Vec<_>>();
        let mut cells = Vec::new();

        for row in rows {
            let rendered_row = row
                .children()
                .map(|cell| self.collect_plain_text(cell))
                .collect::<Vec<_>>();
            cells.push(rendered_row);
        }

        if cells.is_empty() {
            return;
        }

        let widths = table_widths(
            &cells,
            alignments,
            self.width.saturating_sub(display_width(&context.prefix)),
        );
        self.push_table_rule(&context.prefix, &widths);

        for (index, row) in cells.iter().enumerate() {
            let is_header = index == 0;
            self.push_table_row(&context.prefix, row, &widths, is_header, alignments);
            self.push_table_rule(&context.prefix, &widths);
        }
    }

    fn push_table_rule(&mut self, prefix: &str, widths: &[usize]) {
        let mut text = String::from(prefix);
        text.push('+');
        for width in widths {
            text.push_str(&"-".repeat(*width + 2));
            text.push('+');
        }
        self.push_line(vec![RenderedSpan {
            content: text,
            style: table_border_style(),
        }]);
    }

    fn push_table_row(
        &mut self,
        prefix: &str,
        row: &[String],
        widths: &[usize],
        is_header: bool,
        alignments: &[TableAlignment],
    ) {
        let wrapped_cells = row
            .iter()
            .enumerate()
            .map(|(index, cell)| wrap_plain_text(cell, widths[index]))
            .collect::<Vec<_>>();
        let height = wrapped_cells.iter().map(Vec::len).max().unwrap_or(1);

        for line_index in 0..height {
            let mut spans = vec![RenderedSpan {
                content: prefix.to_string(),
                style: base_style(),
            }];
            spans.push(RenderedSpan {
                content: "|".to_string(),
                style: table_border_style(),
            });

            for (cell_index, width) in widths.iter().enumerate() {
                let cell_line = wrapped_cells
                    .get(cell_index)
                    .and_then(|lines| lines.get(line_index))
                    .cloned()
                    .unwrap_or_default();
                let aligned = align_text(&cell_line, *width, alignments.get(cell_index).copied());
                spans.push(RenderedSpan {
                    content: " ".to_string(),
                    style: base_style(),
                });
                spans.push(RenderedSpan {
                    content: aligned,
                    style: if is_header {
                        table_header_style()
                    } else {
                        base_style()
                    },
                });
                spans.push(RenderedSpan {
                    content: " ".to_string(),
                    style: base_style(),
                });
                spans.push(RenderedSpan {
                    content: "|".to_string(),
                    style: table_border_style(),
                });
            }

            self.push_line(spans);
        }
    }

    fn render_inline_block<'a>(
        &mut self,
        node: &'a AstNode<'a>,
        first_prefix: &str,
        rest_prefix: &str,
        default_style: Style,
    ) {
        self.push_block_gap();
        let mut tokens = Vec::new();
        for child in node.children() {
            collect_inline_tokens(child, default_style, &mut tokens);
        }
        self.push_wrapped_tokens(tokens, first_prefix, rest_prefix);
    }

    fn push_wrapped_tokens(
        &mut self,
        tokens: Vec<InlineToken>,
        first_prefix: &str,
        rest_prefix: &str,
    ) {
        let mut current = prefixed_line(first_prefix, prefix_style(first_prefix));
        let first_prefix_width = display_width(first_prefix);
        let rest_prefix_width = display_width(rest_prefix);
        let mut prefix_width = first_prefix_width;
        let mut body_width = 0;
        let mut first_line = true;

        for token in tokens {
            match token {
                InlineToken::HardBreak => {
                    self.push_line(current.clone());
                    current = prefixed_line(rest_prefix, prefix_style(rest_prefix));
                    prefix_width = rest_prefix_width;
                    body_width = 0;
                    first_line = false;
                }
                InlineToken::Text { content, style } => {
                    for (segment, is_whitespace) in split_preserve_whitespace(&content) {
                        if is_whitespace {
                            if body_width == 0 {
                                continue;
                            }
                            let segment_width = display_width(&segment);
                            if prefix_width + body_width + segment_width <= self.width {
                                current.push(RenderedSpan {
                                    content: segment,
                                    style,
                                });
                                body_width += segment_width;
                            } else {
                                self.push_line(current.clone());
                                current = prefixed_line(rest_prefix, prefix_style(rest_prefix));
                                prefix_width = rest_prefix_width;
                                body_width = 0;
                                first_line = false;
                            }
                            continue;
                        }

                        let mut remaining = segment;
                        while !remaining.is_empty() {
                            let available =
                                self.width.saturating_sub(prefix_width + body_width).max(1);
                            let (head, tail) = slice_by_width(&remaining, available);
                            let head_width = display_width(head);

                            if head_width == 0 {
                                break;
                            }

                            if body_width > 0
                                && head.len() < remaining.len()
                                && head_width == available
                            {
                                self.push_line(current.clone());
                                current = prefixed_line(rest_prefix, prefix_style(rest_prefix));
                                prefix_width = rest_prefix_width;
                                body_width = 0;
                                first_line = false;
                                continue;
                            }

                            current.push(RenderedSpan {
                                content: head.to_string(),
                                style,
                            });
                            body_width += head_width;
                            remaining = tail.to_string();

                            if !remaining.is_empty() {
                                self.push_line(current.clone());
                                current = prefixed_line(rest_prefix, prefix_style(rest_prefix));
                                prefix_width = rest_prefix_width;
                                body_width = 0;
                                first_line = false;
                            }
                        }
                    }
                }
            }
        }

        if !current.is_empty() || first_line {
            self.push_line(current);
        }
    }

    fn collect_plain_text<'a>(&self, node: &'a AstNode<'a>) -> String {
        let mut tokens = Vec::new();
        collect_inline_tokens(node, base_style(), &mut tokens);
        let mut output = String::new();
        for token in tokens {
            match token {
                InlineToken::Text { content, .. } => output.push_str(&content),
                InlineToken::HardBreak => output.push(' '),
            }
        }
        output.trim().to_string()
    }

    fn push_block_gap(&mut self) {
        if !self.lines.is_empty() && !self.last_line_is_blank() {
            self.push_blank_line();
        }
    }

    fn push_blank_line(&mut self) {
        self.lines.push(RenderedLine { spans: Vec::new() });
    }

    fn push_line(&mut self, spans: Vec<RenderedSpan>) {
        self.lines.push(RenderedLine { spans });
    }

    fn last_line_is_blank(&self) -> bool {
        self.lines
            .last()
            .is_some_and(|line| line.spans.iter().all(|span| span.content.is_empty()))
    }

    fn trim_trailing_blank_lines(&mut self) {
        while self.last_line_is_blank() {
            self.lines.pop();
        }
    }
}

fn markdown_options() -> Options<'static> {
    let mut options = Options::default();
    options.extension.strikethrough = true;
    options.extension.table = true;
    options.extension.tasklist = true;
    options.extension.autolink = true;
    options.extension.footnotes = true;
    options.extension.description_lists = true;
    options.extension.multiline_block_quotes = true;
    options.extension.alerts = true;
    options.extension.math_dollars = true;
    options.extension.math_code = true;
    options.extension.superscript = true;
    options.extension.subscript = true;
    options.extension.spoiler = true;
    options.extension.wikilinks_title_after_pipe = true;
    options.extension.wikilinks_title_before_pipe = true;
    options.extension.underline = true;
    options.parse.smart = true;
    options.parse.relaxed_tasklist_matching = true;
    options.parse.relaxed_autolinks = true;
    options.render.unsafe_ = true;
    options
}

fn collect_inline_tokens<'a>(node: &'a AstNode<'a>, style: Style, out: &mut Vec<InlineToken>) {
    match &node.data.borrow().value {
        NodeValue::Text(text) => out.push(InlineToken::Text {
            content: text.replace('\t', "    "),
            style,
        }),
        NodeValue::Code(NodeCode { literal, .. }) => out.push(InlineToken::Text {
            content: literal.clone(),
            style: style.patch(inline_code_style()),
        }),
        NodeValue::Math(NodeMath {
            literal,
            display_math,
            ..
        }) => out.push(InlineToken::Text {
            content: if *display_math {
                format!("$$ {} $$", literal.trim())
            } else {
                format!("${}$", literal)
            },
            style: style.patch(math_style(*display_math)),
        }),
        NodeValue::HtmlInline(text) => out.push(InlineToken::Text {
            content: text.clone(),
            style: style.patch(html_style()),
        }),
        NodeValue::Raw(text) | NodeValue::EscapedTag(text) => out.push(InlineToken::Text {
            content: text.clone(),
            style: style.patch(html_style()),
        }),
        NodeValue::SoftBreak => out.push(InlineToken::Text {
            content: " ".to_string(),
            style,
        }),
        NodeValue::LineBreak => out.push(InlineToken::HardBreak),
        NodeValue::Emph => {
            let nested = style.add_modifier(Modifier::ITALIC);
            for child in node.children() {
                collect_inline_tokens(child, nested, out);
            }
        }
        NodeValue::Strong => {
            let nested = style.add_modifier(Modifier::BOLD);
            for child in node.children() {
                collect_inline_tokens(child, nested, out);
            }
        }
        NodeValue::Strikethrough => {
            let nested = style.add_modifier(Modifier::CROSSED_OUT);
            for child in node.children() {
                collect_inline_tokens(child, nested, out);
            }
        }
        NodeValue::Superscript => {
            let nested = style.patch(Style::default().fg(Color::Rgb(202, 208, 255)));
            for child in node.children() {
                collect_inline_tokens(child, nested, out);
            }
        }
        NodeValue::Subscript => {
            let nested = style.patch(Style::default().fg(Color::Rgb(187, 205, 255)));
            for child in node.children() {
                collect_inline_tokens(child, nested, out);
            }
        }
        NodeValue::Underline => {
            let nested = style.add_modifier(Modifier::UNDERLINED);
            for child in node.children() {
                collect_inline_tokens(child, nested, out);
            }
        }
        NodeValue::SpoileredText => {
            let nested = style.patch(spoiler_style());
            for child in node.children() {
                collect_inline_tokens(child, nested, out);
            }
        }
        NodeValue::Link(NodeLink { url, .. }) => {
            for child in node.children() {
                collect_inline_tokens(child, style.patch(link_style()), out);
            }
            if !url.is_empty() {
                out.push(InlineToken::Text {
                    content: format!(" ({url})"),
                    style: dim_style(),
                });
            }
        }
        NodeValue::Image(NodeLink { url, .. }) => {
            out.push(InlineToken::Text {
                content: "[image: ".to_string(),
                style: image_style(),
            });
            for child in node.children() {
                collect_inline_tokens(child, style.patch(image_style()), out);
            }
            out.push(InlineToken::Text {
                content: format!("] ({url})"),
                style: image_style(),
            });
        }
        NodeValue::FootnoteReference(reference) => out.push(InlineToken::Text {
            content: format!("[^{}]", reference.name),
            style: style.patch(link_style()),
        }),
        NodeValue::WikiLink(NodeWikiLink { url }) => {
            let start_len = out.len();
            for child in node.children() {
                collect_inline_tokens(child, style.patch(link_style()), out);
            }

            let label = out[start_len..]
                .iter()
                .filter_map(|token| match token {
                    InlineToken::Text { content, .. } => Some(content.as_str()),
                    InlineToken::HardBreak => None,
                })
                .collect::<String>();

            if label.is_empty() {
                out.push(InlineToken::Text {
                    content: format!("[[{url}]]"),
                    style: style.patch(link_style()),
                });
            } else if label != *url {
                out.push(InlineToken::Text {
                    content: format!(" (wiki:{url})"),
                    style: dim_style(),
                });
            }
        }
        NodeValue::TaskItem(checked) => out.push(InlineToken::Text {
            content: if checked.is_some() {
                "[x] ".to_string()
            } else {
                "[ ] ".to_string()
            },
            style: list_marker_style(),
        }),
        _ => {
            for child in node.children() {
                collect_inline_tokens(child, style, out);
            }
        }
    }
}

fn code_fence_language(code_block: &NodeCodeBlock) -> String {
    code_block
        .info
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_string()
}

fn syntax_set() -> &'static SyntaxSet {
    static SYNTAX_SET: OnceLock<SyntaxSet> = OnceLock::new();
    SYNTAX_SET.get_or_init(SyntaxSet::load_defaults_newlines)
}

fn syntax_theme() -> &'static Theme {
    static THEME: OnceLock<Theme> = OnceLock::new();
    THEME.get_or_init(|| {
        ThemeSet::load_defaults()
            .themes
            .remove("InspiredGitHub")
            .unwrap_or_default()
    })
}

fn syntect_style(style: syntect::highlighting::Style) -> Style {
    Style::default()
        .fg(Color::Rgb(
            style.foreground.r,
            style.foreground.g,
            style.foreground.b,
        ))
        .bg(Color::Rgb(
            style.background.r,
            style.background.g,
            style.background.b,
        ))
        .add_modifier(
            if style
                .font_style
                .contains(syntect::highlighting::FontStyle::BOLD)
            {
                Modifier::BOLD
            } else {
                Modifier::empty()
            },
        )
        .add_modifier(
            if style
                .font_style
                .contains(syntect::highlighting::FontStyle::ITALIC)
            {
                Modifier::ITALIC
            } else {
                Modifier::empty()
            },
        )
        .add_modifier(
            if style
                .font_style
                .contains(syntect::highlighting::FontStyle::UNDERLINE)
            {
                Modifier::UNDERLINED
            } else {
                Modifier::empty()
            },
        )
}

fn table_widths(
    rows: &[Vec<String>],
    alignments: &[TableAlignment],
    available: usize,
) -> Vec<usize> {
    let columns = rows
        .iter()
        .map(Vec::len)
        .max()
        .unwrap_or(0)
        .max(alignments.len());
    if columns == 0 {
        return Vec::new();
    }

    let mut widths = vec![3usize; columns];
    for row in rows {
        for (index, cell) in row.iter().enumerate() {
            widths[index] = widths[index].max(display_width(cell));
        }
    }

    let separators = columns * 3 + 1;
    let usable = available.saturating_sub(separators).max(columns * 3);
    let mut total = widths.iter().sum::<usize>();

    while total > usable {
        if let Some((index, _)) = widths.iter().enumerate().max_by_key(|(_, width)| **width) {
            widths[index] = widths[index].saturating_sub(1).max(3);
            total = widths.iter().sum();
        } else {
            break;
        }
    }

    widths
}

fn wrap_plain_text(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();

    for segment in split_preserve_whitespace(text) {
        let (part, whitespace) = segment;
        if whitespace {
            if !current.is_empty() && display_width(&current) + display_width(&part) <= width {
                current.push_str(&part);
            }
            continue;
        }

        let mut remaining = part.as_str();
        while !remaining.is_empty() {
            let available = width.saturating_sub(display_width(&current)).max(1);
            let (head, tail) = slice_by_width(remaining, available);
            if !current.is_empty() && head.len() < remaining.len() {
                lines.push(current);
                current = String::new();
                continue;
            }

            current.push_str(head);
            remaining = tail;
            if !remaining.is_empty() {
                lines.push(current);
                current = String::new();
            }
        }
    }

    if current.is_empty() {
        lines.push(String::new());
    } else {
        lines.push(current);
    }

    lines
}

fn align_text(text: &str, width: usize, alignment: Option<TableAlignment>) -> String {
    let padding = width.saturating_sub(display_width(text));
    match alignment.unwrap_or(TableAlignment::None) {
        TableAlignment::Center => {
            let left = padding / 2;
            let right = padding - left;
            format!("{}{}{}", " ".repeat(left), text, " ".repeat(right))
        }
        TableAlignment::Right => format!("{}{}", " ".repeat(padding), text),
        _ => format!("{}{}", text, " ".repeat(padding)),
    }
}

fn split_preserve_whitespace(text: &str) -> Vec<(String, bool)> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut current_is_ws = None;

    for ch in text.chars() {
        let is_ws = ch.is_whitespace();
        if current_is_ws == Some(is_ws) {
            current.push(ch);
            continue;
        }

        if !current.is_empty() {
            parts.push((std::mem::take(&mut current), current_is_ws.unwrap_or(false)));
        }
        current.push(ch);
        current_is_ws = Some(is_ws);
    }

    if !current.is_empty() {
        parts.push((current, current_is_ws.unwrap_or(false)));
    }

    parts
}

fn slice_by_width(text: &str, width: usize) -> (&str, &str) {
    if text.is_empty() {
        return ("", "");
    }

    let mut used = 0;
    let mut end = 0;

    for grapheme in UnicodeSegmentation::graphemes(text, true) {
        let next = used + display_width(grapheme);
        if next > width && end > 0 {
            break;
        }
        used = next;
        end += grapheme.len();
        if used >= width {
            break;
        }
    }

    if end == 0 {
        let grapheme = UnicodeSegmentation::graphemes(text, true)
            .next()
            .unwrap_or(text);
        let len = grapheme.len();
        (&text[..len], &text[len..])
    } else {
        (&text[..end], &text[end..])
    }
}

fn prefixed_line(prefix: &str, style: Style) -> Vec<RenderedSpan> {
    if prefix.is_empty() {
        Vec::new()
    } else {
        vec![RenderedSpan {
            content: prefix.to_string(),
            style,
        }]
    }
}

fn prefix_style(prefix: &str) -> Style {
    if prefix.trim().is_empty() {
        base_style()
    } else {
        list_marker_style()
    }
}

fn display_width(text: &str) -> usize {
    UnicodeWidthStr::width(text)
}

fn base_style() -> Style {
    Style::default().fg(Color::Rgb(232, 225, 214))
}

fn dim_style() -> Style {
    Style::default()
        .fg(Color::Rgb(125, 140, 152))
        .add_modifier(Modifier::DIM)
}

fn heading_style(level: u8) -> Style {
    match level {
        1 => Style::default()
            .fg(Color::Rgb(255, 214, 112))
            .add_modifier(Modifier::BOLD),
        2 => Style::default()
            .fg(Color::Rgb(255, 184, 122))
            .add_modifier(Modifier::BOLD),
        3 => Style::default()
            .fg(Color::Rgb(153, 216, 255))
            .add_modifier(Modifier::BOLD),
        _ => Style::default()
            .fg(Color::Rgb(195, 206, 255))
            .add_modifier(Modifier::BOLD),
    }
}

fn link_style() -> Style {
    Style::default()
        .fg(Color::Rgb(117, 196, 255))
        .add_modifier(Modifier::UNDERLINED)
}

fn inline_code_style() -> Style {
    Style::default()
        .fg(Color::Rgb(255, 228, 171))
        .bg(Color::Rgb(49, 42, 37))
}

fn code_frame_style() -> Style {
    Style::default().fg(Color::Rgb(118, 150, 176))
}

fn code_text_style() -> Style {
    Style::default().bg(Color::Rgb(24, 28, 34))
}

fn html_style() -> Style {
    Style::default()
        .fg(Color::Rgb(164, 173, 184))
        .add_modifier(Modifier::ITALIC)
}

fn rule_style() -> Style {
    Style::default()
        .fg(Color::Rgb(96, 112, 126))
        .add_modifier(Modifier::DIM)
}

fn list_marker_style() -> Style {
    Style::default().fg(Color::Rgb(150, 184, 203))
}

fn image_style() -> Style {
    Style::default().fg(Color::Rgb(193, 167, 255))
}

fn math_style(display: bool) -> Style {
    let base = Style::default()
        .fg(Color::Rgb(154, 232, 188))
        .bg(Color::Rgb(28, 39, 33));
    if display {
        base.add_modifier(Modifier::BOLD)
    } else {
        base
    }
}

fn spoiler_style() -> Style {
    Style::default()
        .fg(Color::Rgb(155, 155, 155))
        .bg(Color::Rgb(70, 70, 70))
}

fn table_border_style() -> Style {
    Style::default().fg(Color::Rgb(92, 111, 126))
}

fn table_header_style() -> Style {
    Style::default()
        .fg(Color::Rgb(255, 214, 112))
        .add_modifier(Modifier::BOLD)
}

fn alert_style(kind: AlertType) -> Style {
    match kind {
        AlertType::Note => Style::default()
            .fg(Color::Rgb(135, 197, 255))
            .add_modifier(Modifier::BOLD),
        AlertType::Tip => Style::default()
            .fg(Color::Rgb(154, 232, 188))
            .add_modifier(Modifier::BOLD),
        AlertType::Important => Style::default()
            .fg(Color::Rgb(255, 214, 112))
            .add_modifier(Modifier::BOLD),
        AlertType::Warning => Style::default()
            .fg(Color::Rgb(255, 168, 93))
            .add_modifier(Modifier::BOLD),
        AlertType::Caution => Style::default()
            .fg(Color::Rgb(255, 124, 124))
            .add_modifier(Modifier::BOLD),
    }
}

#[cfg(test)]
mod tests {
    use super::render_markdown;

    #[test]
    fn renders_headings_lists_and_code_blocks() {
        let source = r#"# Title

- alpha
- beta

```rust
fn main() {}
```
"#;

        let rendered = render_markdown(source, 80).expect("document renders");
        let plain = rendered.plain_text();

        assert!(plain.contains("Title"));
        assert!(plain.contains("- alpha"));
        assert!(plain.contains("```rust"));
        assert!(plain.contains("fn main() {}"));
    }

    #[test]
    fn wraps_long_paragraphs_to_requested_width() {
        let source =
            "This paragraph should wrap into multiple terminal lines when the viewport is narrow.";
        let rendered = render_markdown(source, 24).expect("document renders");

        assert!(rendered.line_count() > 1);
        assert!(rendered.max_line_width() <= 24);
    }

    #[test]
    fn renders_gfm_tables() {
        let source = r#"| Name | Value |
| --- | ---: |
| left | 42 |
| much longer cell | 7 |
"#;

        let rendered = render_markdown(source, 48).expect("document renders");
        let plain = rendered.plain_text();

        assert!(plain.contains("+"));
        assert!(plain.contains("Name"));
        assert!(plain.contains("much longer cell"));
    }

    #[test]
    fn renders_links_images_and_footnotes() {
        let source = r#"[link](https://example.com) and ![alt](img.png)[^1]

[^1]: footnote text
"#;

        let rendered = render_markdown(source, 80).expect("document renders");
        let plain = rendered.plain_text();

        assert!(plain.contains("link (https://example.com)"));
        assert!(plain.contains("[image: alt] (img.png)"));
        assert!(plain.contains("[^1]"));
        assert!(plain.contains("footnote text"));
    }
}
