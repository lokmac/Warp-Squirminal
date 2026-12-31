#!/usr/bin/env bash
# Daily upstream sync — keeps this checkout current and surfaces what the
# upstream ecosystems changed since the last run.
#
# Policy (docs/PRIOR_ART.md, docs/SECURITY.md):
#   * Our own `main` is fast-forward pulled (mechanical, safe).
#   * warpdotdev/Warp and zerx-lab/zap are PRIOR ART, watched for ideas and
#     security fixes. Their code is AGPL and architecturally divergent —
#     nothing is auto-merged. New commits are digested; security-relevant
#     ones are flagged for deliberate porting. Dependency CVEs for OUR tree
#     are handled by cargo-audit (security-scan.sh) + Dependabot.
set -euo pipefail
cd "$(dirname "$0")/.."

STATE=".reference/upstream-state.json"
mkdir -p .reference
[ -f "$STATE" ] || echo '{}' > "$STATE"

echo "== upstream sync $(date -u +%FT%TZ) =="

# 1) Our own repo (multi-host: CI/other machines may have pushed).
echo "-- origin/main --"
git fetch -q origin main
LOCAL=$(git rev-parse HEAD)
REMOTE=$(git rev-parse origin/main)
if [ "$LOCAL" != "$REMOTE" ]; then
    if git merge-base --is-ancestor HEAD origin/main; then
        git merge --ff-only -q origin/main && echo "fast-forwarded to $REMOTE"
    elif git merge-base --is-ancestor origin/main HEAD; then
        echo "local main AHEAD of origin/main by $(git rev-list --count origin/main..HEAD) commit(s) — nothing to pull; push pending"
    else
        echo "DIVERGED from origin/main — reconcile manually (no auto-merge)"
    fi
else
    echo "up to date"
fi

# 2) Watched upstreams: digest new commits since last seen SHA.
watch() {
    local name="$1" url="$2"
    local dir=".reference/$name"
    if [ ! -d "$dir/.git" ]; then
        git clone --quiet --filter=blob:none "$url" "$dir"
    else
        git -C "$dir" fetch --quiet origin
    fi
    local prev cur
    prev=$(python3 -c "import json;print(json.load(open('$STATE')).get('$name',''))" 2>/dev/null || true)
    cur=$(git -C "$dir" rev-parse origin/HEAD 2>/dev/null || git -C "$dir" rev-parse origin/main)
    if [ -z "$prev" ] || ! git -C "$dir" cat-file -e "$prev" 2>/dev/null; then
        echo "-- $name: baseline set at ${cur:0:9} (no history digest on first run)"
    elif [ "$prev" = "$cur" ]; then
        echo "-- $name: no new commits"
    else
        local n
        n=$(git -C "$dir" rev-list --count "$prev..$cur")
        echo "-- $name: $n new commit(s) since ${prev:0:9} --"
        git -C "$dir" log --format='  %h %ad %s' --date=short "$prev..$cur" | head -40
        local sec
        sec=$(git -C "$dir" log --format='%h %s' "$prev..$cur" \
              | grep -iE 'secur|vuln|cve|exploit|sandbox|privilege|auth|token|tls|crypto|injection' || true)
        if [ -n "$sec" ]; then
            echo "  ** SECURITY-RELEVANT — evaluate for porting into squirm **"
            echo "$sec" | sed 's/^/    /'
        fi
    fi
    python3 - "$STATE" "$name" "$cur" <<'PY'
import json, sys
p, name, cur = sys.argv[1], sys.argv[2], sys.argv[3]
d = json.load(open(p))
d[name] = cur
json.dump(d, open(p, "w"), indent=1)
PY
}

watch warp https://github.com/warpdotdev/Warp.git
watch zap  https://github.com/zerx-lab/zap-warp.git
watch zap-ng https://github.com/q0wkp/zap-ng.git

echo "== sync complete =="
