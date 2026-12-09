# Submission checklist

Deadline: 8 Dec 2026, end of day. The original rules page says 6 Dec; the extension is in [SNH26_RULES.md](SNH26_RULES.md). Do every check in a **private / incognito window, signed out of Google and GitHub**, because that is what a judge sees.

```mermaid
flowchart LR
    A[Before the checks] --> B[Open each link signed out]
    B --> C[Drive sharing]
    C --> D[Form]
    D --> E[Backup]
    E --> F[After submitting]
```

## Before the checks

| Done | Item |
|---|---|
| [ ] | Redeployed with a new Velona key and the old one revoked ([DEPLOY.md](DEPLOY.md)). `scripts\smoke_live.ps1 https://<fqdn>` prints ALL PASS |
| [ ] | Pushed `main`. `git status` clean. `just presubmit` passes on a fresh clone |
| [ ] | Placeholders in [SNH26_SUBMISSION_FORM.md](SNH26_SUBMISSION_FORM.md) replaced: registration ID, project ID, full name, email, mobile, PPT link, repo URL, video link |

## Open each link in a private window

| Done | Link | What to see |
|---|---|---|
| [ ] | Repository | Opens without signing in. README top block reads correctly. The latest commit is the one you mean to submit |
| [ ] | Demo URL | Loads. `/health` says `ok`. One Easy and one High-risk question give an answer or the KCC hand-off |
| [ ] | Video | Plays signed out, with sound, to the end |
| [ ] | PPT | Opens signed out and shows every slide |

## Drive

| Done | Item |
|---|---|
| [ ] | Every Drive link (PPT, video, shared backup) is **Anyone with the link can view**. Re-open each in the private window |
| [ ] | Video is **under 5:00** (check the player's duration, not the file name) |

## Form

| Done | Item |
|---|---|
| [ ] | Every required field filled. Proposed Solution at most 1,500 characters, Problem Statement at most 800 (`just presubmit` prints both counts) |
| [ ] | Technologies Used lists every outside model, API and dataset: Velona gateway, Gemini 3.8 Flash, DeepSeek v4.1 Flash, Groq Whisper, BhashaBench-Krishi, KCC data, CIB&RC label list |
| [ ] | No claim that is not in a committed result file. The live design has no held-out result for High risk (say so if asked) |

## Backup

| Done | Item |
|---|---|
| [ ] | Zip the repo and `results/` (without `.env` and `target/`) and upload to Drive |
| [ ] | No key in the zip: `grep -r "gsk_\|sk-" .` finds nothing |

## After submitting

| Done | Item |
|---|---|
| [ ] | Screenshot of the submission confirmation, with date and time visible, kept with the backup |
| [ ] | Rotate or revoke the demo key after judging ends (7 to 13 Dec) or when the daily cap is no longer needed |
