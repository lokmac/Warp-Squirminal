# Sudo UX — transparency is the trust model

Anything that would run as root goes through `squirm-policy`. The rules are
enforced in code, not convention:

1. **No justification, no prompt.** An `ElevationRequest` with an empty
   `justification` is rejected before any UI is shown. Agents must explain
   themselves.
2. **The card always shows:**
   * the command in readable, shell-quoted form (`display_command()`),
   * the working directory (if relevant),
   * a risk level (low / medium / high),
   * the *why* in plain language,
   * the follow-up commands the workflow intends next, so the human sees the
     road ahead, not just the next step.
3. **Explicit approval, every time.** No "remember for this session" by
   default; a future "always allow X" opt-in will be per-exact-command and
   visible in settings.
4. **Display ≠ execution.** The card renders from a shell-quoted view, but
   execution always uses the argv list directly — a quoting bug in the
   display layer can never change what runs.
5. **No secrets in argv.** Passwords are supplied via `sudo -S` stdin or an
   askpass helper, never command-line arguments, never logs.
6. **Audit trail.** Every approval decision (approve/deny/edit, who, when,
   what) is appended to the local session log.

Example card (rendered by `ElevationRequest::render_card()`):

```
── sudo approval requested ─────────────────────────
command : sudo apt-get install -y ripgrep
risk    : Medium
why     : ripgrep is needed by the build pipeline and apt-get requires root.

[y] approve   [n] deny   [e] edit   [d] show detail
```

The same renderer feeds the GUI dialog and the TUI overlay, so what you
approve is literally what the policy engine saw.
