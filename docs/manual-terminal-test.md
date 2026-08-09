# Manual terminal test record

Run this checklist once per terminal, operating system, shell, and tmux mode.
Record the exact versions and do not promote an `expected` compatibility entry
to `supported` without a completed record.

## Environment

- Date:
- Tester:
- OS and architecture:
- Terminal and version:
- Shell and version:
- tmux version/configuration, or none:
- `TERM`:
- Binding:

## Required checks

- Summon from an empty prompt; first frame appears without scrolling unrelated
  content or entering the alternate screen.
- Cancel with Escape and `Ctrl+C`; original text and cursor position survive.
- Insert with `Enter`; Unicode and multiline candidates remain exact.
- Refine the request with `Tab`, then generate a new result.
- Execute a low-risk command with `Ctrl+Y`. For zsh, verify native history, alias/function,
  `cd`, signal, and interactive-command behavior. For Bash, verify insertion and
  the documented separate Enter behavior.
- Select a high-risk fixture; the selection key cannot confirm it, and only a
  separate `Ctrl+Y` executes.
- Resize through wide, narrow, and fewer than six rows; selected command stays
  visible and content does not overlap.
- Disconnect the network, use an invalid credential, force a provider error,
  and send `Ctrl+C`; echo, raw mode, and cursor visibility recover every time.
- Repeat under tmux with the default binding and one conflicting binding.

## Result

- Status: supported / incompatible / expected with limitation
- Incompatible key combinations:
- Rendering defects:
- Shell-semantic differences:
- Terminal restoration defects:
- Linked issue IDs:
