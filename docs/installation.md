# Installation and onboarding

## Binary release

The install script detects macOS/Linux and x86_64/arm64, downloads the matching
checksummed archive, and installs `fzai` under `$HOME/.local/bin`:

```sh
curl -fsSL https://github.com/longle255/fzai/raw/main/install.sh | sh
```

Set `FZAI_PREFIX` to choose another prefix. The script does not edit shell
startup files or overwrite key bindings.

## Homebrew

```sh
brew tap longle255/tap
brew install fzai
```

The formula is published from
[`longle255/homebrew-tap`](https://github.com/longle255/homebrew-tap) and uses
the same checksummed release archives as the install script.

## Shell setup

Source one integration from `.zshrc` or `.bashrc`:

```sh
export OPENAI_API_KEY="..."
export FZAI_BINDING='^X^G'
source "$HOME/.local/share/fzai/fzai.zsh"  # zsh
# source "$HOME/.local/share/fzai/fzai.bash"  # Bash
```

Run `fzai doctor` if the binding does not summon the picker. It reports shell,
TTY, terminal, configuration, credential availability, and integration status
without revealing secrets.

## Uninstall

Run `fzai-uninstall-widget` in each active shell, remove the corresponding
`source` line, and delete the installed binary. Homebrew users can run
`brew uninstall fzai` and remove the source line manually.
