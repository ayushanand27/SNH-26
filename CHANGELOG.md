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
  The table records 12 human-checked rows; unchecked rows are not treated as
  verified.
- Offline evaluation and committed benchmark results, with limitations
  documented in the README and result reports.

### Changed

- The web interface includes a workbench, benchmark view, and technical
  execution trace.
- Project documentation distinguishes live behavior from offline evaluation
  and records the router's measured limits.
