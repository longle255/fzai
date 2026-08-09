# Compatibility

Automated tests cover zsh 5.9 and Bash 3.2 or newer on the macOS and Ubuntu CI
runners. The inline viewport uses saved-position and relative ANSI cursor
movement through Crossterm and does not query cursor position or enter the
alternate screen.

| Environment | Status | Notes |
| --- | --- | --- |
| Terminal.app | supported | macOS CI and local PTY coverage; default bindings |
| iTerm2 | expected | no known incompatibility; manual release check required |
| WezTerm | expected | no known incompatibility; manual release check required |
| Kitty | expected | no known incompatibility; manual release check required |
| Alacritty | expected | no known incompatibility; manual release check required |
| GNOME Terminal | expected | Ubuntu PTY coverage; manual release check required |
| tmux 3.x | expected | ensure the configured summon key is not a tmux prefix |

Known key conflicts are reported when the shell integration is sourced. Set
`FZAI_BINDING` before sourcing the integration to choose a different key.

The release checklist requires manual testing of every environment marked
`expected` before it can be promoted to `supported`.

Use the evidence template in [manual-terminal-test.md](manual-terminal-test.md)
for each run. PTY results alone do not prove terminal-emulator compatibility.
