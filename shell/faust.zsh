# Faust's zsh additions: directory reports, faded suggestion, Tab menu, commands from "# question".
zmodload zsh/parameter
autoload -Uz add-zsh-hook add-zle-hook-widget

# The file tree follows this report.
_faust_cwd() { printf '\e]7;file://%s%s\a' "$HOST" "$PWD" }
add-zsh-hook precmd _faust_cwd
_faust_cwd

# Marks where the output of a command starts and ends, for ⌘⇧C.
_faust_output_start() { printf '\e]133;C\a' }
_faust_output_end() { printf '\e]133;D\a' }
add-zsh-hook preexec _faust_output_start
# zsh prints a "%" after output without a newline, before any hook runs; the mark goes in front of it.
PROMPT_EOL_MARK=$'%{\e]133;D\a%}'${PROMPT_EOL_MARK-'%B%S%#%s%b'}
# For when that is turned off. First in line, so what other hooks print is not taken for output.
precmd_functions=(_faust_output_end $precmd_functions)

# ⌘⌫ (Ctrl+U) deletes only what is left of the cursor, as on a Mac. If you have bound this key yourself, it is left alone.
[[ $(bindkey '^U') == *' kill-whole-line' ]] && bindkey '^U' backward-kill-line

# Shift+Enter arrives as Esc and Enter (Ctrl+J if typed while a command runs) and adds a line without running it.
_faust_newline() { LBUFFER+=$'\n' }
zle -N _faust_newline
for _faust_map in emacs viins vicmd; do
  for _faust_key in '^[^M' '^[^J'; do
    [[ $(bindkey -M $_faust_map $_faust_key) == *' '(self-insert-unmeta|undefined-key) ]] && bindkey -M $_faust_map $_faust_key _faust_newline
  done
done
unset _faust_map _faust_key

# Enlarge macOS's small default history and let panes share new commands.
if (( HISTSIZE == 2000 && SAVEHIST == 1000 )); then HISTSIZE=50000; SAVEHIST=50000; fi
setopt inc_append_history

if (( ! $+functions[compdef] )); then
  autoload -Uz compinit && compinit -i -d $FAUST_DIR/zcompdump
  zstyle ':completion:*' menu select
  zstyle ':completion:*' matcher-list 'm:{a-z}={A-Z}'
fi

# Faded suggestion. Stays out of the way if zsh-autosuggestions is already loaded.
if (( ! $+functions[_zsh_autosuggest_start] )); then
  _faust_suggest() {
    # zsh moves the positions as the line changes, so the entry is found by its memo.
    region_highlight=("${(@)region_highlight:#*memo=faust*}")
    POSTDISPLAY=
    [[ -n $BUFFER && $CURSOR == $#BUFFER ]] || return 0
    local m=${history[(r)${(b)BUFFER}*]}
    [[ -n $m && $m != $BUFFER ]] || return 0
    POSTDISPLAY=${m#"$BUFFER"}
    region_highlight+=("$#BUFFER $(( $#BUFFER + $#POSTDISPLAY )) fg=8 memo=faust")
  }
  _faust_finish() { POSTDISPLAY= }
  _faust_forward() {
    if [[ -n $POSTDISPLAY && $CURSOR == $#BUFFER ]]; then
      BUFFER+=$POSTDISPLAY
      CURSOR=$#BUFFER
    else
      zle .$WIDGET
    fi
  }
  add-zle-hook-widget line-pre-redraw _faust_suggest
  add-zle-hook-widget line-finish _faust_finish
  zle -N forward-char _faust_forward
  zle -N vi-forward-char _faust_forward
  zle -N end-of-line _faust_forward
fi

# `claude` of Faust adds to the real one what Faust needs (see shell/claude.zsh). It is in the PATH, so that
# scripts that start Claude Code get it too; the function is for when something else comes first there.
path=($FAUST_DIR/bin ${path:#$FAUST_DIR/bin})
(( $+functions[claude] )) || function claude { $FAUST_DIR/bin/claude "$@" }

# Type "# who is using port 3000" and press Enter: the command lands on the line, it does NOT run by itself.
_faust_ask() {
  ${FAUST_CLAUDE:-claude} -p --model ${FAUST_AI_MODEL:-haiku} --safe-mode --tools "" \
    --strict-mcp-config --no-session-persistence \
    --system-prompt "You turn a request (often in Turkish) into one macOS zsh command. Current directory: $PWD. Reply with the command only: no explanation, no markdown." \
    -- "$1" </dev/null 2>/dev/null
}
_faust_accept() {
  if [[ $BUFFER != '# '* ]]; then
    zle .accept-line
    return
  fi
  zle -R "Claude is thinking… (Ctrl+C to cancel)"
  local out
  if out=$(_faust_ask "${BUFFER#\# }") && [[ -n $out ]]; then
    out=${out#'```'*$'\n'}
    out=${out%$'\n''```'}
    BUFFER=${out//[$'\e\r']/}
    CURSOR=$#BUFFER
    zle -M "Enter: run · Ctrl+C: cancel"
  else
    zle -M "No answer from Claude."
  fi
}
zle -N accept-line _faust_accept

# A kept session: its command is typed at the first prompt and run, so it is in the history and uses your own aliases.
if [[ $FAUST_RESUME == [A-Za-z0-9]* && $FAUST_RESUME != *[^A-Za-z0-9_-]* ]]; then
  _faust_resume() {
    add-zle-hook-widget -d line-init _faust_resume
    BUFFER="claude --resume ${(q-)FAUST_RESUME}"
    [[ ${FAUST_RESUME_DIR:a} == ${${CLAUDE_CONFIG_DIR:-$HOME/.claude}:a} ]] || BUFFER="CLAUDE_CONFIG_DIR=${(q-)FAUST_RESUME_DIR} $BUFFER"
    unset FAUST_RESUME FAUST_RESUME_DIR
    zle accept-line
  }
  add-zle-hook-widget line-init _faust_resume
fi
