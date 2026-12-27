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
  typeset -g _faust_hl=
  _faust_suggest() {
    if [[ -n $_faust_hl ]]; then
      region_highlight=("${(@)region_highlight:#$_faust_hl}")
      _faust_hl=
    fi
    POSTDISPLAY=
    [[ -n $BUFFER && $CURSOR == $#BUFFER ]] || return 0
    local m=${history[(r)${(b)BUFFER}*]}
    [[ -n $m && $m != $BUFFER ]] || return 0
    POSTDISPLAY=${m#"$BUFFER"}
    _faust_hl="$#BUFFER $(( $#BUFFER + $#POSTDISPLAY )) fg=8"
    region_highlight+=("$_faust_hl")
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

# The usage at the top right: Claude Code gives it only to the status line command.
# The command is added here for this session only; ~/.claude/settings.json is not changed and nothing is printed.
# If your settings already have a status line, it is left alone (the usage is then not shown).
_faust_status='{"statusLine":{"type":"command","command":"umask 077; d=$(cat); printf %s \"$d\" > \"$FAUST_USAGE\""}}'
_faust_own_status() {
  local dir=$PWD config=${CLAUDE_CONFIG_DIR:-$HOME/.claude}
  local -a files=($config/settings.json(N) $config/settings.local.json(N))
  while true; do
    files+=($dir/.claude/settings.json(N) $dir/.claude/settings.local.json(N))
    [[ $dir == / ]] && break
    dir=${dir:h}
  done
  (( $#files )) && command grep -qs '"statusLine"' $files
}
if (( ! $+functions[claude] )); then
  function claude {
    local -a extra
    # Subcommands such as "claude mcp" and calls whose output goes elsewhere stay as they are.
    if [[ -n $FAUST_USAGE && -t 1 && "$*" != *--settings* && ! ${1-} =~ '^[a-z][a-z-]*$' ]] && ! _faust_own_status; then
      extra=(--settings $_faust_status)
    fi
    command claude $extra "$@"
  }
fi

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
