#!/usr/bin/env bash
# SessionStart: removes incremental caches no build has touched for a day.
# Cargo never deletes them: every new feature set, `-p` selection, lint run or Cargo.lock change
# leaves a fresh copy per crate (up to 1 GB each for `fraktvlizer`), and the old ones stay forever
# (23 GB of target/debug/incremental on 2026-11-22). A build that still uses one refreshes its
# mtime, so only orphans go; a wrongly pruned one costs one slower rebuild, nothing else.
# Runs in the background so the session starts at once.
cd "$(git rev-parse --show-toplevel)" || exit 0
nohup find target -mindepth 3 -maxdepth 3 -path 'target/*/incremental/*' -type d -mtime +0 \
	-exec rm -rf {} + >/dev/null 2>&1 &
exit 0
