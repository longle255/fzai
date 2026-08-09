# Operations and privacy

fzai is local-first. It does not run a daemon, collect telemetry, read command
history, inspect file contents, or transmit environment values by default.

The default provider is the OpenAI Responses API. Set `OPENAI_API_KEY` in the
interactive shell; the key is never included in request previews, diagnostics,
or generated command output. `fzai doctor` reports only whether a credential is
available. Use `FZAI_DEBUG=1` or `--debug` for local diagnostics; secret-like
values are redacted before they reach stderr.

Setting `OPENAI_BASE_URL` sends requests and the bearer credential to that
custom endpoint instead. Only use a trusted provider that implements the
Responses API and Structured Outputs contract expected by fzai.

`fzai context` prints the exact allowlisted context payload. Directory entries
and Git metadata require `include_directory = true` or `include_git = true` in
the user config (or the matching environment variable). Context is bounded by
item and byte limits, and hidden entries are excluded.

Syntax validation invokes the target shell with parse-only mode and a restricted
PATH. It never executes the generated command. Syntax-valid is not equivalent to
correct, harmless, or safe; local risk classification and explicit review remain
required.

The application logs no prompt or provider payload at normal verbosity. Crash
hooks restore raw mode and cursor visibility before printing the panic.
