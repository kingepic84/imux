#!/bin/sh
# Prints the release a CI run is for: the version tag (v...) on the commit that is checked out, when
# the run is for main. Prints nothing when there is no release to make. Needs the tags (a full
# clone).
#
#   scripts/release-tag.sh REF      REF is the ref the run is for (refs/heads/main)
#
# Exit status 1 when the commit carries more than one version tag: which one is meant cannot be told.
set -eu
[ "${1:-}" = "refs/heads/main" ] || exit 0
tags="$(git tag --points-at HEAD --list 'v[0-9]*')"
[ -n "$tags" ] || exit 0
if [ "$(printf '%s\n' "$tags" | wc -l)" -ne 1 ]; then
  echo "release-tag: the commit carries more than one version tag:" $tags >&2
  exit 1
fi
printf '%s\n' "$tags"
