# fzai Bash integration. Source this file from .bashrc after installing fzai.

: "${FZAI_BINDING:=\\C-x\\C-g}"
: "${FZAI_BIN:=fzai}"
export FZAI_SHELL_INTEGRATION=bash

fzai_readline_widget() {
  local original_line="$READLINE_LINE"
  local original_point="$READLINE_POINT"
  local output status

  output="$("$FZAI_BIN" --shell bash --shell-widget </dev/tty)"
  status=$?

  case "$status" in
    0)
      READLINE_LINE="$output"
      READLINE_POINT=${#READLINE_LINE}
      ;;
    10)
      # bind -x cannot portably invoke accept-line. Insert for explicit review;
      # the user's following Enter preserves aliases, functions, cd, and history.
      READLINE_LINE="$output"
      READLINE_POINT=${#READLINE_LINE}
      printf '\nfzai: press Enter to execute (Bash requires a separate accept-line)\n' >&2
      ;;
    130)
      READLINE_LINE="$original_line"
      READLINE_POINT="$original_point"
      ;;
    *)
      READLINE_LINE="$original_line"
      READLINE_POINT="$original_point"
      printf '\nfzai failed with status %s\n' "$status" >&2
      ;;
  esac
}

if bind -S 2>/dev/null | grep -Fq "\"$FZAI_BINDING\""; then
  printf 'fzai: %s is already bound; set FZAI_BINDING before sourcing fzai.bash\n' "$FZAI_BINDING" >&2
else
  bind -x '"'"$FZAI_BINDING"'":fzai_readline_widget'
fi

fzai_uninstall_widget() {
  bind -r "$FZAI_BINDING"
  unset -f fzai_readline_widget fzai_uninstall_widget
}
