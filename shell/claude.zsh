#!/bin/zsh -f
# Starts the real `claude` with settings for this session only; no file of yours is changed.
own=${0:A:h}
for dir in $path; do
  [[ ${dir:A} != $own && -f $dir/claude && -x $dir/claude ]] && { real=$dir/claude; break }
done
[[ -n $real ]] || { print -u2 "claude: command not found"; exit 127 }

# Subcommands such as "claude mcp" and calls whose output goes elsewhere stay as they are.
[[ -n $FAUST_USAGE && -t 1 && "$*" != *--settings* && ! ${1-} =~ '^[a-z][a-z-]*$' ]] || exec $real "$@"

# "speak on" and replies read aloud.
hook='{"hooks":[{"type":"command","command":"[ ! -x \"$FAUST_BIN\" ] || \"$FAUST_BIN\" speak-hook","timeout":10}]'
parts=("\"hooks\":{\"Stop\":[$hook}],\"UserPromptSubmit\":[$hook}],\"SessionEnd\":[$hook}],\"Notification\":[$hook,\"matcher\":\"permission_prompt|elicitation_dialog\"}]}")

# The usage at the top right: Claude Code gives it only to the status line command. A status line of your own
# is shown as before; it gets the same input. One that comes with a project is left alone, because Claude Code
# asks for your trust before running it (the usage is then not shown).
status_line() {
  local dir=${PWD:A} config=${${CLAUDE_CONFIG_DIR:-$HOME/.claude}:A} save='umask 077; d=$(cat); printf %s "$d" > "$FAUST_USAGE"' mine claude
  local -a files
  while true; do
    claude=$dir/.claude
    # ~/.claude is not the project's just because the project is somewhere below it.
    [[ ${claude:A} == $config || ( ${dir:A} == ${HOME:A} && ${PWD:A} != ${HOME:A} ) ]] || files+=($dir/.claude/settings.json(N) $dir/.claude/settings.local.json(N))
    [[ $dir == / ]] && break
    dir=${dir:h}
  done
  (( $#files )) && command grep -qs '"statusLine"' $files && return 1
  if [[ -f $config/settings.json ]] && mine=$(/usr/bin/plutil -extract statusLine json -o - $config/settings.json 2>/dev/null); then
    export FAUST_STATUS_LINE
    FAUST_STATUS_LINE=$(print -r -- $mine | /usr/bin/plutil -extract command raw -o - - 2>/dev/null) || return 1
    print -r -- $mine | /usr/bin/plutil -replace command -string $save'; printf %s "$d" | sh -c "$FAUST_STATUS_LINE"' -o - - 2>/dev/null
  else
    print -r -- '{"type":"command"}' | /usr/bin/plutil -insert command -string $save -o - -
  fi
}
# Not in a subshell, so that the exported command stays.
line=$(mktemp) && { status_line > $line && [[ -s $line ]] && parts+=("\"statusLine\":$(<$line)"); rm -f $line }

# Faust starts Claude Code's dictation by tapping space.
command grep -qs '^voice = true' $FAUST_SETTINGS && parts+=('"voice":{"enabled":true,"mode":"tap"}')

# Lets Faust find the sessions of a Claude folder other than ~/.claude.
dirs=${FAUST_SETTINGS:h}/claude-dirs
[[ -n $CLAUDE_CONFIG_DIR ]] && ! command grep -qsxF -- ${CLAUDE_CONFIG_DIR:a} $dirs && print -r -- ${CLAUDE_CONFIG_DIR:a} >> $dirs

exec $real --settings "{${(j:,:)parts}}" "$@"
