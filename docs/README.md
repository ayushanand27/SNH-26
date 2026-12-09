# Documentation index

Start with the root [README](../README.md). Everything below is grouped by the question it answers.

```mermaid
flowchart LR
    A[What was asked] --> B[How it works]
    B --> C[Evidence]
    C --> D[Limits and disclosure]
    D --> E[Submission]
```

## What was asked and how it is met

| Doc | Read it for |
|-----|-------------|
| [PROBLEM.md](PROBLEM.md) | The problem statement, verbatim |
| [REQUIREMENTS.md](REQUIREMENTS.md) | Each requirement and judging criterion mapped to code, tests and a command to see it |

## How it works

| Doc | Read it for |
|-----|-------------|
| [ARCHITECTURE.md](ARCHITECTURE.md) | Crates, modules, data flow, trace format |
| [INTERFACES.md](INTERFACES.md) | Module contracts |
| [CALCULATIONS.md](CALCULATIONS.md) | Every formula with a worked example (cost, confidence, ECE, bootstrap) |
| [DOSE_GATE.md](DOSE_GATE.md), [DOSE_EVIDENCE.md](DOSE_EVIDENCE.md), [DOSE_REVIEW_SHEET.csv](DOSE_REVIEW_SHEET.csv) | The safety gate, the label evidence behind its table, and the row review sheet |
| [GUARDRAILS.md](GUARDRAILS.md) | Input and output guards |
| [MEDIA_EVAL.md](MEDIA_EVAL.md), [MEDIA_EVAL_TABLES.md](MEDIA_EVAL_TABLES.md) | Twelve voice notes and twelve photos through the live build, with the generated tables |
| [THREE_TIER.md](THREE_TIER.md), [LIVE_POLICIES.md](LIVE_POLICIES.md) | Optional policies (three-tier, calibrated), voice and photo input |

## Evidence

| Doc | Read it for |
|-----|-------------|
| [RESULTS.md](RESULTS.md) | Current results, each with its source file |
| [NUMBERS.md](NUMBERS.md) | Every headline number and the file and line it comes from |
| [IMPACT.md](IMPACT.md) | Who it helps and what is measured, scoped to the evidence |
| [LIMITATIONS.md](LIMITATIONS.md) | What is not shown, failure modes, prior art |
| [EVIDENCE_SIGNAL.md](EVIDENCE_SIGNAL.md) | Dev measurements behind the current design (how the current design was chosen) |
| [EXPERIMENT_V5.md](EXPERIMENT_V5.md), [EXPERIMENT.md](EXPERIMENT.md), [EXPERIMENT_V4.md](EXPERIMENT_V4.md) | Pre-registered protocols (test_v5, test_v3, test_v4) |
| [HISTORY.md](HISTORY.md) | Earlier runs (v1 to v4) and older traces |
| [LOAD_TEST.md](LOAD_TEST.md) | Throughput and rate-limit behaviour |
| [AUDIT.md](AUDIT.md) | Audit log format |

## Run it, deploy it

| Doc | Read it for |
|-----|-------------|
| [CLI.md](CLI.md) | Every command and flag |
| [PROVIDERS.md](PROVIDERS.md) | Using another OpenAI-compatible provider |
| [DEPLOY.md](DEPLOY.md) | Docker and Azure Container Apps; redeploy with a new key |

## Project and submission

| Doc | Read it for |
|-----|-------------|
| [DECISIONS.md](DECISIONS.md) | Design decisions and the alternatives rejected |
| [CODING_STANDARDS.md](CODING_STANDARDS.md) | Rules the code follows |
| [REPRODUCE.md](REPRODUCE.md), [MODELS.md](MODELS.md) | Run it; routes and prices |
| [THIRD_PARTY.md](THIRD_PARTY.md) | Outside models, data and papers |
| [MODELS_TRIED.md](MODELS_TRIED.md) | Every model called during development, with calls and ₹ (a billing log, not a benchmark) |
| [REMOVED.md](REMOVED.md) | Files removed as stale, and what each held |
| [DEMO_SCRIPT.md](DEMO_SCRIPT.md) | Demo shot list |
| [SNH26_RULES.md](SNH26_RULES.md), [SNH26_PPT_FORMAT.md](SNH26_PPT_FORMAT.md), [SNH26_PPT_OUTLINE.md](SNH26_PPT_OUTLINE.md), [SNH26_SUBMISSION_FORM.md](SNH26_SUBMISSION_FORM.md) | Hackathon rules and templates |
| [FARMER_INTERVIEW.md](FARMER_INTERVIEW.md) | Interview guide for farmers |
| [FARMER_NOTES.md](FARMER_NOTES.md) | Summary notes from three farmers in Bihar (n = 3, informal, not a study) |
| [notes/](notes/) | Research and standards notes |

## Submission

| Doc | Read it for |
|-----|-------------|
| [SUBMISSION_CHECKLIST.md](SUBMISSION_CHECKLIST.md) | Tonight's checks: links in a private window, Drive sharing, video length, form fields, backup, confirmation screenshot |
