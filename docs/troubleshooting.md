# Troubleshooting

Run `fzai doctor` first. A missing credential means `OPENAI_API_KEY` is not
visible to the interactive shell. “Integration not detected” means the zsh or
Bash file has not been sourced in the current shell.

If the summon key conflicts, set `FZAI_BINDING` before sourcing the integration.
The integration never overwrites a detected binding silently.

If the terminal display remains altered after an external forced kill, run
`stty sane` and `tput cnorm`. Normal errors, cancellation, `Ctrl+C`, and Rust
panics use the restoration guard automatically.

Use `FZAI_PROVIDER=fixture` to distinguish provider/network failures from TUI or
shell integration problems. It returns deterministic candidates without a key.

Bash intentionally inserts an Enter-selected command and requires a second
Enter. This preserves native Readline parsing, aliases, functions, `cd`, and
history. zsh supports direct ZLE `accept-line` execution.

For narrow terminals, `Ctrl+E` toggles the stacked preview. Very short terminals
show only the selected command and prompt so the command never disappears.

