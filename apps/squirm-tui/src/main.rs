//! squirminal-tui — the full-page CLI twin of the GUI.
//!
//! Same three input modes as the GUI (`!` command, `/` agent, plain = shell),
//! same blocks, same approval cards, same keybindings (docs/UX.md). Runs
//! anywhere a terminal runs, which is also our Wayland/X11 fallback story.
//!
//! v0.2: real input editor, history + Ctrl+R, blocks with captured
//! execution, agent chat, palette + help overlays, status bar — plus the
//! **Dashboard** (docs/UX.md → "Dashboard"): press `D` for a grid of
//! agent sessions with live token counts per model, context %, and a feed
//! of actions that need the human; sessions needing attention flash
//! slowly. Captured
//! (non-PTY) execution — see squirm_terminal::runner for the honest scope.

use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block as TBlock, Clear, Paragraph, Widget},
    Frame, Terminal,
};
use squirm_dashboard::{context_pct, estimate_tokens, history_tokens, ActionQueue, UsageLedger};
use squirm_terminal::{run_captured, Block, ExitStatus, History, InputEditor, InputMode};
use std::collections::{HashMap, VecDeque};
use std::io::IsTerminal;
use std::path::PathBuf;
use std::time::Instant;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const GRID_COLS: usize = 2;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SessionState {
    Idle,
    Generating,
    NeedsAttention,
}

/// One agent conversation. The Dashboard shows a widget per session; the
/// terminal view renders the active session's blocks.
struct Session {
    label: String,
    model: String,
    history: Vec<squirm_ai::ChatMessage>,
    blocks: Vec<Block>,
    tokens_in: u64,
    tokens_out: u64,
    usage_estimated: bool,
    state: SessionState,
    last_cmd: Option<String>,
}

impl Session {
    fn new(n: usize, model: &str) -> Self {
        Self {
            label: format!("agent {n}"),
            model: model.to_string(),
            history: Vec::new(),
            blocks: Vec::new(),
            tokens_in: 0,
            tokens_out: 0,
            usage_estimated: false,
            state: SessionState::Idle,
            last_cmd: None,
        }
    }

    fn ctx_pct(&self, window: u64) -> u32 {
        let used = history_tokens(self.history.iter().map(|m| m.content.as_str()));
        context_pct(used, window)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Terminal,
    Dashboard,
}

struct App {
    editor: InputEditor,
    history: History,
    sessions: Vec<Session>,
    active: usize,
    view: View,
    dash_sel: usize,
    ledger: UsageLedger,
    queue: ActionQueue,
    /// action id → (session index, full command) for approved execution.
    pending_exec: HashMap<u64, (usize, String)>,
    /// Resolved actions, newest first — the feed's history below the queue.
    resolved: VecDeque<String>,
    /// 100 ms ticks; drives the slow flash for sessions needing attention.
    tick: u64,
    /// Lines scrolled up from the bottom of the block feed.
    scroll: usize,
    overlay: Overlay,
    probing: Probe,
    agent: Option<Agent>,
    endpoint_label: String,
    model_label: String,
    context_window: u64,
    nav_active: bool,
    busy: Option<String>,
    quit: bool,
}

impl App {
    fn new(
        agent: Option<Agent>,
        endpoint_label: String,
        model_label: String,
        context_window: u64,
    ) -> Self {
        Self {
            editor: InputEditor::new(),
            history: History::load(&history_path()),
            sessions: vec![Session::new(1, &model_label)],
            active: 0,
            view: View::Terminal,
            dash_sel: 0,
            ledger: UsageLedger::default(),
            queue: ActionQueue::default(),
            pending_exec: HashMap::new(),
            resolved: VecDeque::new(),
            tick: 0,
            scroll: 0,
            overlay: Overlay::None,
            probing: Probe::Unknown,
            agent,
            endpoint_label,
            model_label,
            context_window,
            nav_active: false,
            busy: None,
            quit: false,
        }
    }

    fn push_block(&mut self, command: String, mode: InputMode, output: String, exit: i32, ms: u64) {
        self.push_block_to(self.active, command, mode, output, exit, ms);
    }

    fn push_block_to(
        &mut self,
        sess: usize,
        command: String,
        mode: InputMode,
        output: String,
        exit: i32,
        ms: u64,
    ) {
        let directory = std::env::current_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let sess = &mut self.sessions[sess];
        sess.last_cmd = Some(command.clone());
        sess.blocks.push(Block {
            directory,
            command,
            mode,
            output,
            exit: ExitStatus(exit),
            duration_ms: ms,
        });
        self.scroll = 0;
    }

    fn pending_count(&self) -> usize {
        self.queue.pending().len()
    }

    fn flash_on(&self) -> bool {
        // ~1 s on, 1 s off at a 100 ms tick — slow and glanceable, not a rave.
        self.tick % 20 < 10
    }

    fn new_session(&mut self) {
        let n = self.sessions.len() + 1;
        self.sessions.push(Session::new(n, &self.model_label));
        self.active = self.sessions.len() - 1;
        self.dash_sel = self.active;
        self.scroll = 0;
    }

    /// Answer the oldest queued action. Approve runs the captured command
    /// in the session that raised it (elevation runs through the same
    /// captured runner — no TTY, so sudo needs askpass or NOPASSWD; the
    /// output block says so honestly when it fails).
    fn answer_top(&mut self, approve: bool) {
        let Some(item) = self.queue.take_top() else {
            return;
        };
        let outcome = if approve {
            match self.pending_exec.remove(&item.id) {
                Some((sess_idx, cmd)) => {
                    let r = run_captured(&cmd);
                    let summary = format!("✓ approved {} — exit {}", item.title, r.exit);
                    self.push_block_to(
                        sess_idx,
                        cmd,
                        InputMode::Command,
                        r.output,
                        r.exit,
                        r.duration_ms,
                    );
                    summary
                }
                None => format!("✓ approved {}", item.title),
            }
        } else {
            self.pending_exec.remove(&item.id);
            format!("✗ denied {}", item.title)
        };
        self.resolved.push_front(outcome);
        while self.resolved.len() > 20 {
            self.resolved.pop_back();
        }
        // A session clears its flag only when its last item is answered.
        for sess in &mut self.sessions {
            if sess.state == SessionState::NeedsAttention
                && !self.queue.needs_attention(&sess.label)
            {
                sess.state = SessionState::Idle;
            }
        }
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
            InputMode::Agent => {
                if self.agent.is_none() {
                    self.push_block(
                        body,
                        mode,
                        "no endpoint configured — set [provider] base_url in squirm.toml \
                         (or SQUIRM_API_KEY for the key)"
                            .into(),
                        1,
                        0,
                    );
                    self.busy = None;
                    return;
                }
                self.sessions[self.active].state = SessionState::Generating;
                let (res, ms, model) = {
                    let agent = self.agent.as_mut().expect("checked above");
                    let sess = &mut self.sessions[self.active];
                    let model = sess.model.clone();
                    let started = Instant::now();
                    let res = agent.rt.block_on(squirm_agent::run_turn(
                        &agent.client,
                        &mut sess.history,
                        &body,
                    ));
                    (res, started.elapsed().as_millis() as u64, model)
                };
                match res {
                    Ok(turn) => {
                        let (tin, tout, est) = match turn.usage {
                            Some(u) => (u.prompt_tokens, u.completion_tokens, false),
                            None => (estimate_tokens(&body), estimate_tokens(&turn.reply), true),
                        };
                        {
                            let sess = &mut self.sessions[self.active];
                            sess.tokens_in += tin;
                            sess.tokens_out += tout;
                            sess.usage_estimated |= est;
                            sess.state = SessionState::Idle;
                        }
                        self.ledger.record(&model, tin, tout, est);
                        self.push_block(body, mode, turn.reply, 0, ms);
                    }
                    Err(e) => {
                        self.sessions[self.active].state = SessionState::Idle;
                        self.push_block(body, mode, e.to_string(), 1, ms);
                    }
                }
            }
            _ => {
                // Elevation is queued, not run: sudo/doas become an
                // ElevationRequest on the Dashboard feed (docs/SUDO_UX.md —
                // nothing elevated runs without a human answer).
                if let Some((elevator, program, args)) = split_elevation(&body) {
                    let risk = squirm_policy::classify_risk(&program, &args);
                    let req = squirm_policy::ElevationRequest {
                        program,
                        args,
                        justification: format!("operator typed: {body}"),
                        working_dir: Some(
                            std::env::current_dir()
                                .map(|p| p.display().to_string())
                                .unwrap_or_default(),
                        ),
                        risk,
                        follow_up: Vec::new(),
                        elevator: elevator.to_string(),
                    };
                    let title = req.display_command();
                    let detail = req
                        .render_card()
                        .lines()
                        .skip(1)
                        .map(|l| l.trim_end().to_string())
                        .collect();
                    let label = self.sessions[self.active].label.clone();
                    let id = self.queue.push(&label, &title, risk, detail);
                    self.pending_exec.insert(id, (self.active, body.clone()));
                    self.sessions[self.active].state = SessionState::NeedsAttention;
                    self.push_block(
                        body,
                        mode,
                        format!("⚑ queued for approval — press D for the Dashboard (#{id})"),
                        0,
                        0,
                    );
                    self.busy = None;
                    return;
                }
                let r = run_captured(&body);
                self.push_block(body, mode, r.output, r.exit, r.duration_ms);
            }
        }
        self.busy = None;
    }
}

/// `sudo`/`doas` detection: (elevator, program, args). Flags between the
/// elevator and the program are kept in the card's argv (risk classification
/// sees them); the *full original line* is what executes on approval.
fn split_elevation(body: &str) -> Option<(String, String, Vec<String>)> {
    let mut it = body.split_whitespace();
    let elevator = match it.next()? {
        e @ ("sudo" | "doas") => e.to_string(),
        _ => return None,
    };
    let mut pre: Vec<String> = Vec::new();
    let program = loop {
        let w = it.next()?;
        if w.starts_with('-') {
            pre.push(w.to_string());
        } else {
            break w.to_string();
        }
    };
    let mut args: Vec<String> = it.map(String::from).collect();
    args.splice(0..0, pre);
    Some((elevator, program, args))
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
    let context_window = cfg.provider.context_window.unwrap_or(32_768) as u64;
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

    let mut app = App::new(agent, endpoint_label, model_label, context_window);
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
        app.tick += 1;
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

    let ctrl = |c: char| mods.contains(KeyModifiers::CONTROL) && code == KeyCode::Char(c);
    if ctrl('c') {
        app.quit = true;
        return;
    }
    if ctrl('p') {
        app.overlay = Overlay::Palette {
            filter: String::new(),
            sel: 0,
        };
        return;
    }

    // --- Dashboard view owns everything else while it's up ---
    if app.view == View::Dashboard {
        match code {
            KeyCode::Esc | KeyCode::Char('d') => app.view = View::Terminal,
            KeyCode::Left => app.dash_sel = app.dash_sel.saturating_sub(1),
            KeyCode::Right => {
                app.dash_sel = (app.dash_sel + 1).min(app.sessions.len().saturating_sub(1))
            }
            KeyCode::Up => app.dash_sel = app.dash_sel.saturating_sub(GRID_COLS),
            KeyCode::Down => {
                app.dash_sel = (app.dash_sel + GRID_COLS).min(app.sessions.len().saturating_sub(1))
            }
            KeyCode::Enter => {
                app.active = app.dash_sel;
                app.view = View::Terminal;
                app.scroll = 0;
            }
            KeyCode::Char('a') => app.answer_top(true),
            KeyCode::Char('x') => app.answer_top(false),
            KeyCode::Char('n') => app.new_session(),
            _ => {}
        }
        return;
    }

    // --- Terminal view ---
    let plain = mods.is_empty() || mods == KeyModifiers::SHIFT;
    match code {
        KeyCode::Char('r') if ctrl('r') => {
            app.overlay = Overlay::Search {
                query: String::new(),
                sel: 0,
            }
        }
        KeyCode::Char('l') if ctrl('l') => {
            app.sessions[app.active].blocks.clear();
            app.scroll = 0;
        }
        KeyCode::Char('n') if ctrl('n') => app.new_session(),
        KeyCode::Char('a') if ctrl('a') => app.editor.ctrl_a(),
        KeyCode::Char('e') if ctrl('e') => app.editor.ctrl_e(),
        KeyCode::Char('u') if ctrl('u') => app.editor.ctrl_u(),
        KeyCode::Char('k') if ctrl('k') => app.editor.ctrl_k(),
        KeyCode::Char('w') if ctrl('w') => app.editor.ctrl_w(),
        KeyCode::Char('b') if ctrl('b') => app.editor.left(),
        KeyCode::Char('f') if ctrl('f') => app.editor.right(),
        KeyCode::Char('D') if plain && app.editor.is_empty() => {
            app.view = View::Dashboard;
            app.dash_sel = app.active;
        }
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
        ("Dashboard (D)".into(), "dashboard".into()),
        ("New agent session (Ctrl+N)".into(), "newsession".into()),
        ("History search (Ctrl+R)".into(), "search".into()),
        ("Help overlay (?)".into(), "help".into()),
        ("Clear screen (Ctrl+L)".into(), "clear".into()),
        ("Quit (Ctrl+C)".into(), "quit".into()),
    ];
    let f = filter.to_lowercase();
    all.into_iter().filter(|(l, _)| fuzzy(l, &f)).collect()
}

fn fuzzy(label: &str, q: &str) -> bool {
    if q.is_empty() {
        return true;
    }
    let mut it = label.chars().flat_map(char::to_lowercase);
    q.chars().all(|c| it.any(|x| x == c))
}

fn run_palette_action(
    app: &mut App,
    action: &str,
    _terminal: &mut Terminal<ratatui::backend::CrosstermBackend<std::io::Stdout>>,
) {
    match action {
        "dashboard" => {
            app.view = View::Dashboard;
            app.dash_sel = app.active;
        }
        "newsession" => app.new_session(),
        "search" => {
            app.overlay = Overlay::Search {
                query: String::new(),
                sel: 0,
            }
        }
        "help" => app.overlay = Overlay::Help,
        "clear" => {
            app.sessions[app.active].blocks.clear();
            app.scroll = 0;
        }
        "quit" => app.quit = true,
        _ => {}
    }
}

fn draw(f: &mut Frame, app: &App) {
    match app.view {
        View::Terminal => draw_terminal(f, app),
        View::Dashboard => draw_dashboard(f, app),
    }
    // --- overlays ---
    let area = f.area();
    match &app.overlay {
        Overlay::None => {}
        Overlay::Help => draw_centered(f, help_text(area)),
        Overlay::Palette { filter, sel } => draw_centered(f, palette_text(filter, *sel)),
        Overlay::Search { query, sel } => draw_centered(f, search_text(&app.history, query, *sel)),
    }
}

fn draw_terminal(f: &mut Frame, app: &App) {
    let area = f.area();
    let [feed_area, status_area, input_area] = Layout::vertical([
        Constraint::Min(3),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area);

    // --- block feed (active session) ---
    let mut lines: Vec<Line> = Vec::new();
    for b in &app.sessions[app.active].blocks {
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
            format!(
                "Warp Squirminal v{VERSION} — plain=shell · /agent · !command · D dashboard · ?help"
            ),
            Style::default().fg(Color::DarkGray),
        )));
    }
    let visible = feed_area.height as usize;
    let end = lines
        .len()
        .saturating_sub(app.scroll.min(lines.len().saturating_sub(1)));
    let start = end.saturating_sub(visible);
    Paragraph::new(lines[start..end].to_vec()).render(feed_area, f.buffer_mut());

    draw_status(f, status_area, app);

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
}

fn draw_status(f: &mut Frame, status_area: Rect, app: &App) {
    let probe_txt = match &app.probing {
        Probe::Unknown => String::new(),
        Probe::Online(n) => format!("· {n} models ✓"),
        Probe::Offline(e) => format!("· endpoint unreachable: {e}"),
    };
    let pending = app.pending_count();
    let pending_txt = if pending > 0 {
        format!(" · ⚑ {pending} need you (D)")
    } else {
        String::new()
    };
    let (status, status_style) = match &app.busy {
        Some(msg) => (
            format!(" {msg} "),
            Style::default().bg(Color::Yellow).fg(Color::Black),
        ),
        None => (
            format!(
                " {} · {} {} · {} sess{} ",
                app.endpoint_label,
                app.model_label,
                probe_txt,
                app.sessions.len(),
                pending_txt
            ),
            Style::default().bg(Color::DarkGray).fg(Color::Black),
        ),
    };
    Paragraph::new(Line::from(Span::styled(status, status_style)))
        .render(status_area, f.buffer_mut());
}

fn fmt_k(n: u64) -> String {
    if n >= 1000 {
        format!("{:.1}k", n as f64 / 1000.0)
    } else {
        n.to_string()
    }
}

fn draw_dashboard(f: &mut Frame, app: &App) {
    let area = f.area();
    let [tok_area, grid_area, feed_area, hint_area] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(6),
        Constraint::Length(6),
        Constraint::Length(1),
    ])
    .areas(area);

    // --- token ledger by model, live ---
    let mut tok_spans = vec![Span::styled(
        " tokens ",
        Style::default().fg(Color::DarkGray),
    )];
    let total = app.ledger.total();
    if total.requests == 0 {
        tok_spans.push(Span::styled(
            "none yet",
            Style::default().fg(Color::DarkGray),
        ));
    }
    for (model, u) in app.ledger.models() {
        let est = if u.estimated { "~" } else { "" };
        tok_spans.push(Span::styled(
            format!(
                " · {model} ↑{est}{} ↓{est}{} ({})",
                fmt_k(u.tokens_in),
                fmt_k(u.tokens_out),
                u.requests
            ),
            Style::default().fg(Color::Cyan),
        ));
    }
    Paragraph::new(Line::from(tok_spans)).render(tok_area, f.buffer_mut());

    // --- session grid ---
    let rows = app.sessions.len().div_ceil(GRID_COLS).max(1) as u16;
    let cell_w = grid_area.width / GRID_COLS as u16;
    let row_h = (grid_area.height / rows).max(5);
    for (idx, sess) in app.sessions.iter().enumerate() {
        let cell = Rect {
            x: grid_area.x + (idx % GRID_COLS) as u16 * cell_w,
            y: grid_area.y + (idx / GRID_COLS) as u16 * row_h,
            width: cell_w.saturating_sub(1),
            height: row_h.saturating_sub(1),
        };
        if cell.width < 12 || cell.height < 4 {
            continue;
        }
        let selected = idx == app.dash_sel;
        let needs = sess.state == SessionState::NeedsAttention;
        let border = if needs && app.flash_on() {
            Color::Red
        } else if needs {
            Color::DarkGray
        } else if selected {
            Color::Cyan
        } else {
            Color::DarkGray
        };
        let active_mark = if idx == app.active { "●" } else { "○" };
        let frame = TBlock::bordered()
            .border_style(Style::default().fg(border))
            .title(Line::from(vec![
                Span::styled(
                    format!(" {active_mark} {} ", sess.label),
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(sess.model.clone(), Style::default().fg(Color::DarkGray)),
            ]));
        let inner = frame.inner(cell);
        frame.render(cell, f.buffer_mut());

        let state_line = match sess.state {
            SessionState::Idle => Span::styled("idle", Style::default().fg(Color::DarkGray)),
            SessionState::Generating => Span::styled(
                "generating…",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            SessionState::NeedsAttention => Span::styled(
                format!("⚑ {} need you", app.queue.pending_for(&sess.label)),
                Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
            ),
        };
        let est = if sess.usage_estimated { "~" } else { "" };
        let ctx = sess.ctx_pct(app.context_window);
        let ctx_color = if ctx >= 85 {
            Color::Red
        } else if ctx >= 60 {
            Color::Yellow
        } else {
            Color::Green
        };
        let lines = vec![
            Line::from(state_line),
            Line::from(Span::styled(
                format!(
                    "tok ↑{est}{} ↓{est}{}",
                    fmt_k(sess.tokens_in),
                    fmt_k(sess.tokens_out)
                ),
                Style::default().fg(Color::Gray),
            )),
            Line::from(vec![
                Span::styled("ctx ", Style::default().fg(Color::Gray)),
                Span::styled(format!("{ctx}%"), Style::default().fg(ctx_color)),
            ]),
            Line::from(Span::styled(
                sess.last_cmd
                    .as_deref()
                    .map(|c| truncate(c, inner.width.saturating_sub(1) as usize))
                    .unwrap_or_else(|| "—".into()),
                Style::default().fg(Color::DarkGray),
            )),
        ];
        Paragraph::new(lines).render(inner, f.buffer_mut());
    }

    // --- actions-required feed ---
    let mut feed: Vec<Line> = Vec::new();
    let pending = app.queue.pending();
    if pending.is_empty() {
        feed.push(Line::from(Span::styled(
            "nothing needs you — all quiet",
            Style::default().fg(Color::DarkGray),
        )));
    }
    for item in pending.iter().take(3) {
        let risk_color = match item.risk {
            squirm_policy::Risk::Low => Color::Green,
            squirm_policy::Risk::Medium => Color::Yellow,
            squirm_policy::Risk::High => Color::Red,
        };
        feed.push(Line::from(vec![
            Span::styled(
                format!("#{} ", item.id),
                Style::default().fg(Color::DarkGray),
            ),
            Span::styled(format!("{:?} ", item.risk), Style::default().fg(risk_color)),
            Span::styled(
                format!("[{}] ", item.session),
                Style::default().fg(Color::Cyan),
            ),
            Span::styled(item.title.clone(), Style::default().fg(Color::White)),
        ]));
    }
    if pending.len() > 3 {
        feed.push(Line::from(Span::styled(
            format!("  … and {} more", pending.len() - 3),
            Style::default().fg(Color::DarkGray),
        )));
    }
    for done in app.resolved.iter().take(2) {
        feed.push(Line::from(Span::styled(
            done.clone(),
            Style::default().fg(Color::DarkGray),
        )));
    }
    let feed_frame = TBlock::bordered().title(" actions required ");
    let inner = feed_frame.inner(feed_area);
    feed_frame.render(feed_area, f.buffer_mut());
    Paragraph::new(feed).render(inner, f.buffer_mut());

    Paragraph::new(Line::from(Span::styled(
        " ←→↑↓ select · Enter open · a approve · x deny · n new session · d back ",
        Style::default().fg(Color::Black).bg(Color::DarkGray),
    )))
    .render(hint_area, f.buffer_mut());
}

fn truncate(s: &str, w: usize) -> String {
    let mut out: String = s.chars().take(w.saturating_sub(1)).collect();
    if out.chars().count() < s.chars().count() {
        out.push('…');
    }
    out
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
        Line::from("  Ctrl+N         new agent session"),
        Line::from("  D              dashboard (sessions · tokens · approvals)"),
        Line::from("  Ctrl+A/E/U/K/W readline editing"),
        Line::from("  Alt+←/→        word motion"),
        Line::from("  PgUp/PgDn      scroll blocks"),
        Line::from("  Ctrl+L         clear · Ctrl+C quit · Esc clear input"),
        Line::from("  dashboard: ←→↑↓ select · Enter open · a/x approve/deny"),
    ];
    if wide {
        lines.push(Line::from(""));
        lines.push(Line::from("modes: plain = shell · ! = command · / = agent"));
        lines.push(Line::from(
            "sudo/doas lines queue on the dashboard — nothing elevated runs unasked",
        ));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elevation_split() {
        let (e, p, a) = split_elevation("sudo apt-get install ripgrep").unwrap();
        assert_eq!((e.as_str(), p.as_str()), ("sudo", "apt-get"));
        assert_eq!(a, vec!["install", "ripgrep"]);
        let (_, p, a) = split_elevation("sudo -E rm -rf /tmp/x").unwrap();
        assert_eq!(p, "rm");
        assert_eq!(a, vec!["-E", "-rf", "/tmp/x"]);
        assert!(split_elevation("echo sudo").is_none());
        assert!(split_elevation("sudo").is_none());
    }

    fn bare_app() -> App {
        App::new(None, "no endpoint".into(), "test-model".into(), 1000)
    }

    #[test]
    fn sudo_queues_instead_of_running() {
        let mut app = bare_app();
        app.editor.set("!sudo reboot now");
        app.submit();
        assert_eq!(app.pending_count(), 1);
        assert_eq!(app.sessions[0].state, SessionState::NeedsAttention);
        let item = &app.queue.pending()[0];
        assert_eq!(item.risk, squirm_policy::Risk::High); // reboot is High
        assert!(item.title.contains("reboot"));
    }

    #[test]
    fn deny_leaves_no_execution_and_clears_flag() {
        let mut app = bare_app();
        app.editor.set("!sudo touch /tmp/squirm-should-not-exist");
        app.submit();
        app.answer_top(false);
        assert_eq!(app.pending_count(), 0);
        assert_eq!(app.sessions[0].state, SessionState::Idle);
        assert_eq!(app.resolved.len(), 1);
        assert!(app.resolved[0].starts_with("✗ denied"));
        assert!(!std::path::Path::new("/tmp/squirm-should-not-exist").exists());
    }

    #[test]
    fn approve_executes_and_lands_a_block_in_the_raising_session() {
        let mut app = bare_app();
        app.editor.set("!sudo echo approved-run");
        app.submit();
        app.answer_top(true);
        let sess = &app.sessions[0];
        let block = sess
            .blocks
            .iter()
            .find(|b| b.command.contains("approved-run") && b.mode == InputMode::Command)
            .expect("approved command ran as a block in the raising session");
        // Whether sudo echo succeeds depends on the host; the block must
        // exist and carry *some* honest exit code either way.
        assert!(matches!(block.exit.0, 0 | 1 | 126 | 127));
        assert_eq!(sess.state, SessionState::Idle);
        assert_eq!(app.pending_count(), 0);
    }

    #[test]
    fn sessions_are_independent_and_flash_logic_is_tick_driven() {
        let mut app = bare_app();
        app.new_session();
        assert_eq!(app.sessions.len(), 2);
        assert_eq!(app.active, 1);
        app.editor.set("!sudo systemctl stop firewalld");
        app.submit();
        assert!(app.queue.needs_attention("agent 2"));
        assert!(!app.queue.needs_attention("agent 1"));
        app.tick = 0;
        assert!(app.flash_on());
        app.tick = 15;
        assert!(!app.flash_on());
    }

    #[test]
    fn no_agent_agent_mode_says_so() {
        let mut app = bare_app();
        app.editor.set("/hello");
        app.submit();
        let b = app.sessions[0].blocks.last().unwrap();
        assert!(!b.succeeded());
        assert!(b.output.contains("no endpoint"));
    }
}
