# Shell protocol v1

fzai renders exclusively through `/dev/tty`. Standard output contains only the
selected command, without an implicit final newline. The shell adapter uses the
process status to select an action:

| Status | Action |
| --- | --- |
| `0` | Replace the editable line with stdout |
| `10` | Execute stdout in the current shell when the line editor supports it |
| `130` | Cancel and restore the original line and cursor |
| other | Restore the original line and report an error |

The protocol version is reported by `fzai protocol`.

## Multiline decision

Version 1 retains stdout plus status. Shell command substitution preserves
embedded newlines and strips trailing newlines. fzai never appends a trailing
newline, and trailing newlines are not part of the supported command identity,
so the transport is unambiguous for supported commands. NUL bytes are rejected.
If exact trailing-newline preservation becomes a requirement, the protocol will
advance and use a mode-0600 result file rather than silently changing v1.

## Shell behavior

zsh delegates status 10 to ZLE `accept-line`, preserving normal parsing,
history, aliases, functions, directory changes, jobs, and signal behavior.

Bash Readline's `bind -x` API can update `READLINE_LINE` and `READLINE_POINT`
but cannot portably invoke the built-in `accept-line` action from the callback.
The Bash adapter therefore turns status 10 into insertion and asks for a
separate Enter. That Enter preserves Bash's native execution semantics and is
the accepted v1 limitation; fzai does not claim single-key Bash execution.

