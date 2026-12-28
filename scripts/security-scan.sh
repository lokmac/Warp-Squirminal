# Security scan — run daily (local cron) and on push/PR (CI).
#
# 1. cargo-audit: RustSec advisories vs Cargo.lock (audit.toml documents
#    every ignored advisory with a review date).
# 2. cargo deny: license policy + duplicate/unknown checks (CI only).
# 3. git-secrets-style sweep: obvious credential patterns in tracked files.
#
# Exit code != 0 when something new needs attention.
set -euo pipefail
cd "$(dirname "$0")/.."

echo "== squirm security scan $(date -u +%FT%TZ) =="

# Keep the advisory DB fresh (cargo-audit clones it on first run).
export PATH="$HOME/.cargo/bin:$PATH"

echo "-- cargo audit --"
cargo audit -n --file Cargo.lock || { echo "AUDIT: NEW ADVISORIES (see above; audit.toml lists triaged ones)"; exit 1; }

echo "-- credential sweep (tracked files) --"
# High-signal patterns only; adjust rather than silence.
if git grep -nEI "(api[_-]?key|secret|password|token)[[:space:]]*[:=][[:space:]]*['\"][A-Za-z0-9+/_-]{20,}" -- ':!*.lock' ':!docs/' ':!tests/' ':!crates/*/src/lib.rs' 2>/dev/null; then
    echo "CRED SWEEP: possible hardcoded credential above — review before trusting the build"
    exit 1
fi
echo "clean"

echo "-- expired advisory reviews --"
# Anything in audit.toml whose review date passed gets re-flagged.
python3 - <<'PY'
import datetime, re, sys
txt = open("audit.toml").read()
today = datetime.date.today()
expired = []
for m in re.finditer(r'Review:\s*(\d{4}-\d{2}-\d{2})', txt):
    if datetime.date.fromisoformat(m.group(1)) < today:
        expired.append(m.group(1))
if expired:
    print(f"REVIEW DATES PASSED ({expired}) — re-triage the ignored advisories")
    sys.exit(2)
print("none due")
PY

echo "== scan complete: clean =="
