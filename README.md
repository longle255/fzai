# fzai

fzai is a lightweight terminal assistant that turns natural-language requests
into shell commands without leaving the current terminal workflow.

V1 is implemented as a native Rust binary plus small zsh and Bash integrations
for macOS and Linux.
The shell integration is essential: it lets fzai insert into, or execute in,
the existing interactive shell instead of launching an isolated subprocess.

## Build and try

```sh
cargo build --release
export OPENAI_API_KEY="..."
source shell/fzai.zsh # or shell/fzai.bash
```

The default binding is `Ctrl+X Ctrl+G`. Set `FZAI_BINDING` before sourcing the
integration to change it. Use `FZAI_PROVIDER=fixture` for a deterministic,
network-free picker.

Run the full local verification with:

```sh
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
expect tests/pty/zsh.exp "$PWD/target/debug/fzai" "$PWD"
expect tests/pty/bash.exp "$PWD/target/debug/fzai" "$PWD"
```

## Documentation

- [Product brief](docs/product.md)
- [Architecture](docs/architecture.md)
- [Milestone backlog](TASKS.md)
- [Installation](docs/installation.md)
- [Configuration](docs/configuration.md)
- [Provider behavior](docs/generation.md)
- [Privacy and operations](docs/operations.md)
- [Safety boundary](docs/safety.md)
- [Compatibility](docs/compatibility.md)
- [Troubleshooting](docs/troubleshooting.md)

## Proposed v1 experience

1. Press a configurable terminal-scoped key binding from an interactive shell.
2. Enter a request in a compact, fzf-inspired inline terminal picker.
3. Review generated alternatives and a concise explanation.
4. Press `Tab` to place a command on the prompt for editing, or `Enter` to run
   it. Commands classified as risky require confirmation.

No implementation decisions in these documents are irreversible. Open product
decisions are called out in the product brief so they can be settled before the
foundation milestone.
