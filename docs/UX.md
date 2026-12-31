# UX specification — parity with Warp and Zap, in both GUI and TUI

Standing requirement (owner, 2026-12-29): *usability must be as good as Zap
and Warp Terminal in both GUI and TUI; designed effectively and
intuitively.* This doc makes that concrete and testable. Every release gets
reviewed against it; a feature that isn't usable is not done.

## North star

A user who has never seen squirm can, **without reading any docs**:
run a command, scroll back through prior command+output, ask the agent
something with `/`, get a readable answer with copyable code, approve or
deny a sudo request understanding exactly what runs and why, and find
every setting from the keyboard. Target: productive in 10 minutes.

## The Warp/Zap interaction model we adopt (and why it works)

1. **Blocks.** Every command and its output form one block: navigable
   (↑/↓ or j/k between prompts), individually copyable, collapsible,
   searchable (`/` inside scrollback). This is Warp's core insight — the
   terminal stops being a tape and becomes a list of units. Zap keeps it;
   we keep it.
2. **A real input editor.** The prompt is a text field, not a line buffer:
   arrow keys, word-wise motion (Ctrl/Alt+←/→), Home/End, Ctrl+A/E/U/K/W,
   selection + clipboard, Shift+Enter for multiline, visible cursor.
   (Warp's single biggest usability win over stock terminals — and the
   exact thing our scaffold lacks today.)
3. **Prefix model, no modes.** `/` = agent, `!` = run in terminal directly
   (owner's original spec), plain text = shell. Never a modal editor that
   traps the user; Esc always cancels the current thing and never quits
   the app.
4. **History that searches.** ↑ walks history; Ctrl+R opens fuzzy search
   over history (with exit codes and timestamps shown).
5. **Autocomplete.** Tab accepts a suggestion; suggestions come from
   history + binary/subcommand knowledge (syntax-aware, like Warp's
   command completions); inline ghost text, never a blocking popup.
6. **Command palette.** Ctrl+P (TUI) / Ctrl+P or Cmd+P (GUI): every action,
   setting, and slash-command reachable by typing its name. If a shortcut
   exists, it's in the palette; if it's in the palette, it's documented in
   the `?` help overlay.
7. **Agent answers are first-class output.** Streaming render, Markdown
   (with CJK-safe wrapping — Zap learned this the hard way), fenced code
   with `[c]` copy affordance, visible "what the agent wants to run"
   preview, Esc cancels generation mid-stream, model + endpoint shown in
   the status bar.
8. **Elevation cards are unmissable.** Our differentiator (docs/SUDO_UX.md):
   readable command, mandatory justification, explicit y/n/e/d, never
   auto-dismissed, full record in session history.
9. **Notifications, not interruptions.** Zap-style center: long-running
   command finished, agent answered while you scrolled away. Bell only on
   demand.
10. **Zero-friction first run.** On launch with no endpoint configured:
    probe common local endpoints (11434, 8000, configured router), offer a
    3-line setup wizard, and show one example command. No config-file
    reading required to get value.

## "Intuitive" made testable

* **Discoverability:** `?` help overlay everywhere; hint bar under the
  prompt shows the three prefixes until the user has used each once.
* **Visible state:** status bar always shows endpoint, model, connection
  state, and (when relevant) elapsed time + spinner for running commands.
* **Errors with a path:** every error states what failed, why, and the next
  action (our AiError strings already follow this; keep it).
* **Reversibility:** closing a tab/split is undoable; nothing destructive
  happens without a card.
* **Latency honesty:** anything >200ms shows progress; the app is never
  silently frozen (render loop is separate from I/O — architecture D-decision).
* **Consistency:** identical keybindings across GUI and TUI wherever the
  platform allows; deviations listed here, not invented per-screen.

## Keybinding baseline (both UIs)

| Keys | Action |
|------|--------|
| `/` at prompt | agent input |
| `!` at prompt | run in terminal (block) |
| ↑ / ↓ | history / block navigation (scrollback focus) |
| Ctrl+R | fuzzy history search |
| Ctrl+P | command palette |
| Tab / Shift+Tab | accept / cycle completion |
| Ctrl+A/E/U/K/W, Alt+←/→ | editor motion & kill (readline set) |
| Ctrl+Shift+C / Ctrl+Shift+V | copy/paste (Ctrl+C = SIGINT, sacred) |
| Esc | cancel current thing (generation, search, card focus) — never quit |
| Ctrl+T / Ctrl+W | new tab / close tab |
| Ctrl+N | new agent session |
| `D` at empty prompt | Dashboard (watch page) |
| Ctrl+Shift+Enter | run selected elevation card action after review |
| `?` | help overlay |

Remappable via `squirm.toml [keys]` (v0.4); defaults above are frozen.

## GUI-specific (v0.3+)

GPU-rendered blocks; tabs + splits; per-block actions on hover (copy,
rerun, share-as-file); theme detection (KDE/GTK) with in-app override;
Wayland **and** X11 including fractional scaling; native-feeling
clipboard (primary + clipboard); font with Nerd Font fallback.

## TUI-specific

Same prefixes/palette as GUI (the TUI is a twin, not a subset); mouse
support for selection and block click; copy-mode with scrollback that
survives the app's own redraws; 60fps budget: fuzzy search over 10k
history entries stays under one frame.

## Dashboard (the watch page)

One page you can leave up: everything is glanceable, nothing demands
attention until it does. The data model lives in `squirm-dashboard` so
both twins render the same truth.

* **Session grid** — one card per agent session: state (`idle` /
  `generating…` / `⚑ N need you`), tokens ↑/↓, context-window fill %,
  last command. `●` marks the session the terminal view is showing.
* **Token ledger by model** — live totals per model along the top.
  Endpoint-reported usage is authoritative; when an endpoint omits
  `usage`, counts fall back to a chars/4 estimate and **always** render
  with a `~` prefix. An estimate is never shown as fact.
* **Actions required** — the single funnel for "the human must answer":
  elevation requests and other policy-gated decisions queue here
  oldest-first with risk colouring. `a` approves, `x` denies; answered
  items move to a short resolved history. A session with pending items
  **flashes slowly** (~1 s period) until answered.
* **Elevation contract** — a `sudo`/`doas` line never executes directly;
  it becomes an `ElevationRequest` card in the feed (docs/SUDO_UX.md:
  nothing elevated runs without a human answer). Approving runs the
  original line through the captured runner.
* **TUI keys** — `D` opens (empty prompt); ←→↑↓ select, Enter opens the
  selected session, `n` new session, `a`/`x` approve/deny the head of
  the feed, `d`/Esc back to the terminal.
* **GUI** — same views arrive with the renderer (v0.3); the parity rule
  holds: twin, not subset.

## Parity matrix (living — update each release)

| Capability | Warp | Zap | squirm target |
|------------|------|-----|---------------|
| Blocks | ✓ | ✓ | v0.2 (TUI), v0.3 (GUI) |
| Real input editor | ✓ | ✓ | v0.2 |
| `/` agent, `!` terminal | ✓ | ✓ | v0.2 (already the model) |
| Ctrl+R history search | ✓ | ✓ | v0.2 |
| Autocomplete | ✓ | ✓ | v0.3 |
| Command palette | ✓ | ✓ | v0.2 skeleton, v0.3 full |
| Streaming agent + MD | ✓ | ✓ | v0.3 |
| Elevation cards | ✗ | ✗ | **ours, v0.2** |
| Dashboard: sessions · tokens/model · approvals | ✗ | ✗ | **ours, v0.2 (TUI), v0.3 (GUI)** |
| Notification center | ✓ | ✓ | v0.4 |
| Themes / remapping | ✓ | ✓ | v0.4 |
| SSH host manager | ✓ | ✓ | post-1.0 (docs/ROADMAP) |
| PQ-hybrid TLS, no telemetry | ✗ | ✗ | **ours, shipped** |

While the agent generates, both twins show the shared **Squorping**
indicator (`squirm_terminal::SQUORPING_MESSAGE` / `squorping_with(model)`)
— our rename of Warp's "Warping…" spinner, model-named when known. One
constant in `squirm-terminal`; neither twin may hardcode its own wording.

## Review gate

Before any release tag: run the dogfood checklist (fresh machine →
first-run wizard → run 5 commands → Ctrl+R → ask agent → elevation card →
palette → help overlay) and record results in the release PR/commit
message. Gaps become issues, not vibes.
