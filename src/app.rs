use std::{
    io::{self, Stdout},
    path::PathBuf,
    time::Duration,
};

use anyhow::Result;
use crossterm::{
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
        KeyModifiers, MouseEvent, MouseEventKind,
    },
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{
    Frame, Terminal,
    backend::CrosstermBackend,
    layout::{Constraint, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};

use crate::markdown::{RenderedDocument, render_markdown};

type AppTerminal = Terminal<CrosstermBackend<Stdout>>;

pub struct App {
    path: PathBuf,
    source: String,
    document: RenderedDocument,
    scroll: u16,
    viewport_width: u16,
    viewport_height: u16,
}

impl App {
    pub fn new(path: PathBuf, source: String) -> Result<Self> {
        let initial_width = 80;
        let document = render_markdown(&source, initial_width)?;

        Ok(Self {
            path,
            source,
            document,
            scroll: 0,
            viewport_width: initial_width as u16,
            viewport_height: 1,
        })
    }

    pub fn run(&mut self) -> Result<()> {
        let mut terminal = setup_terminal()?;
        let result = self.run_loop(&mut terminal);
        restore_terminal(&mut terminal)?;
        result
    }

    fn run_loop(&mut self, terminal: &mut AppTerminal) -> Result<()> {
        loop {
            self.sync_layout(terminal)?;
            terminal.draw(|frame| self.draw(frame))?;

            if !event::poll(Duration::from_millis(200))? {
                continue;
            }

            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    if self.handle_key(key) {
                        return Ok(());
                    }
                }
                Event::Mouse(mouse) => self.handle_mouse(mouse),
                Event::Resize(_, _) => self.sync_layout(terminal)?,
                _ => {}
            }
        }
    }

    fn sync_layout(&mut self, terminal: &mut AppTerminal) -> Result<()> {
        let area = terminal.size()?;
        let body_width = area.width.saturating_sub(2).max(20);
        self.viewport_height = area.height.saturating_sub(4).max(1);

        if body_width != self.viewport_width {
            self.document = render_markdown(&self.source, body_width as usize)?;
            self.viewport_width = body_width;
            self.clamp_scroll();
        }

        Ok(())
    }

    fn handle_key(&mut self, key: KeyEvent) -> bool {
        let page = self.viewport_height.saturating_sub(1).max(1);

        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return true;
        }

        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => return true,
            KeyCode::Down | KeyCode::Char('j') => self.scroll_by(1),
            KeyCode::Up | KeyCode::Char('k') => self.scroll_by(-1),
            KeyCode::PageDown | KeyCode::Char(' ') => self.scroll_by(page as i32),
            KeyCode::PageUp => self.scroll_by(-(page as i32)),
            KeyCode::Home | KeyCode::Char('g') => self.scroll = 0,
            KeyCode::End | KeyCode::Char('G') => self.scroll = self.max_scroll(),
            _ => {}
        }

        self.clamp_scroll();
        false
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) {
        const MOUSE_SCROLL_STEP: i32 = 3;

        match mouse.kind {
            MouseEventKind::ScrollDown => self.scroll_by(MOUSE_SCROLL_STEP),
            MouseEventKind::ScrollUp => self.scroll_by(-MOUSE_SCROLL_STEP),
            _ => {}
        }

        self.clamp_scroll();
    }

    fn scroll_by(&mut self, delta: i32) {
        let next = self.scroll as i32 + delta;
        self.scroll = next.max(0) as u16;
    }

    fn max_scroll(&self) -> u16 {
        self.document
            .line_count()
            .saturating_sub(self.viewport_height as usize) as u16
    }

    fn clamp_scroll(&mut self) {
        self.scroll = self.scroll.min(self.max_scroll());
    }

    fn draw(&mut self, frame: &mut Frame) {
        let layout = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(1),
        ])
        .split(frame.area());

        let title = Line::from(vec![
            Span::raw("donny "),
            Span::styled(
                self.path.display().to_string(),
                Style::default()
                    .fg(Color::Rgb(255, 208, 122))
                    .add_modifier(Modifier::BOLD),
            ),
        ]);
        frame.render_widget(Paragraph::new(title), layout[0]);

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Rgb(92, 111, 126)))
            .title(" markdown ");
        let body = Paragraph::new(self.document.to_text())
            .block(block)
            .scroll((self.scroll, 0));
        frame.render_widget(body, layout[1]);

        let footer = Line::styled(
            "q/Ctrl+C quit  j/k or wheel scroll  space/PageUp/PageDown page  g/G top/bottom",
            Style::default()
                .fg(Color::Rgb(134, 154, 168))
                .add_modifier(Modifier::DIM),
        );
        frame.render_widget(Paragraph::new(footer), layout[2]);
    }
}

fn setup_terminal() -> Result<AppTerminal> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.hide_cursor()?;
    Ok(terminal)
}

fn restore_terminal(terminal: &mut AppTerminal) -> Result<()> {
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crossterm::event::{KeyEventState, MouseButton};

    use super::*;

    fn test_app() -> App {
        let source = (0..40)
            .map(|index| format!("- line {index}"))
            .collect::<Vec<_>>()
            .join("\n");
        let mut app = App::new(PathBuf::from("test.md"), source).expect("app builds");
        app.viewport_height = 5;
        app
    }

    #[test]
    fn ctrl_c_quits() {
        let mut app = test_app();
        let should_quit = app.handle_key(KeyEvent {
            code: KeyCode::Char('c'),
            modifiers: KeyModifiers::CONTROL,
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        });

        assert!(should_quit);
    }

    #[test]
    fn mouse_scroll_moves_viewport() {
        let mut app = test_app();
        app.handle_mouse(MouseEvent {
            kind: MouseEventKind::ScrollDown,
            column: 0,
            row: 0,
            modifiers: KeyModifiers::empty(),
        });
        assert_eq!(app.scroll, 3);

        app.handle_mouse(MouseEvent {
            kind: MouseEventKind::ScrollUp,
            column: 0,
            row: 0,
            modifiers: KeyModifiers::empty(),
        });
        assert_eq!(app.scroll, 0);

        app.handle_mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 0,
            row: 0,
            modifiers: KeyModifiers::empty(),
        });
        assert_eq!(app.scroll, 0);
    }
}
