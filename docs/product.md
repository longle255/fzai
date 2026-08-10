# Product brief

## Product promise

fzai should make generating a shell command feel like using completion, not
like opening a separate chat application. It must be quick to summon, easy to
cancel, explicit about what will run, and faithful to the user's current shell
and working directory.

## Target users

- Developers and operators who know the outcome they want but not the exact
  command or flags.
- Experienced terminal users who want fewer documentation detours without
  handing control of their machine to an autonomous agent.
- macOS and Linux users working in interactive local shells.

## V1 scope

- A configurable key binding invoked while an interactive shell owns the
  terminal.
- Natural-language input in a compact inline TUI.
- One primary command and up to three useful alternatives.
- A compact result with an explanation, shell target, and risk signal.
- Insert into the current prompt for editing.
- Execute in the current shell after an explicit action.
- Minimal context: OS, architecture, shell, current directory, and explicitly
  enabled directory metadata.
- User-supplied AI credentials stored through environment variables or a
  config reference, never copied into logs.
- macOS and Linux releases for x86_64 and arm64.

## V1 boundaries

- The hotkey is terminal-scoped, not system-wide. A true desktop-global
  overlay cannot reliably discover and mutate an arbitrary shell's live line
  editor. It can be considered later as a companion mode.
- Launch with zsh and Bash. Add fish after the interaction protocol is proven;
  its integration is straightforward but still expands the test matrix.
- Generate commands, not autonomous multi-step agents. A generated pipeline or
  script is reviewable as one artifact; hidden iterative execution is not.
- Do not read file contents, shell command history, Git diffs, or environment
  values by default. Keep fzai's own request/response history local and bounded.
- Do not enable telemetry by default. Local latency and error diagnostics can
  be exposed with an opt-in debug mode.

## Visual direction

[fzf](https://github.com/junegunn/fzf) is the interaction reference: dense,
keyboard-first, responsive, and visually native to the terminal. fzai is not a
desktop window and should not imitate a web application inside the terminal.

The result view uses one compact vertical layout:

```text
  > rg --files ...

  Finds files changed today without modifying them.

  Syntax valid  |  Risk low
  Assumes  searches from the current directory
  ------------------------------------------------------------
  Enter insert   Ctrl+Y run   Tab edit   Up/Down options   Esc close
```

- The selected command is visually obvious without a large highlighted block.
- The notes explain flags, assumptions, syntax status, and risk directly below
  the selected command.
- Colors derive from the terminal theme, with configurable overrides and a
  usable monochrome fallback. No fixed light or dark background is assumed.
- A single restrained rule separates content from the keyboard actions.
- At narrow widths, notes wrap beneath the command. At very short heights, fzai
  keeps the selected command and core actions visible.
- Loading uses a stable-width text/spinner region so the layout does not jump.

## Interaction contract

### Main states

1. **Prompt**: the user enters or edits the request.
2. **Generating**: input stays editable; the request can be cancelled.
3. **Results**: the selected command appears with its explanation and safety notes.
4. **History**: previous successful requests and generated results remain
   browseable across picker invocations and can be deleted with confirmation.
5. **Confirm risk**: destructive or privilege-changing commands require a
   second explicit confirmation.
6. **Return**: fzai restores the terminal and tells the shell widget to cancel,
   insert, or execute.
7. **Error**: a useful retryable message is shown without damaging the prompt.

### Proposed keys

| Key | Result |
| --- | --- |
| `Up` / `Down` | Browse history from the prompt; browse alternatives in current results |
| `Enter` | Place the selected command on the shell prompt |
| `Tab` | Edit the request |
| `Ctrl+D` | Delete the selected history record after confirmation |
| `Ctrl+Y` | Run immediately; confirm if high risk |
| `Esc` / `Ctrl+C` | Close and restore the original prompt |

The summon key must be configurable. The installer should detect a conflicting
binding rather than overwrite it silently.

## Safety and trust

- The exact command is always visible before execution.
- The AI returns structured data; prose is never interpreted as a command.
- Validation uses the selected shell's parse-only mode where available.
- A local risk classifier flags destructive filesystem operations, privilege
  escalation, broad process termination, disk manipulation, remote script
  execution, and suspicious quoting or obfuscation.
- Risky commands cannot use a single-key immediate execution path.
- Network requests have a visible state, a timeout, and cancellation.
- Debug output redacts credentials and does not contain the generated context
  unless the user explicitly enables verbose request logging.

## Performance targets

These targets separate local interaction cost from model/network latency.

| Measure | V1 target |
| --- | --- |
| Key press to first rendered frame | p95 under 80 ms |
| Idle picker CPU | effectively 0%, event driven |
| Packaged binary start | p95 under 40 ms on supported release hardware |
| Selection and result response | under 16 ms |
| Cancel to restored prompt | under 50 ms |
| Local validation after generation | under 100 ms for normal commands |

Generation latency should be measured separately as time to first response and
time to complete alternatives. It depends primarily on provider and model.

## V1 success criteria

- A new user can install fzai and enable a shell binding in under two minutes.
- Inserting a command never loses the line that existed before invocation.
- Cancelling or crashing restores echo, cursor visibility, and terminal mode.
- Commands execute in the user's current shell context, with expected aliases,
  functions, environment, working directory, and history behavior documented.
- PTY tests pass for supported shells on the latest macOS and Ubuntu runners.
- The prompt-to-command evaluation suite meets an agreed correctness threshold
  with zero unconfirmed high-risk executions.

## Recorded product decisions

| Area | V1 decision |
| --- | --- |
| Invocation | Terminal-scoped, fzf-style inline picker |
| Shells | zsh and Bash |
| AI access | User-provided API key; official OpenAI endpoint first, with a provider boundary for compatible endpoints later |
| Execution | `Enter` returns the command for review; `Ctrl+Y` executes and risky commands require confirmation |
| Context | OS, shell, and path by default; filenames and directory metadata are opt-in |
| Telemetry | Off by default; local diagnostics only unless explicitly enabled |

Executed commands should use the shell's normal history behavior wherever the
line-editor API permits it. Any Bash-specific limitation found during the M0
spike must be documented before the behavior is considered stable.
