#!/usr/bin/env bash
# Runs `cargo test` and `cargo lint` on the last commit of `main`, in a worktree of its own, and writes
# the result to target/full-suite.txt (full output in target/full-suite.log). Stands in for CI
# (user: no tests on GitHub Actions): the checkout itself is shared by sessions mid-edit, so only a
# clean copy of the commit shows whether `main` as committed builds and passes.
# FULL_SUITE_TEST_ARGS adds arguments to `cargo test` (e.g. `-p doesnotexist` to see a FAIL).
set -u
main_dir="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)" || exit 2
cd "$main_dir" || exit 2
export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"
# Its own target dir, kept between runs so the dependencies stay built; never main's target/debug, where a
# worktree's build leaves crates that main's next build takes for fresh.
export CARGO_TARGET_DIR="$main_dir/target/full-suite-target"
# No incremental caches: 3.6 GB of the folder, for a check run now and then (2026-12-29). The price is
# our own crates compiled whole each run.
export CARGO_INCREMENTAL=0
report="$main_dir/target/full-suite.txt"
log="$main_dir/target/full-suite.log"
mkdir -p "$CARGO_TARGET_DIR"

tree="$(mktemp -d "${TMPDIR:-/tmp}/full-suite.XXXXXX")" || exit 2
trap 'git -C "$main_dir" worktree remove --force "$tree" >/dev/null 2>&1; rm -rf "$tree"; git -C "$main_dir" worktree prune' EXIT
git worktree add --detach "$tree" main >/dev/null 2>&1 || { echo "full-suite: worktree add failed" >&2; exit 2; }

started=$(date +%s)
{
	echo "commit: $(git -C "$tree" log -1 --format='%h %s')"
	echo "date:   $(date '+%Y-%m-%d %H:%M')"
} >"$report"
: >"$log"
failed=0
step() { # name, command...
	local name=$1 out="$tree/.step.log"
	shift
	(cd "$tree" && "$@") >"$out" 2>&1
	local code=$?
	{ echo "===== $name: $*"; cat "$out"; } >>"$log"
	if [ $code -eq 0 ]; then
		echo "$name: PASS" >>"$report"
	else
		failed=1
		{ echo "$name: FAIL (exit $code)"; echo "--- last 60 lines:"; tail -n 60 "$out"; echo "---"; } >>"$report"
	fi
}
# shellcheck disable=SC2086 # the extra arguments are meant to split
step test cargo test ${FULL_SUITE_TEST_ARGS:-}
step lint cargo lint
echo "took:   $(($(date +%s) - started)) s" >>"$report"
cat "$report"
exit $failed
