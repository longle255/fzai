# Milestone backlog

Tasks are ordered to retire the highest-risk assumptions first. IDs are stable
so issues and pull requests can refer to them.

## M0 - Product decisions and shell feasibility

- [x] **FZ-001** Resolve the six product decisions in `docs/product.md` and
  record the answers.
- [x] **FZ-002** Create a minimal Rust process that renders to `/dev/tty` while
  returning a test command on stdout with the proposed exit-status protocol.
- [x] **FZ-003** Build a zsh ZLE spike for cancel, insert, and execute while
  preserving the original line and cursor.
- [x] **FZ-004** Build a Bash Readline spike for cancel, insert, and execute;
  verify history, aliases/functions, `cd`, redraw, signals, and an interactive
  command.
- [ ] **FZ-005** Test both spikes in representative terminals on macOS and Linux
  and document incompatible terminal/key combinations.
- [x] **FZ-006** Decide whether stdout plus status is sufficient for multiline
  commands or adopt the result-file protocol.

Exit criteria: zsh and Bash can reliably cancel and insert. The execute behavior
is either proven equivalent or its shell-specific limitations are explicitly
accepted. Terminal state survives normal exit, `Ctrl+C`, and a forced error.

## M1 - Application foundation

- [x] **FZ-101** Initialize the Rust package, formatting, linting, test, and CI
  configuration for macOS and Linux.
- [x] **FZ-102** Define the app state machine and typed events independent of
  rendering and network code.
- [x] **FZ-103** Implement the versioned shell process contract and exit codes.
- [x] **FZ-104** Implement layered configuration and platform config paths.
- [x] **FZ-105** Add structured diagnostics with secret redaction and an opt-in
  debug mode.
- [x] **FZ-106** Add cold-start and first-frame benchmark harnesses.

Exit criteria: a placeholder picker starts within the local performance budget,
returns deterministic fixture results, and passes CI on both operating systems.

## M2 - TUI interaction

- [x] **FZ-201** Implement inline viewport setup, cleanup guard, panic recovery,
  and resize handling.
- [x] **FZ-202** Implement prompt editing, cursor movement, Unicode input, and
  configurable key mappings.
- [x] **FZ-203** Implement result navigation and explanation/risk preview.
- [x] **FZ-204** Implement loading, cancellation, timeout, empty, offline, and
  provider-error states.
- [x] **FZ-205** Handle narrow and short terminals without overlapping or
  truncating the selected command invisibly.
- [x] **FZ-206** Add rendering snapshots and state-machine interaction tests.
- [x] **FZ-207** Match the agreed fzf-inspired visual contract: reverse prompt,
  split results/preview at normal widths, terminal-native theme, and stacked
  narrow-terminal fallback.

Exit criteria: the complete flow works against fixtures without a network and
restores the terminal after every exit path.

## M3 - AI generation

- [x] **FZ-301** Finalize `GenerationRequest`, `GenerationResult`, and candidate
  schemas with strict size and count limits.
- [x] **FZ-302** Define a small provider boundary with cancellation, timeouts,
  and latency events.
- [x] **FZ-303** Implement the OpenAI Responses API launch adapter, strict
  Structured Outputs schema, and user-provided credential loading.
- [x] **FZ-304** Design shell-specific system instructions and structured output
  constraints.
- [x] **FZ-305** Decide whether Responses API streaming improves the user experience enough
  to justify incremental parsing; measure before adopting it.
- [x] **FZ-306** Add sanitized provider fixtures, contract tests, and an opt-in
  live smoke test.

Exit criteria: valid alternatives appear with useful errors for authentication,
rate limits, timeouts, malformed output, and offline operation.

## M4 - Validation, context, and safety

- [x] **FZ-401** Implement allowlisted platform and shell context collection.
- [x] **FZ-402** Add opt-in bounded directory and Git metadata context with an
  inspectable request preview.
- [x] **FZ-403** Implement parse-only validation for each supported shell.
- [x] **FZ-404** Implement deterministic risk categories and explanations.
- [x] **FZ-405** Add confirmation UX that cannot be triggered by the same key
  press that selected a risky result.
- [x] **FZ-406** Build an adversarial suite for prompt injection in filenames,
  command obfuscation, remote script execution, and destructive globs.
- [x] **FZ-407** Document the safety boundary: syntax-valid is not necessarily
  correct or safe.

Exit criteria: no high-risk candidate executes without a separate confirmation,
context remains within configured limits, and adversarial fixtures pass.

## M5 - Shell integrations and compatibility

- [x] **FZ-501** Productionize the zsh integration, including configurable
  binding, cursor preservation, history, and uninstall instructions.
- [x] **FZ-502** Productionize the Bash integration with the same contract and
  documented shell-specific behavior.
- [x] **FZ-503** Add fish integration if included in launch scope.
  Fish is explicitly outside launch scope in `docs/product.md`.
- [x] **FZ-504** Build PTY tests for all supported shells and interaction paths.
- [ ] **FZ-505** Test Terminal.app, iTerm2, WezTerm, Kitty, Alacritty, GNOME
  Terminal, and common tmux configurations; classify rather than hide gaps.
- [x] **FZ-506** Add `fzai doctor` to report shell, TTY, binding, configuration,
  credentials, and terminal capability problems without revealing secrets.

Exit criteria: the compatibility matrix is published and all declared supported
shell/OS combinations pass automated PTY tests.

## M6 - Evaluation and release

- [x] **FZ-601** Create a versioned prompt corpus with expected command
  properties for macOS and Linux.
- [x] **FZ-602** Define accuracy, syntax validity, risk recall, latency, and cost
  thresholds; prevent regressions in CI where deterministic.
- [x] **FZ-603** Audit logs, crash output, context, configuration permissions,
  and dependency supply-chain risk.
- [x] **FZ-604** Produce checksummed release binaries for macOS/Linux x86_64
  and arm64.
- [ ] **FZ-605** Publish an install script and Homebrew formula with shell setup
  and uninstall documentation.
- [x] **FZ-606** Write concise onboarding, configuration, provider, privacy,
  safety, compatibility, and troubleshooting docs.
- [ ] **FZ-607** Run a private beta and prioritize failures by frequency and
  severity before declaring v1 stable.

Exit criteria: release artifacts install cleanly, declared compatibility and
performance targets are measured, and no critical safety or terminal-restoration
defects remain.

## MVP cut line

The smallest credible MVP is M0 through M4 plus production zsh support from M5.
Bash should remain a launch goal because it covers most Linux defaults, but its
execution behavior must not be claimed until FZ-004 proves it. Packaging,
cross-platform claims, and public distribution belong after the compatibility
and evaluation work, not before it.
