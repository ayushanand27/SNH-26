# Changelog

Notable project changes are recorded here. Entries describe capabilities
present in the repository; benchmark figures and other measured claims remain
in their committed result files.

## [Unreleased]

### Added

- A Rust workspace with core routing logic, model-provider clients, a CLI, and
  a local web interface.
- Offline commands and mock responses for trying the CLI, demo, and server
  without API keys.
- A fail-closed pesticide dose gate backed by the CIB&RC-shaped dose table.
  The table records 40 human-checked rows (of 44); unchecked rows are not treated as
  verified.
- Offline evaluation and committed benchmark results, with limitations
  documented in the README and result reports.
- Server readiness and Prometheus metrics, request IDs and tracing, per-client
  rate limits, API request deadlines, and graceful SIGTERM shutdown.
- Tamper-evident JSONL audit records for successful live answers, with a
  verification CLI and audit health in `/ready`.
- A `healthcheck` subcommand used by the container health check.
- Local `check-dose`, `doctor`, and `init` commands; unified process exit
  codes; deterministic dose-gate property tests; and nightly fuzz targets.
- A fresh, hash-checked test_v3 split and a pre-registered, resumable
  router-versus-fixed-pipeline experiment harness.
- A pre-registered test_v4 replication protocol with a pre-decided pooled
  analysis and a v4 split builder that excludes test_v3 by id and text.

### Changed

- The web interface includes a workbench, benchmark view, and technical
  execution trace.
- Project documentation distinguishes live behavior from offline evaluation
  and records the router's measured limits.
- Workspace version is 0.2.0.
