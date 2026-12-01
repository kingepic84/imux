#!/bin/sh
# Claude Code hook for imux. `imux setup` installs it as part of its Claude Code plugin
# (imux@imux), whose hooks run it:
#
#   sh <plugin>/hooks/imux-claude-hook.sh resume    on SessionStart
#   sh <plugin>/hooks/imux-claude-hook.sh prompt    on UserPromptSubmit
#
# It tells imux how to bring the conversation in this pane back after a restart, so a restored pane
# continues its own conversation and not the latest one of the directory. It keeps the state the
# pane is in, which Claude Code reports itself.
#
# resume:  a conversation that is there on disk (resumed, compacted) is reported as
#          claude --resume SESSION_ID. A new or cleared session has none yet, and resuming it would
#          only fail, so a restored pane starts a new session: claude.
# prompt:  with the first prompt there is a conversation to come back to:
#          claude --resume SESSION_ID.
#
# The session's name is normally not the hook's business: Claude Code puts it in the terminal
# title, at once when you /rename, and imux takes it from there. Only when Claude Code is told not
# to (the variable CLAUDE_CODE_DISABLE_TERMINAL_TITLE, or "terminalTitleFromRename": false in its
# settings) does the hook say it (`imux agent session`), from the session_title field of its input,
# or else from the transcript; resuming a conversation that has no name takes the one before off.
# A name given with `imux agent name` always shows instead.
#
# The hook reads a JSON object on its standard input, prints nothing, and always succeeds, so it
# cannot disturb Claude Code. It does nothing outside imux. It needs only sh, sed, grep and tr.
[ -n "$IMUX_ENV" ] && [ -n "$IMUX_PANE_ID" ] || exit 0
j=$(cat)
pane=${IMUX_PANE_ID#%}

# a string field of the input
field() {
  printf %s "$j" | sed -n 's/.*"'"$1"'" *: *"\([^"]*\)".*/\1/p'
}

# whether Claude Code was told not to put the session's name in the title
titles_off() {
  case "$(printf %s "${CLAUDE_CODE_DISABLE_TERMINAL_TITLE:-}" | tr 'A-Z' 'a-z')" in
  1|true|yes|on) return 0 ;;
  esac
  dir=$(field cwd)
  for f in "${CLAUDE_CONFIG_DIR:-$HOME/.claude}/settings.json" "$dir/.claude/settings.json" "$dir/.claude/settings.local.json"; do
    [ -f "$f" ] && grep -q '"terminalTitleFromRename"[[:space:]]*:[[:space:]]*false' "$f" 2>/dev/null && return 0
  done
  return 1
}

name_session() {
  titles_off || return 0
  t=$(field session_title)
  if [ -z "$t" ]; then
    p=$(field transcript_path)
    [ -f "$p" ] || return 0
    t=$(grep -a '"type":"custom-title"' "$p" | tail -n 1 | sed -n 's/.*"customTitle":"\([^"]*\)".*/\1/p')
    # a conversation that starts here without a name: the name of the one before it goes
    [ -n "$t" ] || [ "$1" != resume ] || imux agent session "$pane" --clear >/dev/null 2>&1
  fi
  [ -z "$t" ] || imux agent session "$pane" "$t" >/dev/null 2>&1
}

case "${1:-}" in
resume|prompt)
  s=$(field session_id)
  [ -n "$s" ] || s=$(printf %s "$j" | sed -n 's|.*"transcript_path" *: *"[^"]*/\([^"/]*\)\.jsonl".*|\1|p')
  [ -n "$s" ] || exit 0
  state=$(imux agent get "$pane" 2>/dev/null | sed -n 's/^state: //p')
  p=$(field transcript_path)
  # the conversation to resume, empty when there is none on disk yet
  back=$s
  [ "$1" = resume ] && [ -n "$p" ] && [ ! -f "$p" ] && back=
  imux pane report-agent --source claude-hook --agent claude-code --state "${state:-idle}" -- claude ${back:+--resume "$back"} >/dev/null 2>&1
  # after the report, so that there is a record to name
  name_session "$1"
  ;;
esac
exit 0
