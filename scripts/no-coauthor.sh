#!/bin/sh
# Reject a Co-authored-by trailer. Commitlint cannot: on 0.13.0 no rule forbids a footer
# (footer-type-enum only constrains which token a given type REQUIRES), and `ignores` skips
# whole messages rather than lines, so a pattern there silences a commit instead of one line.
# Commits here are authored by the bot account, which already records who made them, so the
# trailer is a false attribution rather than credit.
# Runs as prek's commit-msg hook; pass_filenames gives it the message file.
if grep -qiE '^[[:space:]]*co-authored-by:' "$@"; then
  printf 'Co-authored-by is not used here: the commit author already records who made it.\n' >&2
  exit 1
fi
exit 0
