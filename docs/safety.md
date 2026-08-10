# Safety boundary

fzai returns structured candidate data, never executable prose. Every candidate
is validated against the selected shell's parse-only mode and reclassified by a
local deterministic risk engine. The model's risk hint is advisory only.

Commands are inserted into the shell prompt with `Enter` so the user can edit
them before running. `Ctrl+Y` runs low- and moderate-risk commands immediately.
High and critical candidates transition to a separate confirmation state;
`Ctrl+Y` is the only event that can confirm them. The selection event itself
cannot arm that confirmation, preventing accidental same-key execution.

The classifier flags recursive or forced deletion, broad globs, disk writes,
privilege escalation, broad process termination, remote script piping, recursive
permission changes, and common obfuscation patterns. It is deliberately
conservative and not a proof of safety.

Syntax-valid is not necessarily correct or safe. Review the exact command,
paths, assumptions, and risk explanation before accepting it.
