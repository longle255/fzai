# Changelog

## Unreleased

## 0.1.1 - 2026-08-09

- Render the TUI directly below the active shell prompt and remove its reserved
  rows before returning a command.
- Remove cursor-position queries from startup and cleanup so shell invocation
  cannot block before input handling begins.
- Add deterministic PTY coverage for first-frame rendering, cancellation, and
  Bash and zsh integration behavior.
- Honor `OPENAI_BASE_URL` for custom Responses API endpoints.

## 0.1.0 - 2026-08-08

- Initial implementation of the Rust application, shell protocol, inline TUI,
  provider boundary, safety pipeline, shell integrations, PTY tests, evaluation
  corpus, and release packaging.
