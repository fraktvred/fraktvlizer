#!/usr/bin/env bash
# Commits one session's own work in one step (CLAUDE.md › Commits), so nothing of another session's rides along:
#   .claude/hooks/commit-mine.sh --mine <session id> -m <title> [-m <body>]... [--patch <file>]... [--unknown <path>]... <path>...
# Paths are repo-relative (or absolute inside the repo). It refuses, before touching the index, when:
#   - anything is staged already (the index is shared: it would ride in this commit, or this in another's)
#   - a path is OTHER (only another session edited it), or SHARED without --patch (commit only your hunks:
#     `git diff <file> > own.patch`, keep your hunks, pass `--patch own.patch`; the file itself is not named then)
#   - a path is unknown (no session recorded it) and not passed as --unknown (a file your own shell command made)
#   - a staged Rust file is not formatted (rustfmt --edition 2024 --check)
#   - the message mentions Claude (other than a CLAUDE.md file name), or has no title
# Then it stages exactly those paths and patches, shows `git diff --cached --stat`, and commits. If the commit is
# refused (a hook, an empty commit) it unstages what it staged. On success it marks the files committed in this
# session's list, as record-edit.sh does for a plain `git commit`, so owners.sh stops counting them.
# The author is whatever git is given: set GIT_AUTHOR_* / GIT_COMMITTER_* (or `git -c`) in the environment as wanted.
set -u
mine=""
messages=()
patches=()
unknown=()
paths=()
while [ $# -gt 0 ]; do
    case "$1" in
        --mine) mine=$2; shift 2 ;;
        -m) messages+=("-m" "$2"); shift 2 ;;
        --patch) patches+=("$2"); shift 2 ;;
        --unknown) unknown+=("$2"); shift 2 ;;
        --) shift; paths+=("$@"); break ;;
        -*) echo "commit-mine: unknown option $1" >&2; exit 2 ;;
        *) paths+=("$1"); shift ;;
    esac
done
fail() { echo "commit-mine: $*" >&2; exit 1; }
[ -n "$mine" ] || fail "--mine <session id> is required (the id record-edit.sh named at your first edit)"
[ ${#messages[@]} -gt 0 ] || fail "a message (-m <title>) is required"
[ ${#paths[@]} -gt 0 ] || [ ${#patches[@]} -gt 0 ] || [ ${#unknown[@]} -gt 0 ] || fail "no paths or patches given"

here=$(pwd)
prefix=$(git rev-parse --show-prefix) || exit 2
root=$(git rev-parse --show-toplevel) || exit 2
cd "$root" || exit 2
# The root as git writes it (G:/x on Windows) and as the shell does (/g/x): an absolute path may come in either.
roots=("${root//\\//}" "$(pwd)")
hooks="$root/.claude/hooks"
lower() { printf '%s' "$1" | tr '[:upper:]' '[:lower:]'; }
# Repo-relative with forward slashes; a relative path is read from where the script was called.
relative() {
    local p=${1//\\//} r
    case "$p" in
        /*|?:/*)
            for r in "${roots[@]}"; do
                case "$(lower "$p")" in "$(lower "$r")"/*) p=${p:${#r}+1}; break ;; esac
            done ;;
        *) while [[ "$p" == ./* ]]; do p=${p#./}; done; p="$prefix$p" ;;
    esac
    printf '%s' "$p"
}

git diff --cached --quiet || fail "something is staged already (another session's, or left over): $(git diff --cached --name-only | tr '\n' ' ')"

message=$(printf '%s\n' "${messages[@]}" | grep -v -x -e '-m')
if printf '%s' "$message" | grep -i claude | grep -qvi 'claude\.md'; then
    fail "the message mentions Claude (the repo is public: no Claude in commits)"
fi

owners=$("$hooks/owners.sh" --mine "$mine")
state_of() { # path → its owners.sh state, or "clean" when git has no change for it
    printf '%s\n' "$owners" | awk -v want="$(lower "$1")" '{ s = $1; $1 = ""; sub(/^ +/, ""); sub(/ +\(other sessions:.*$/, ""); if (tolower($0) == want) { print s; exit } }'
}

stage=()
for p in "${paths[@]}"; do
    p=$(relative "$p")
    s=$(state_of "$p")
    case "$s" in
        mine) stage+=("$p") ;;
        SHARED) fail "$p is SHARED with another session: commit your hunks with --patch, not the file" ;;
        OTHER) fail "$p is OTHER: only another session edited it" ;;
        unknown) fail "$p is unknown (no session recorded it): pass it as --unknown if your own shell command made it" ;;
        "") fail "$p has no change to commit" ;;
        *) fail "$p: unexpected state '$s'" ;;
    esac
done
for p in "${unknown[@]}"; do
    p=$(relative "$p")
    s=$(state_of "$p")
    case "$s" in
        unknown|mine) stage+=("$p") ;;
        "") fail "$p has no change to commit" ;;
        *) fail "$p is $s, not unknown" ;;
    esac
done
for f in "${patches[@]}"; do
    [ -f "$f" ] || f="$here/$f"
    [ -f "$f" ] || fail "patch $f not found"
    git apply --cached --check "$f" || fail "patch $f does not apply to the index"
done

# Stage, check and commit; anything refused from here unstages what this run staged.
unstage() { git reset -q -- "${stage[@]}" $(for f in "${patches[@]}"; do git apply --numstat "$f" 2>/dev/null | cut -f3; done) 2>/dev/null; }
[ ${#stage[@]} -gt 0 ] && { git add -- "${stage[@]}" || { unstage; fail "git add failed"; }; }
for f in "${patches[@]}"; do
    [ -f "$f" ] || f="$here/$f"
    git apply --cached "$f" || { unstage; fail "patch $f did not apply"; }
done

rust=$(git diff --cached --name-only --diff-filter=ACM -- '*.rs')
if [ -n "$rust" ] && command -v rustfmt >/dev/null; then
    # The staged text, not the working tree's, is what goes in. On stdin `--check` prints the diff but exits 0,
    # so the formatted text is compared instead.
    unformatted=""
    while IFS= read -r f; do
        staged=$(git show ":$f")
        formatted=$(printf '%s\n' "$staged" | rustfmt --edition 2024 --config-path "$root/rustfmt.toml" 2>/dev/null) || formatted=""
        [ "$staged" = "$formatted" ] || unformatted="$unformatted $f"
    done <<<"$rust"
    [ -z "$unformatted" ] || { unstage; fail "not formatted (rustfmt --edition 2024 <file>):$unformatted"; }
fi

git diff --cached --stat
if ! git commit -q "${messages[@]}"; then
    unstage
    fail "git commit refused; nothing is staged now"
fi
git log -1 --format='committed %h %s'

# Mark the files committed in this session's list (owners.sh stops counting edits before this line).
list="$(git rev-parse --git-common-dir)/claude-sessions/$mine"
if [ -f "$list" ]; then
    now=$(date +%s)
    git diff-tree --no-commit-id --name-only -r HEAD | sed "s/^/$now !/" >>"$list"
fi
