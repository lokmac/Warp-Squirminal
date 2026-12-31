//! squirminal-tui — the full-page CLI twin of the GUI.
//!
//! Same three input modes as the GUI (`!` command, `/` agent, plain = shell),
//! same blocks, same approval cards, same keybindings (docs/UX.md). Runs
//! anywhere a terminal runs, which is also our Wayland/X11 fallback story.
//!
//! v0.2 core: real input editor, history + Ctrl+R, blocks with captured
//! execution, agent chat, palette + help overlays, status bar. Captured
//! (non-PTY) execution — see squirm_terminal::runner for the honest scope.

use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Block as TBlock, Clear, Paragraph, Widget},
    Frame, Terminal,
};
use squirm_terminal::{run_captured, Block, ExitStatus, History, InputEditor, InputMode};
use std::io::IsTerminal;
use std::path::PathBuf;
use std::time::Instant;

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// A running agent backend: client + its own current-thread runtime, so the
/// sync TUI can block on chat during generation (acceptable for alpha;
/// async event loop is a v0.3 item).
struct Agent {
    client: squirm_ai::Client,
    rt: tokio::runtime::Runtime,
}

#[derive(Clone)]
enum Probe {
    Unknown,
    Online(usize),
    Offline(String),
}

enum Overlay {
    None,
    Help,
    Palette { filter: String, sel: usize },
    Search { query: String, sel: usize },
}

struct App {
    editor: InputEditor,
    history: History,
    blocks: Vec<Block>,
    /// Lines scrolled up from the bottom of the block feed.
    scroll: usize,
    overlay: Overlay,
    probing: Probe,
    agent: Option<Agent>,
    endpoint_label: String,
    model_label: String,
    nav_active: bool,
    busy: Option<String>,
    quit: bool,
}

impl App {
    fn new(agent: Option<Agent>, endpoint_label: String, model_label: String) -> Self {
        Self {
            editor: InputEditor::new(),
            history: History::load(&history_path()),
            blocks: Vec::new(),
            scroll: 0,
            overlay: Overlay::None,
            probing: Probe::Unknown,
            agent,
            endpoint_label,
            model_label,
            nav_active: false,
            busy: None,
            quit: false,
        }
    }

    fn push_block(&mut self, command: String, mode: InputMode, output: String, exit: i32, ms: u64) {
        let directory = std::env::current_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        self.blocks.push(Block {
            directory,
            command,
            mode,
            output,
            exit: ExitStatus(exit),
            duration_ms: ms,
        });
        self.scroll = 0;
    }

    fn submit(&mut self) {
        let raw = self.editor.text();
        self.editor.clear();
        self.history.reset_nav();
        self.nav_active = false;
        if raw.trim().is_empty() {
            return;
        }
        let mode = InputMode::from_line(&raw);
        let body = raw
            .strip_prefix(mode.sigil())
            .unwrap_or(&raw)
            .trim()
            .to_string();
        if body.is_empty() {
            return;
        }
        self.history.push(&raw);
        match mode {
            InputMode::Agent => match &mut self.agent {
                Some(agent) => {
                    let msgs = vec![squirm_ai::ChatMessage {
                        role: squirm_ai::Role::User,
                        content: body.clone(),
                    }];
                    let started = Instant::now();
                    match agent.rt.block_on(agent.client.chat(&msgs)) {
                        Ok(reply) => {
                            let ms = started.elapsed().as_millis() as u64;
                            self.push_block(body, mode, reply, 0, ms);
                        }
                        Err(e) => {
                            let ms = started.elapsed().as_millis() as u64;
                            self.push_block(body, mode, e.to_string(), 1, ms);
                        }
                    }
                }
                None => self.push_block(
                    body,
                    mode,
                    "no endpoint configured — set [provider] base_url in squirm.toml \
                     (or SQUIRM_API_KEY for the key)"
                        .into(),
                    1,
                    0,
                ),
            },
            _ => {
                let r = run_captured(&body);
                self.push_block(body, mode, r.output, r.exit, r.duration_ms);
            }
        }
        self.busy = None;
    }
}

fn history_path() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("squirm")
        .join("history")
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if !std::io::stdout().is_terminal() {
        println!("squirminal-tui v{VERSION} — run me from a real terminal.");
        return Ok(());
    }

    // Config + optional agent backend (probed once at startup).
    let cfg = squirm_config::SquirmConfig::load().unwrap_or_default();
    let mut agent = None;
    let mut probe = Probe::Unknown;
    let endpoint_label = if cfg.provider.base_url.is_empty() {
        "no endpoint".to_string()
    } else {
        cfg.provider.base_url.clone()
    };
    let model_label = cfg.provider.model.clone();
    if !cfg.provider.base_url.is_empty() {
        match squirm_ai::Client::from_config(&cfg) {
            Ok(client) => {
                match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => {
                        probe = match rt.block_on(client.list_models()) {
                            Ok(models) => Probe::Online(models.len()),
                            Err(e) => Probe::Offline(e.to_string()),
                        };
                        agent = Some(Agent { client, rt });
                    }
                    Err(e) => probe = Probe::Offline(format!("runtime: {e}")),
                }
            }
            Err(e) => probe = Probe::Offline(e.to_string()),
        }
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

    let mut app = App::new(agent, endpoint_label, model_label);
    app.probing = probe;

    let res = run(&mut terminal, &mut app);
    let _ = app.history.save(&history_path());

    drop(_guard);
    terminal.show_cursor()?;
    res
}

fn run(
    terminal: &mut Terminal<ratatui::backend::CrosstermBackend<std::io::Stdout>>,
    app: &mut App,
) -> Result<(), Box<dyn std::error::Error>> {
    while !app.quit {
        terminal.draw(|f| draw(f, app))?;
        if event::poll(std::time::Duration::from_millis(100))? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    handle_key(app, key.code, key.modifiers, terminal);
                }
            }
        }
    }
    Ok(())
}

fn handle_key(
    app: &mut App,
    code: KeyCode,
    mods: KeyModifiers,
    terminal: &mut Terminal<ratatui::backend::CrosstermBackend<std::io::Stdout>>,
) {
    // Overlays own the keyboard while open.
    match &mut app.overlay {
        Overlay::Help => {
            app.overlay = Overlay::None;
            return;
        }
        Overlay::Palette { filter, sel } => match code {
            KeyCode::Esc => app.overlay = Overlay::None,
            KeyCode::Down => *sel = sel.saturating_add(1),
            KeyCode::Up => *sel = sel.saturating_sub(1),
            KeyCode::Backspace => {
                filter.pop();
                *sel = 0;
            }
            KeyCode::Enter => {
                let actions = palette_actions(filter);
                if let Some((_, action)) = actions.get(*sel) {
                    let action = action.clone();
                    app.overlay = Overlay::None;
                    run_palette_action(app, &action, terminal);
                }
                return;
            }
            KeyCode::Char(c) if mods.is_empty() || mods == KeyModifiers::SHIFT => {
                filter.push(c);
                *sel = 0;
            }
            _ => {}
        },
        Overlay::Search { query, sel } => {
            match code {
                KeyCode::Esc => app.overlay = Overlay::None,
                KeyCode::Down => *sel = sel.saturating_add(1),
                KeyCode::Up => *sel = sel.saturating_sub(1),
                KeyCode::Backspace => {
                    query.pop();
                    *sel = 0;
                }
                KeyCode::Enter => {
                    let results = app.history.search(query);
                    if let Some(hit) = results.get(*sel) {
                        let hit = hit.to_string();
                        app.editor.set(&hit);
                        app.nav_active = true;
                    }
                    app.overlay = Overlay::None;
                    return;
                }
                KeyCode::Char(c) if mods.is_empty() || mods == KeyModifiers::SHIFT => {
                    query.push(c);
                    *sel = 0;
                }
                _ => {}
            }
            return;
        }
        Overlay::None => {}
    }

    let plain = mods.is_empty() || mods == KeyModifiers::SHIFT;
    let ctrl = |c: char| mods.contains(KeyModifiers::CONTROL) && code == KeyCode::Char(c);

    match code {
        KeyCode::Char('c') if mods.contains(KeyModifiers::CONTROL) => app.quit = true,
        KeyCode::Char('p') if ctrl('p') => {
            app.overlay = Overlay::Palette {
                filter: String::new(),
                sel: 0,
            }
        }
        KeyCode::Char('r') if ctrl('r') => {
            app.overlay = Overlay::Search {
                query: String::new(),
                sel: 0,
            }
        }
        KeyCode::Char('l') if ctrl('l') => {
            app.blocks.clear();
            app.scroll = 0;
        }
        KeyCode::Char('a') if ctrl('a') => app.editor.ctrl_a(),
        KeyCode::Char('e') if ctrl('e') => app.editor.ctrl_e(),
        KeyCode::Char('u') if ctrl('u') => app.editor.ctrl_u(),
        KeyCode::Char('k') if ctrl('k') => app.editor.ctrl_k(),
        KeyCode::Char('w') if ctrl('w') => app.editor.ctrl_w(),
        KeyCode::Char('b') if ctrl('b') => app.editor.left(),
        KeyCode::Char('f') if ctrl('f') => app.editor.right(),
        KeyCode::Left => {
            if mods.contains(KeyModifiers::ALT) {
                app.editor.word_left()
            } else {
                app.editor.left()
            }
        }
        KeyCode::Right => {
            if mods.contains(KeyModifiers::ALT) {
                app.editor.word_right()
            } else {
                app.editor.right()
            }
        }
        KeyCode::Home => app.editor.home(),
        KeyCode::End => app.editor.end(),
        KeyCode::Backspace => {
            app.editor.backspace();
            app.nav_active = false;
        }
        KeyCode::Delete => {
            app.editor.delete();
        }
        KeyCode::Enter => {
            let raw = app.editor.text();
            if InputMode::from_line(&raw) == InputMode::Agent && app.agent.is_some() {
                app.busy = Some(squirm_terminal::squorping_with(&app.model_label));
                let _ = terminal.draw(|f| draw(f, app));
            }
            app.submit();
        }
        KeyCode::Up => {
            if let Some(prev) = app.history.older() {
                let prev = prev.to_string();
                app.editor.set(&prev);
                app.nav_active = true;
            }
        }
        KeyCode::Down => {
            if app.nav_active {
                if let Some(next) = app.history.newer() {
                    let next = next.to_string();
                    app.editor.set(&next);
                }
            }
        }
        KeyCode::PageUp => app.scroll = app.scroll.saturating_add(10),
        KeyCode::PageDown => app.scroll = app.scroll.saturating_sub(10),
        KeyCode::Esc => {
            app.editor.clear();
            app.nav_active = false;
        }
        KeyCode::Char('?') if plain && app.editor.is_empty() => app.overlay = Overlay::Help,
        KeyCode::Char(c) if plain => {
            app.editor.insert(c);
            app.nav_active = false;
        }
        _ => {}
    }
}

fn palette_actions(filter: &str) -> Vec<(String, String)> {
    let all: Vec<(String, String)> = vec![
        ("History search (Ctrl+R)".into(), "search".into()),
        ("Help overlay (?)".into(), "help".into()),
        ("Clear screen (Ctrl+L)".into(), "clear".into()),
        ("Quit (Ctrl+C)".into(), "quit".into()),
    ];
    let f = filter.to_lowercase();
    all.into_iter()
        .filter(|(label, _)| {
            f.is_empty()
                || label
                    .to_lowercase()
                    .chars()
                    .collect::<String>()
                    .contains(&f)
                || fuzzy(label, &f)
        })
        .collect()
}

fn fuzzy(label: &str, q: &str) -> bool {
    let mut it = label.chars().flat_map(char::to_lowercase);
    q.chars().all(|c| it.any(|x| x == c))
}

fn run_palette_action(
    app: &mut App,
    action: &str,
    _terminal: &mut Terminal<ratatui::backend::CrosstermBackend<std::io::Stdout>>,
) {
    match action {
        "search" => {
            app.overlay = Overlay::Search {
                query: String::new(),
                sel: 0,
            }
        }
        "help" => app.overlay = Overlay::Help,
        "clear" => {
            app.blocks.clear();
            app.scroll = 0;
        }
        "quit" => app.quit = true,
        _ => {}
    }
}

fn draw(f: &mut Frame, app: &App) {
    let area = f.area();
    let [feed_area, status_area, input_area] = Layout::vertical([
        Constraint::Min(3),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area);

    // --- block feed ---
    let mut lines: Vec<Line> = Vec::new();
    for b in &app.blocks {
        let mode_color = match b.mode {
            InputMode::Agent => Color::Cyan,
            InputMode::Command => Color::Yellow,
            InputMode::Normal => Color::Green,
        };
        let exit_color = if b.succeeded() {
            Color::DarkGray
        } else {
            Color::Red
        };
        lines.push(Line::from(vec![
            Span::styled(format!("❯ {}", b.command), Style::default().fg(mode_color)),
            Span::raw("  "),
            Span::styled(
                format!("exit {} · {}ms", b.exit.0, b.duration_ms),
                Style::default().fg(exit_color),
            ),
        ]));
        for out in b.output.lines() {
            lines.push(Line::from(Span::styled(
                out.to_string(),
                Style::default().fg(Color::Gray),
            )));
        }
        lines.push(Line::from(""));
    }
    if lines.is_empty() {
        lines.push(Line::from(Span::styled(
            format!("Warp Squirminal v{VERSION} — plain=shell · /agent · !command · ?help"),
            Style::default().fg(Color::DarkGray),
        )));
    }
    let visible = feed_area.height as usize;
    let end = lines
        .len()
        .saturating_sub(app.scroll.min(lines.len().saturating_sub(1)));
    let start = end.saturating_sub(visible);
    Paragraph::new(lines[start..end].to_vec()).render(feed_area, f.buffer_mut());

    // --- status bar ---
    let probe_txt = match &app.probing {
        Probe::Unknown => String::new(),
        Probe::Online(n) => format!("· {n} models ✓"),
        Probe::Offline(e) => format!("· endpoint unreachable: {e}"),
    };
    let (status, status_style) = match &app.busy {
        Some(msg) => (
            format!(" {msg} "),
            Style::default().bg(Color::Yellow).fg(Color::Black),
        ),
        None => (
            format!(
                " {} · {} {} ",
                app.endpoint_label, app.model_label, probe_txt
            ),
            Style::default().bg(Color::DarkGray).fg(Color::Black),
        ),
    };
    let bar = Paragraph::new(Line::from(Span::styled(status, status_style)));
    bar.render(status_area, f.buffer_mut());

    // --- input line with real cursor ---
    let prompt = Paragraph::new(Line::from(vec![
        Span::styled("❯ ", Style::default().fg(Color::Green)),
        Span::raw(app.editor.text()),
    ]));
    prompt.render(input_area, f.buffer_mut());
    let cursor_x = input_area.x
        + 2
        + app.editor.text()[..app
            .editor
            .text()
            .char_indices()
            .nth(app.editor.cursor())
            .map(|(i, _)| i)
            .unwrap_or(app.editor.text().len())]
            .chars()
            .count() as u16;
    f.set_cursor_position((
        cursor_x.min(input_area.x + input_area.width.saturating_sub(1)),
        input_area.y,
    ));

    // --- overlays ---
    match &app.overlay {
        Overlay::None => {}
        Overlay::Help => draw_centered(f, help_text(area)),
        Overlay::Palette { filter, sel } => draw_centered(f, palette_text(filter, *sel)),
        Overlay::Search { query, sel } => draw_centered(f, search_text(&app.history, query, *sel)),
    }
}

fn draw_centered(f: &mut Frame, text: Vec<Line>) {
    let area = f.area();
    let w = area.width.clamp(40, 72);
    let h = (text.len() as u16 + 2).min(area.height.saturating_sub(2));
    let rect = Rect {
        x: area.x + area.width.saturating_sub(w) / 2,
        y: area.y + area.height.saturating_sub(h) / 2,
        width: w,
        height: h,
    };
    Clear.render(rect, f.buffer_mut());
    let frame = TBlock::bordered().title(" squirm ");
    let inner = frame.inner(rect);
    frame.render(rect, f.buffer_mut());
    Paragraph::new(text).render(inner, f.buffer_mut());
}

fn help_text(area: Rect) -> Vec<Line<'static>> {
    let wide = area.width > 60;
    let mut lines = vec![
        Line::from("keys"),
        Line::from("  Enter          run / ask"),
        Line::from("  ↑ / ↓          history"),
        Line::from("  Ctrl+R         fuzzy history search"),
        Line::from("  Ctrl+P         command palette"),
        Line::from("  Ctrl+A/E/U/K/W readline editing"),
        Line::from("  Alt+←/→        word motion"),
        Line::from("  PgUp/PgDn      scroll blocks"),
        Line::from("  Ctrl+L         clear · Ctrl+C quit · Esc clear input"),
    ];
    if wide {
        lines.push(Line::from(""));
        lines.push(Line::from("modes: plain = shell · ! = command · / = agent"));
    }
    lines
}

fn palette_text(filter: &str, sel: usize) -> Vec<Line<'static>> {
    let mut lines = vec![Line::from(format!("palette: {filter}_"))];
    for (i, (label, _)) in palette_actions(filter).iter().enumerate() {
        let marker = if i == sel { "> " } else { "  " };
        lines.push(Line::from(format!("{marker}{label}")));
    }
    lines
}

fn search_text(history: &History, query: &str, sel: usize) -> Vec<Line<'static>> {
    let mut lines = vec![Line::from(format!("history search: {query}_"))];
    for (i, hit) in history.search(query).iter().take(12).enumerate() {
        let marker = if i == sel { "> " } else { "  " };
        lines.push(Line::from(format!("{marker}{hit}")));
    }
    lines
}
