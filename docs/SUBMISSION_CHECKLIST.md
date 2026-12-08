# Submission checklist (deadline 8 Dec 2026, end of day)

The original rules page says 6 Dec; the extended deadline is 8 Dec 2026 (see [SNH26_RULES.md](SNH26_RULES.md)). Tick each box yourself. Do the checks in a **private / incognito window, signed out of Google and GitHub**, because that is what a judge sees.

## Before the checks

- [ ] Redeployed with a new Velona key and the old one revoked ([DEPLOY.md](DEPLOY.md)); `scripts\smoke_live.ps1 https://<fqdn>` prints ALL PASS.
- [ ] Pushed `main`; `git status` clean; `just presubmit` passes on a fresh clone.
- [ ] Form placeholders in [SNH26_SUBMISSION_FORM.md](SNH26_SUBMISSION_FORM.md) replaced: registration ID, project ID, full name, email, mobile, PPT link, repo URL, video link.

## Open each link in a private window

- [ ] **Repository** opens without signing in; README top block reads correctly; the latest commit is the one you mean to submit.
- [ ] **Demo URL** loads; `/health` says `ok`; ask one Easy and one High-risk question and see an answer or the KCC hand-off.
- [ ] **Video link** plays signed out, with sound, to the end.
- [ ] **PPT link** opens signed out and shows every slide.

## Drive

- [ ] Every Drive link (PPT, video, backup if shared) is set to **Anyone with the link can view**; re-open each in the private window to confirm.
- [ ] Video is **under 5:00** (check the player's duration, not the file name).

## Form

- [ ] Every required field filled: Proposed Solution is at most 1,500 characters and Problem Statement at most 800 (`just presubmit` prints both counts).
- [ ] Technologies Used lists every outside model, API and dataset (Velona gateway, Gemini 3.8 Flash, DeepSeek v4.1 Flash, Groq Whisper, BhashaBench-Krishi, KCC data, CIB&RC label list).
- [ ] No claim that is not in a committed result file: the live design has no held-out result for High risk (say so if asked).

## Backup

- [ ] Zip the repo and `results/` (without `.env` and `target/`) and upload to Drive.
- [ ] Do not put a key in the zip: `grep -r "gsk_\|sk-" .` finds nothing.

## After submitting

- [ ] Take a **screenshot of the submission confirmation** (with the date and time visible) and keep it with the backup.
- [ ] Rotate or revoke the demo key after judging ends (7 to 13 Dec) or when the daily cap is no longer needed.
