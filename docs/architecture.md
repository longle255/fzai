# Proposed architecture

## Key constraint

A standalone child process cannot mutate its parent shell. Running a generated
command in a new subprocess also changes semantics: `cd`, aliases, functions,
jobs, shell options, and environment mutations would not affect the interactive
shell.

fzai therefore has two cooperating pieces:

```text
interactive shell
  -> shell widget (owns line-buffer integration)
       -> fzai native process (owns UI, generation, validation)
            -> AI provider
       <- command on stdout + action in exit status
  <- restore, insert, or execute in the same shell
```

The TUI reads and renders through `/dev/tty`. Standard output is reserved for
the selected command, so a shell widget can capture it without parsing screen
control sequences. A small documented exit-status protocol communicates the
action:

| Status | Meaning |
| --- | --- |
| `0` | Insert stdout into the current command line |
| `10` | Execute stdout in the current shell |
| `130` | User cancelled; preserve the original line |
| other | Error; preserve the original line and show a diagnostic |

Multiline command transport and trailing-newline behavior must be verified in
the shell spike. If stdout proves ambiguous, the fallback is a mode-0600 result
file with an explicit versioned format.

## Runtime components

### Shell adapters

Each adapter is intentionally small and native to its line editor.

- zsh: a ZLE widget updates `BUFFER` and `CURSOR`; execution can delegate to
  `accept-line` so normal history and shell parsing are preserved.
- Bash: a `bind -x` function updates `READLINE_LINE` and `READLINE_POINT`.
  The spike must determine the cleanest execution path with correct history,
  redraw, signals, and interactive command behavior.
- fish, when scheduled: a bound function uses fish's command-line APIs and the
  same process protocol.

Shell adapters pass only explicit context fields. They must not serialize the
whole environment or command history.

### Native application

Start as one Rust binary and one package, organized into focused modules rather
than a multi-crate workspace:

```text
src/
  main.rs          CLI modes and process contract
  app.rs           state machine and event loop
  candidate.rs     locally validated candidate and risk types
  ui.rs            Ratatui rendering
  input.rs         key mapping and terminal events
  generation.rs    provider-neutral request/response types
  provider/        initial provider implementation
  request.rs       background worker, cancellation, and streamed previews
  context.rs       allowlisted local context collection
  validation.rs    shell parse checks
  risk.rs          deterministic local risk classification
  config.rs        layered configuration
shell/
  fzai.zsh
  fzai.bash
tests/
  fixtures/
  pty/
  evaluations/
```

Split crates only after a real reuse or compile-time boundary appears.

### TUI

Ratatui is the UI layout layer. The renderer paints its buffer into a saved,
relative terminal region; Crossterm provides raw keyboard events and terminal
manipulation across the target operating systems. Startup does not use a cursor
position query, because shell widgets capture standard output for their result.

The event loop should be blocking and event-driven, with generation performed
by a cancellable background worker. UI redraws happen only for input, resize,
streamed provider output, or state changes. Terminal restoration must use both
a normal cleanup guard and panic handling.

The default presentation follows fzf's dense, terminal-native character: the
selected command appears first, followed by its explanation and safety notes in
one compact vertical result view. A footer lists the available actions. Layout
is a rendering concern rather than app state, and theme colors come from
terminal defaults unless the user configures them.

### Generation boundary

The core consumes a provider-neutral request and requires a structured result:

```text
GenerationRequest
  prompt
  target_shell
  platform_context
  optional_directory_context

GenerationResult
  candidates[]
    command
    explanation
    assumptions[]
    model_risk_hint
```

Provider output is untrusted. Required fields, candidate counts, string sizes,
and control characters are validated before results reach the UI. Risk is
recomputed locally; the model's risk hint is explanatory only.

The launch adapter targets the official OpenAI Responses API using a
user-provided key, or a custom base selected with `OPENAI_BASE_URL`. Its
Structured Outputs mode constrains the response to a strict JSON schema via
`text.format`; fzai still validates the decoded data and applies local syntax
and risk checks. Custom endpoints are expected to implement the same Responses
and Structured Outputs contract.

Official reference: [Structured model outputs](https://developers.openai.com/api/docs/guides/structured-outputs).

The provider interface supports cancellation, request timeouts, latency events,
and output-text deltas. Streaming deltas may update a display-only draft, but
only a complete validated response can enter the result list. Avoid a resident
daemon for v1. Network latency dominates the request, and a daemon adds
lifecycle, IPC, upgrade, and credential complexity. Reconsider it only if
measurements show startup or connection reuse is a real bottleneck.

## Context and privacy

Use an allowlist rather than filtering a broad capture:

- Included by default: OS, CPU architecture, target shell, current directory
  basename or full path according to configuration.
- Candidate opt-in fields: visible filenames, file types, Git repository root,
  and current Git branch.
- Excluded by default: file contents, hidden filenames, environment variable
  values, Git diffs, shell command history, saved fzai history, clipboard, and
  process command lines.

The preview should make it possible to inspect exactly what context will be
sent. Context collection needs byte and item limits so large directories do not
hurt latency or cost.

## Validation pipeline

```text
provider response
  -> schema and size validation
  -> shell parse-only validation
  -> deterministic risk rules
  -> result list and preview
  -> optional risk confirmation
  -> shell adapter action
```

Parse-only validation should invoke the actual target shell with syntax-check
flags and no command execution. This catches syntax, not semantic correctness.
The evaluation corpus handles intent accuracy; neither check should be marketed
as a proof that a command is safe.

## Configuration

Precedence should be predictable:

```text
CLI flags > environment > user config > built-in defaults
```

Use the platform config directory and a single human-readable config file.
Secrets should be read from environment variables or an external credential
command/keychain reference. Plaintext keys in the config should produce a
warning and restrictive file permissions must be enforced where possible.

## Testing strategy

- Unit tests: state transitions, result schema, context limits, validation, risk
  rules, configuration precedence, and output protocol.
- Snapshot tests: stable rendering at small, normal, and wide terminal sizes.
- PTY integration tests: real zsh and Bash sessions for invoke, cancel, insert,
  execute, resize, signal, multiline output, and crash recovery.
- Provider contract tests: recorded sanitized fixtures plus a manually enabled
  live smoke test; CI never requires a real credential.
- Prompt evaluations: common filesystem, networking, process, Git, archive,
  text-processing, and package-manager tasks with shell/platform expectations.
- Performance benchmarks: cold start, first frame, context collection, redraw,
  and validation, tracked separately from provider latency.

## Packaging

Build signed or checksummed release artifacts for macOS and Linux on x86_64 and
arm64. Start with a transparent install script and Homebrew formula. Additional
native packages should follow usage rather than block v1.

The installer prints shell setup changes and requires explicit confirmation
before editing a shell configuration file. It never overwrites an existing key
binding silently.
