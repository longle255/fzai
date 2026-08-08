# v0.1.0 local release evidence

The local `dist/` directory contains four archives produced by
`scripts/package.sh`. It is ignored by Git; upload these exact files so the
formula checksums remain valid.

| Target | SHA-256 |
| --- | --- |
| `aarch64-apple-darwin` | `81138e13cd0e04a5618bf7ea192768f9cb2eac3bb68e6b01d5259334cb58f462` |
| `x86_64-apple-darwin` | `836438335c192e33bb29c4591182d4b2a9d3d982cf66483ed3d41724c912e0a0` |
| `aarch64-unknown-linux-gnu` | `f6f1bdc998cb6587a450b03a6287295baa19526d9411e720924038464cf0f677` |
| `x86_64-unknown-linux-gnu` | `9fec95ff3fac967fa1d6228de810dd08531c998f0524e13cd1c7baf81dc01021` |

The macOS binaries are Mach-O arm64/x86_64. The Linux binaries are PIE ELF
arm64/x86_64, dynamically linked with a maximum GLIBC symbol version of 2.17.

Publish these exact files to the `v0.1.0` release for `longle255/fzai`. The
formula and install script resolve assets from that repository.

Publication evidence:

- Release: <https://github.com/longle255/fzai/releases/tag/v0.1.0>
- Homebrew tap: <https://github.com/longle255/homebrew-tap>
- Clean-prefix install-script smoke test: passed on macOS arm64
- `brew fetch`, `brew install`, `brew test`, and `brew uninstall`: passed for
  `longle255/tap/fzai` on macOS arm64
