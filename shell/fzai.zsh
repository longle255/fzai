# fzai zsh integration. Source this file from .zshrc after installing fzai.

: ${FZAI_BINDING:='^X^G'}
: ${FZAI_BIN:=fzai}
export FZAI_SHELL_INTEGRATION=zsh

function fzai-zle-widget() {
  local original_buffer="$BUFFER"
  local original_cursor="$CURSOR"
  local output result_status

  output="$("$FZAI_BIN" --shell zsh --shell-widget </dev/tty)"
  result_status=$?

  case "$result_status" in
    0)
      BUFFER="$output"
      CURSOR=${#BUFFER}
      ;;
    10)
      BUFFER="$output"
      CURSOR=${#BUFFER}
      zle accept-line
      ;;
    130)
      BUFFER="$original_buffer"
      CURSOR="$original_cursor"
      ;;
    *)
      BUFFER="$original_buffer"
      CURSOR="$original_cursor"
      zle -M "fzai failed with status $result_status"
      ;;
  esac
  zle reset-prompt
}

zle -N fzai-zle-widget
if bindkey "$FZAI_BINDING" 2>/dev/null | grep -qv 'undefined-key'; then
  print -u2 "fzai: $FZAI_BINDING is already bound; set FZAI_BINDING before sourcing fzai.zsh"
else
  bindkey "$FZAI_BINDING" fzai-zle-widget
fi

function fzai-uninstall-widget() {
  bindkey -r "$FZAI_BINDING"
  zle -D fzai-zle-widget 2>/dev/null
  unfunction fzai-zle-widget fzai-uninstall-widget
}
