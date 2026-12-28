//! squirm-tui — the full-page CLI twin of the GUI.
//!
//! Same three input modes as the GUI (`!` command, `/` agent, plain = shell),
//! same blocks, same approval cards. Runs anywhere a terminal runs, which is
//! also our Wayland/X11 fallback story.

use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    layout::Rect,
    style::{Style, Stylize},
    text::{Line, Span},
    widgets::{Block as TBlock, Borders, Paragraph, Widget},
    Terminal,
};
use squirm_terminal::InputMode;
use std::io::IsTerminal;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if !std::io::stdout().is_terminal() {
        println!("squirm-tui v{VERSION} — run me from a real terminal.");
        return Ok(());
    }

    enable_raw_mode()?;
    // Restores the terminal on any exit path — early error, `?`, or panic.
    struct TerminalGuard;
    impl Drop for TerminalGuard {
        fn drop(&mut self) {
            let _ = disable_raw_mode();
            let _ = execute!(std::io::stdout(), LeaveAlternateScreen);
        }
    }
    let _guard = TerminalGuard;

    let mut stdout = std::io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = ratatui::backend::CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let res = run(&mut terminal);

    drop(_guard);
    terminal.show_cursor()?;
    res
}

fn run(
    terminal: &mut Terminal<ratatui::backend::CrosstermBackend<std::io::Stdout>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut input = String::new();
    loop {
        terminal.draw(|f| {
            let area = f.area();
            draw_frame(f.buffer_mut(), area, &input);
        })?;

        if event::poll(std::time::Duration::from_millis(100))? {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => match key.code {
                    KeyCode::Esc => {
                        input.clear();
                    }
                    KeyCode::Char('c')
                        if crossterm::event::KeyModifiers::CONTROL == key.modifiers =>
                    {
                        return Ok(());
                    }
                    KeyCode::Enter => {
                        let mode = InputMode::from_line(&input);
                        // Wiring to the agent/PTY lands in the next alpha;
                        // for now the mode classification is real.
                        input.clear();
                        let _ = mode;
                    }
                    KeyCode::Backspace => {
                        input.pop();
                    }
                    // Plain (or Shift-modified) characters only: Ctrl/Alt
                    // combos must not silently insert their base letter
                    // (e.g. Ctrl+D typing 'd').
                    KeyCode::Char(c)
                        if key.modifiers.is_empty()
                            || key.modifiers == crossterm::event::KeyModifiers::SHIFT =>
                    {
                        input.push(c)
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }
}

fn draw_frame(buf: &mut ratatui::buffer::Buffer, area: Rect, input: &str) {
    let title = format!(" Warp Squirminal v{VERSION} — terminal squirminal ");
    let frame = TBlock::default().borders(Borders::ALL).title(title);
    let inner = frame.inner(area);
    frame.render(area, buf);
    let help = Paragraph::new(vec![
        Line::from("modes:  (plain)=shell   !=command   /=agent   Esc=clear   Ctrl-C=quit"),
        Line::from(vec![
            Span::styled("» ", Style::default().bold()),
            Span::raw(input),
        ]),
    ]);
    help.render(inner, buf);
}
