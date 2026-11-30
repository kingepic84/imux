#!/bin/sh
# A stand-in for Claude Code's command line in the tests of `imux setup`. It notes each command it
# is given, with the CLAUDE_CONFIG_DIR it got, as "DIR|WORDS" in $FAKE_CLAUDE_LOG, and succeeds,
# or refuses with the status $FAKE_CLAUDE_EXIT.
if [ -n "${FAKE_CLAUDE_LOG:-}" ]; then
  printf '%s|%s\n' "${CLAUDE_CONFIG_DIR-unset}" "$*" >>"$FAKE_CLAUDE_LOG"
fi
if [ "${FAKE_CLAUDE_EXIT:-0}" != 0 ]; then
  echo "fake claude: refused" >&2
  exit "$FAKE_CLAUDE_EXIT"
fi
echo done
