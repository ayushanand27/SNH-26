#!/usr/bin/env bash
# Pre-submission checks. Run from the repo root: scripts/presubmit.sh (or `just presubmit`).
# Exit code 0 only if every check passes.
set -u
cd "$(git rev-parse --show-toplevel)" || exit 2
fail=0
ok()  { printf 'ok    %s\n' "$1"; }
bad() { printf 'FAIL  %s\n' "$1"; fail=1; }

# 1. No secrets in the tree or in history. Patterns are real key prefixes with a
#    body, so docs that merely name a prefix do not match.
pat='(key_live_|key_trial_|gsk_|sk-|AIza|hf_)[A-Za-z0-9_-]{20,}'
# Fake keys in tests are named TEST_KEY and are not counted.
git grep -InE "$pat" -- . ':!scripts/presubmit.sh' | grep -v "TEST_KEY" >/tmp/presubmit_tree.txt || true
if [[ -s /tmp/presubmit_tree.txt ]]; then
  bad "secret-like string in the tree (first match: $(head -1 /tmp/presubmit_tree.txt | cut -d: -f1,2))"
else ok "no secret-like strings in the tree"; fi
git log --all -p --format= -- . ':!scripts/presubmit.sh' | grep -E "^\+.*($pat)" | grep -v "TEST_KEY" >/tmp/presubmit_hist.txt || true
if [[ -s /tmp/presubmit_hist.txt ]]; then
  bad "secret-like string in git history ($(wc -l </tmp/presubmit_hist.txt) added lines; rotate the key and rewrite history)"
else ok "no secret-like strings in git history"; fi
if git ls-files | grep -qE '(^|/)\.env$'; then bad ".env is tracked"; else ok ".env is not tracked"; fi

# 2. No media files tracked.
media=$(git ls-files | grep -iE '\.(jpe?g|mp3|mpe?g|mp4|wav|m4a|webm)$' || true)
if [[ -n "$media" ]]; then bad "media files tracked: $(echo "$media" | head -3 | tr '\n' ' ')"; else ok "no jpg, mp3, mpeg or mp4 files tracked"; fi

# 3. Links resolve offline.
if python3 scripts/check_links.py >/tmp/presubmit_links.txt 2>&1; then ok "$(tail -1 /tmp/presubmit_links.txt)"; else bad "links: $(tail -3 /tmp/presubmit_links.txt | tr '\n' ' ')"; fi

# 4. Numbers have sources.
if python3 scripts/numbers.py --check >/tmp/presubmit_numbers.txt 2>&1; then ok "$(tail -1 /tmp/presubmit_numbers.txt)"; else bad "numbers: $(head -3 /tmp/presubmit_numbers.txt | tr '\n' ' ')"; fi

# 5. Form character counts (Problem Statement <= 800, Proposed Solution <= 1500).
counts=$(python3 - <<'PY'
import re
s = open("docs/SNH26_SUBMISSION_FORM.md", encoding="utf-8").read()
def field(name):
    m = re.search(r"### " + name + r"[^\n]*\n\n> (.+?)\n", s)
    return len(m.group(1)) if m else -1
print(field("Problem Statement"), field("Proposed Solution"))
PY
)
ps=${counts% *}; sol=${counts#* }
if [[ "$ps" -ge 1 ]] && [[ "$ps" -le 800 ]]; then ok "Problem Statement $ps characters (limit 800)"; else bad "Problem Statement $ps characters (limit 800)"; fi
if [[ "$sol" -ge 1 ]] && [[ "$sol" -le 1500 ]]; then ok "Proposed Solution $sol characters (limit 1500)"; else bad "Proposed Solution $sol characters (limit 1500)"; fi

# 6. README under 150 lines.
n=$(wc -l <README.md)
if [[ "$n" -lt 150 ]]; then ok "README is $n lines (limit 150)"; else bad "README is $n lines (limit 150)"; fi

# 7. Working tree clean.
if [[ -z "$(git status --porcelain)" ]]; then ok "git status clean"; else bad "git status not clean: $(git status --porcelain | head -3 | tr '\n' ' ')"; fi

[[ "$fail" -eq 0 ]] && echo "presubmit: all checks passed" || echo "presubmit: FAILED"
exit "$fail"
