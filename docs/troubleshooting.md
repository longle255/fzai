# Troubleshooting

Run `fzai doctor` first. A missing credential means `OPENAI_API_KEY` is not
visible to the interactive shell. “Integration not detected” means the zsh or
Bash file has not been sourced in the current shell.

There is no network or provider startup step: `fzai init --shell zsh` only
prints the shell integration command. If `fzai init` previously reported an
unknown subcommand, update to a build containing this command or source the
integration file manually.

If the summon key conflicts, set `FZAI_BINDING` before sourcing the integration.
The integration never overwrites a detected binding silently.

If the terminal display remains altered after an external forced kill, run
`stty sane` and `tput cnorm`. Normal errors, cancellation, `Ctrl+C`, and Rust
panics use the restoration guard automatically.

Use `FZAI_PROVIDER=fixture` to distinguish provider/network failures from TUI or
shell integration problems. It returns deterministic candidates without a key.

For provider diagnostics, run the interactive picker with debug logs redirected
to a file:

```sh
FZAI_PROVIDER=openai FZAI_DEBUG=1 RUST_LOG=fzai=debug fzai --shell zsh 2>/tmp/fzai-debug.log
```

The log includes the selected endpoint, model, request stage, HTTP status, and
latency. It does not include the API key, prompt, or request body. Inspect it
with `tail -f /tmp/fzai-debug.log` while reproducing the failure.

Bash intentionally inserts an Enter-selected command and requires a second
Enter. This preserves native Readline parsing, aliases, functions, `cd`, and
history. zsh supports direct ZLE `accept-line` execution.

For narrow terminals, result notes wrap below the command and the action labels
use shorter wording. Very short terminals keep only the selected command and
core actions visible so neither disappears.
