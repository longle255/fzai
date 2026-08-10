# Changelog

## Unreleased

## 0.3.1 - 2026-08-10

- Support terminal-style prompt editing with Home/End, Ctrl+A/Ctrl+E,
  Alt/Option/Ctrl word navigation, word deletion, Delete, and modified Enter.

## 0.3.0 - 2026-08-10

- Move provider requests, cancellation, streamed command previews, and timeout
  state behind dedicated request and application boundaries.
- Repaint only changed terminal cells so streaming updates produce less output
  while preserving cursor placement and inline rendering.
- Replace the external loading-animation dependency with a compact built-in
  indicator and separate validated candidate types from application state.

## 0.2.0 - 2026-08-10

- Save the newest 100 successful requests and generated candidates in a
  user-only local history file, with picker navigation and confirmed deletion.
- Stream Responses API output into display-only command drafts while preserving
  complete schema, shell-syntax, and risk validation before commands are usable.
- Redesign picker controls and adaptive help so commands can be inserted with
  `Enter`, run with `Ctrl+Y`, edited with `Tab`, and reviewed in compact layouts.

## 0.1.2 - 2026-08-09

- Animate command generation with a stable-width terminal indicator and
  periodic redraws while the provider request is active.
- Keep the original request visible with generated results and emphasize the
  selected command across normal, narrow, and short terminal layouts.
- Replace symbol-only failure states with wrapped error messages and explicit
  retry guidance while preserving the user's request.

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
