#!/bin/sh
# Fail when a personal path or user name reaches a tracked file.
set -u
fail=0
hits=$(git grep -nE "$HOME|$(whoami)@" -- . ':!Cargo.lock' || true)
if [ -n "$hits" ]; then
  printf '%s\n' "$hits"
  echo "personal path found" >&2
  fail=1
fi
exit $fail
