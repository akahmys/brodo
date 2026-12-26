#!/bin/bash
# The gate (AUDITING.md). Runs every mechanical check on CODING.md and TESTING.md, then the
# tests, and ends `=== AUDIT PASSED ===` or `=== AUDIT FAILED ===`. Each step is one
# `echo "[...]"` line, so the step list in AUDITING.md can be derived from this file.
set -u
# A pipeline fails when any of its commands does, so that a producer that stops early, its
# consumer having read nothing, is not read as a consumer that found nothing (ADR-0003).
set -o pipefail
cd "$(dirname "$0")/../.." || exit 1

# A neutral environment. An empty RUSTFLAGS overrides `rustflags` in any cargo
# configuration, the user's included, which could otherwise switch a lint off (Rule 19).
export RUSTFLAGS=""
unset CARGO_ENCODED_RUSTFLAGS CLIPPY_CONF_DIR RUSTDOCFLAGS
# No check leaves a `__pycache__`, which would be a change in the tree the gate judges and in
# the copy `selftest.py` makes of it (ADR-0003).
export PYTHONDONTWRITEBYTECODE=1

ERROR=0
fail() { echo "  FAIL: $*"; ERROR=1; }
# On GitHub Actions the two checks that read files kept on the owner's machine alone, the
# local list of forbidden sources and the personal rules, cannot run; each says so, and the
# run before a push, on that machine, still runs them (ADR-0034).
REMOTE=0
[ "${GITHUB_ACTIONS:-}" = "true" ] && REMOTE=1
# Each compiler error with its location, without the warnings around it.
errors_only() { awk '/^error/ { e = $0; next } e && /^ *--> / { print e; print; e = "" }' | head -40; }
for tool in cargo cargo-deny cargo-mutants cargo-semver-checks betterleaks python3 git; do
    command -v "$tool" >/dev/null 2>&1 || { echo "missing tool: $tool"; exit 1; }
done
# The project's own settings (scripts/audit/project.py).
setting() { python3 scripts/audit/project.py "$1"; }
UNTRUSTED_INPUT=$(setting UNTRUSTED_INPUT)
TARGETS=$(setting TARGETS)
SRC_DIRS=$(find crates -maxdepth 2 -type d -name src | sort | tr '\n' ' ')
MEMBERS=$(cargo metadata --no-deps --format-version 1 \
    | python3 -c "import sys,json;print(' '.join(p['name'] for p in json.load(sys.stdin)['packages']))")

# A pass is recorded for the commit only when the tree held no change from the gate's start
# to its end, so that `scripts/hooks/pre-push` lets through what the gate ran on (ADR-0003).
clean_at_start=$(git status --porcelain 2>/dev/null)
head_at_start=$(git rev-parse -q --verify HEAD 2>/dev/null)

# A slow check is left out, and says so, where nothing it reads changed since a commit the
# gate passed at with it run; `ran` holds those that ran, recorded with the pass (ADR-0003).
ran=""
left_out() {
    local since
    if since=$(python3 scripts/audit/unchanged.py "$1" 2>&1); then
        echo "  LEFT OUT: only documents $1 does not read changed since $since, where it passed"
    else ran+=" $1"; return 1; fi
}

echo "=== audit ==="

# Cargo removes no build output of its own that a later build has replaced (ADR-0003).
echo "[Disk] target/debug past 20 GiB, and target/semver-checks's old releases, are deleted..."
debug_kib=$(du -sk target/debug 2>/dev/null | cut -f1)
if [ "${debug_kib:-0}" -gt $((20 * 1024 * 1024)) ]; then
    echo "  Deleting target/debug, $((debug_kib / 1024 / 1024)) GiB"
    cargo clean --quiet --profile dev || fail "cargo clean --profile dev"
fi
# Its directories end `-3_1_0` or hold `-3_1_0-`: the baseline's, and the workspace's own.
kept=$(git tag --merged HEAD --list 'v[0-9]*' --sort=-v:refname | head -1 | tr . _)
own=$(sed -nE 's/^version = "([0-9.]+)"/\1/p' Cargo.toml | head -1 | tr . _)
for dir in target/semver-checks/git-v* target/semver-checks/local-*; do
    case "$dir-" in
        *-"${kept:-none}"-* | *-"${own:-none}"-*) ;;
        *) [ ! -d "$dir" ] || rm -rf "$dir" ;;
    esac
done
echo "  PASS"

echo "[Toolchain] rust-version, the pin and the running compiler agree..."
pin=$(sed -nE 's/^channel = "([0-9.]+)"/\1/p' rust-toolchain.toml)
stated=$(sed -nE 's/^rust-version = "([0-9.]+)"/\1/p' Cargo.toml)
running=$(rustc --version | awk '{print $2}')
if [ "${pin%.*}" != "$stated" ]; then fail "rust-version $stated, pin $pin"
elif [ "$running" != "$pin" ]; then fail "rustc $running runs, $pin is pinned"
else echo "  PASS ($pin)"; fi

# The versions `audit.yml` installs are the one home of each cargo tool's pin, so that the
# gate on GitHub and on the owner's machine run the same tools (ADR-0034); betterleaks' is
# checked with its scans below.
echo "[Tools] each cargo tool runs the version .github/workflows/audit.yml installs..."
ERROR_BEFORE=$ERROR; ERROR=0
installs=$(sed -nE 's/^ *cargo install --locked (.*)$/\1/p' .github/workflows/audit.yml | head -1)
for tool in cargo-deny cargo-mutants cargo-nextest cargo-semver-checks; do
    pinned=$(tr ' ' '\n' <<<"$installs" | sed -nE "s/^$tool@([0-9][0-9.]*)$/\1/p")
    # The first line names the version: cargo-nextest's goes on with its build's details.
    running=$(cargo "${tool#cargo-}" --version 2>/dev/null | awk 'NR == 1 {print $2}')
    [ -n "$pinned" ] && [ "$running" = "$pinned" ] \
        || fail "$tool ${running:-none} runs, .github/workflows/audit.yml installs ${pinned:-none}"
    others=$(grep -ohE "$tool@[0-9][0-9.]*" .github/workflows/*.yml | sort -u | grep -vx "$tool@$pinned")
    [ -z "$others" ] || fail "a workflow installs $(tr '\n' ' ' <<<"$others")beside $tool@$pinned"
done
[ $ERROR -eq 0 ] && echo "  PASS ($installs)"
[ $ERROR_BEFORE -eq 0 ] || ERROR=1

echo "[T3] The audit's own checks pass as the tree is and fail on a defect each exists to find..."
left_out T3 || python3 scripts/audit/selftest.py || ERROR=1

echo "[Rules 4, 11, 19, 20, L1, L3, L4, V1, V3, V7, V8, T6] Workspace members, lint inheritance, layer order, version, fuzzer, layout..."
python3 scripts/audit/workspace.py || ERROR=1

echo "[Rules 1, 4, 6, 7, 9, 10, 16, 17, 18, 19] cargo clippy --workspace --all-targets -D warnings..."
clippy_out=$(cargo clippy --workspace --all-targets --quiet -- -D warnings 2>&1)
clippy_status=$?
# clippy.toml paths that resolve to nothing are warnings `-D warnings` does not promote.
if grep -q "does not refer to a" <<<"$clippy_out"; then
    grep -A2 "does not refer to a" <<<"$clippy_out"; fail "clippy.toml names a path that does not exist"
elif [ $clippy_status -ne 0 ]; then
    errors_only <<<"$clippy_out"; fail "clippy"
else echo "  PASS"; fi

# Code behind a cargo feature is linted, and so built, with no default features and with each
# feature alone, not only with the defaults the step above takes.
echo "[Rule 10] cargo clippy with no default features and with each feature alone..."
feature_sets=""; ERROR_BEFORE=$ERROR; ERROR=0
for member in $MEMBERS; do
    features=$(cargo metadata --no-deps --format-version 1 | python3 -c "
import sys, json
for p in json.load(sys.stdin)['packages']:
    if p['name'] == '$member':
        print(' '.join(f for f in p['features'] if f != 'default'))")
    for set in "" $features; do
        if ! out=$(cargo clippy -p "$member" --all-targets --no-default-features \
                ${set:+--features "$set"} --quiet -- -D warnings 2>&1); then
            errors_only <<<"$out"; fail "clippy -p $member --no-default-features ${set:+--features $set}"
        fi
        feature_sets+=" $member[${set:-none}]"
    done
done
[ $ERROR -eq 0 ] && echo "  PASS ($feature_sets )"
[ $ERROR_BEFORE -eq 0 ] || ERROR=1

# Rules 2 and 3 apply to production code only, so they run apart from the clippy step above,
# with every feature, so that a module behind one is read (ADR-0021).
# The workspace lints fire here too; lint_filter.py keeps each step to its own lints.
# Both warn rather than deny their lints and fail if clippy does not finish: a finding
# that stops the build of one crate would otherwise leave the crates above it unlinted,
# and the step would pass having checked them not at all (ADR-0002).
echo "[Rule 2] No panic in production code..."
if json=$(cargo clippy --workspace --lib --bins --all-features --quiet --message-format=json -- \
        -W clippy::unwrap_used -W clippy::expect_used -W clippy::panic \
        -W clippy::unreachable -W clippy::todo -W clippy::unimplemented 2>/dev/null); then
    python3 scripts/audit/lint_filter.py clippy::unwrap_used clippy::expect_used \
        clippy::panic clippy::unreachable clippy::todo clippy::unimplemented <<<"$json" || ERROR=1
else fail "clippy did not finish on the workspace"; fi

echo "[Rules 2, 4, 15, 18, 19] No assert!, unsafe only in the listed module, no recursion without a stated bound, exceptions only for listed lints..."
python3 scripts/audit/source.py || ERROR=1

echo "[Rule 3] No indexing or slicing in the modules that parse untrusted input..."
checked=""
for module in $UNTRUSTED_INPUT; do
    crate=$(cut -d/ -f2 <<<"$module")
    if [ ! -e "$module" ]; then fail "$module (project.py) does not exist"; continue; fi
    if ! grep -qw "$crate" <<<"$MEMBERS"; then fail "$crate (project.py) is not a member"; continue; fi
    if json=$(cargo clippy -p "$crate" --lib --bins --all-features --quiet --message-format=json -- \
            -W clippy::indexing_slicing 2>/dev/null); then
        python3 scripts/audit/lint_filter.py --under "$module" \
            clippy::indexing_slicing <<<"$json" || ERROR=1
    else fail "clippy did not finish on $crate"; fi
    checked+=" $module"
done
[ -n "$checked" ] || echo "  PASS (no module is listed in project.py)"

# `String` as `Result`'s own error however its types nest, so that
# `Result<BTreeMap<String, String>, E>` passes, and errors filtered away, each however its
# lines break (ADR-0002).
echo "[Rules 8, 9] No String or anyhow errors in library crates, no errors filtered away..."
python3 scripts/audit/source.py --errors || ERROR=1

echo "[Rule 10] cargo fmt --all --check..."
if cargo fmt --all --check >/dev/null 2>&1; then echo "  PASS"
else cargo fmt --all --check 2>&1 | grep '^Diff in' | sort -u; fail "run 'cargo fmt --all'"; fi

# Rule 12: a crate that compiles C pulls `cc`. A tree cargo cannot give fails, rather than
# passing as one without `cc` (ADR-0005).
echo "[Rule 12] No dependency compiles C ($TARGETS)..."
c_builders=""; ERROR_BEFORE=$ERROR; ERROR=0
for member in $MEMBERS; do
    for triple in $TARGETS; do
        if ! tree=$(cargo tree -p "$member" --target "$triple" --all-features --edges normal,build \
                --prefix none 2>&1); then
            fail "cargo tree -p $member --target $triple"
        elif grep -q '^cc v' <<<"$tree"; then
            c_builders+=" $member($triple)"
        fi
    done
done
[ -z "$c_builders" ] || fail "these pull cc:$c_builders (cargo tree -p <crate> --target <triple> -i cc)"
[ $ERROR -eq 0 ] && echo "  PASS"
[ $ERROR_BEFORE -eq 0 ] || ERROR=1

echo "[T1, T15] Tests: in src/, each module's in its tests.rs, #[ignore] only as needing what the repository lacks, and each test's files in its own directory..."
stray=$(find $SRC_DIRS \( -name '*_test.rs' -o -name '*_tests.rs' -o -name 'test_*.rs' \
    -o -name 'test.rs' \) 2>/dev/null)
[ -z "$stray" ] || { echo "$stray"; fail "test files in src/ named other than tests.rs"; }
# A module's tests in its tests.rs, declared last; an ignore written directly or under
# `cfg_attr`, however its lines break, in any target; and the directory tests write in
# named by one file alone.
python3 scripts/audit/source.py --ignores || ERROR=1

echo "[Docs, S3] Language, tense, links, ADR index, provenance record, rustdoc..."
python3 scripts/audit/documents.py || ERROR=1
if ! out=$(RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features --quiet 2>&1); then
    echo "$out" | head -20; fail "cargo doc"
fi

echo "[T11] Every mutant excluded as equivalent says why, and still exists..."
left_out T11 || python3 scripts/audit/mutants.py || ERROR=1

echo "[V9] From 1.0, no break of the last release's API or of mestolo's command line beyond what the version allows..."
left_out V9 || python3 scripts/audit/semver.py || ERROR=1

echo "[Rule 13] cargo deny check (licences, advisories, bans, sources)..."
if out=$(cargo deny check 2>&1); then echo "  PASS"
else echo "$out" | grep -E "^error" | head -20; fail "cargo deny"; fi

echo "[S1] The local list of forbidden sources the guard reads..."
if [ $REMOTE -eq 1 ]; then echo "  SKIPPED on GitHub Actions: the list stays on the owner's machine"
else python3 scripts/hooks/provenance_guard.py --check || ERROR=1
     python3 scripts/hooks/provenance_guard.py --scan || ERROR=1; fi

# betterleaks, failing on a finding, an error, or a scan of no byte: it exits 0 on a
# directory that does not exist and on empty input, so that a scan of nothing would
# otherwise read as one that found nothing (ADR-0003). It logs to standard error.
leaks() {
    local log
    log=$(betterleaks "$@" --no-banner --redact 2>&1 >/dev/null) || return 1
    grep -qE 'scanned ~[1-9]' <<<"$log" || { echo "  betterleaks $1 scanned no byte"; return 1; }
}

echo "[Rules 14, L2] Secrets, personal data and paths outside the project..."
ERROR_BEFORE=$ERROR; ERROR=0
[ "$(git config core.hooksPath)" = "scripts/hooks" ] \
    || fail "the commit hooks are not installed: git config core.hooksPath scripts/hooks"
# The version `audit.yml` installs is the one that runs here, so that the gate on GitHub and
# on the owner's machine read `.betterleaks.toml` alike (ADR-0034).
pinned=$(sed -nE 's#.*/releases/download/v([0-9][0-9.]*)/betterleaks_.*#\1#p' .github/workflows/audit.yml | head -1)
running=$(betterleaks version 2>&1 | head -1)
[ -n "$pinned" ] && [ "$running" = "$pinned" ] \
    || fail "betterleaks ${running:-none} runs, .github/workflows/audit.yml installs ${pinned:-none}"
# betterleaks reads `.betterleaks.toml` only when given it (`-c`), from 1.10.0, so every
# scan by the project's rules names it, and the project's rules are counted beyond the
# default ones its `[extend]` loads (ADR-0003).
count() { betterleaks config check "$@" 2>&1 | sed -nE 's/^OK: ([0-9]+) rules.*/\1/p'; }
default=$(count); rules=$(count -c .betterleaks.toml)
[ "${rules:-0}" -gt "${default:-0}" ] \
    || fail "betterleaks loaded ${rules:-no} rules from .betterleaks.toml, its default ${default:-none}; is [extend] or a rule of the project's missing?"
leaks dir . -c .betterleaks.toml \
    || fail "betterleaks: run 'betterleaks dir . --no-banner --redact -c .betterleaks.toml'"
# betterleaks' default allow-list skips paths by name (`node_modules/`, `.svg`, …); read
# through standard input, every text file git would commit, and every text blob of the
# history, is scanned whatever its name (ADR-0003).
everything() { python3 scripts/audit/leak_input.py --tree && python3 scripts/audit/leak_input.py --history; }
everything | leaks stdin -c .betterleaks.toml \
    || fail "a secret or a path outside the project, read through standard input: run 'python3 scripts/audit/leak_input.py --tree | betterleaks stdin'"
out=$(python3 scripts/audit/paths.py) || { echo "$out"; ERROR=1; }
# The commits the hooks may have been skipped for: on GitHub those a push brought
# (`$COMMIT_RANGE`, set by the workflow), here those not yet pushed. Each is held to the
# commit-msg check, and every message to the project's rules (ADR-0003).
range="${COMMIT_RANGE:-}"
if [ -z "$range" ] && git rev-parse -q --verify '@{upstream}' >/dev/null; then range='@{upstream}..HEAD'; fi
case "$range" in 0000000000000000000000000000000000000000..*) range="${range#*..}^!";; esac
if [ -n "$range" ] && git rev-parse --verify -q HEAD >/dev/null; then
    commits=$(git rev-list "$range")
    if [ -n "$commits" ]; then
        # shellcheck disable=SC2086
        out=$(python3 scripts/hooks/commit_msg_check.py --commits $commits) \
            || { echo "$out"; fail "a commit made breaks the commit-msg check"; }
    fi
fi
if git rev-parse --verify -q HEAD >/dev/null; then
    git log --format='%B' | leaks stdin -c .betterleaks.toml \
        || fail "a secret or a path outside the project in a commit message"
fi
PERSONAL="${PERSONAL_LEAKS:-$HOME/.config/betterleaks/personal.toml}"
if [ $REMOTE -eq 1 ]; then
    echo "  SKIPPED on GitHub Actions: the personal rules stay on the owner's machine"
    if git rev-parse --verify -q HEAD >/dev/null; then
        leaks git . -c .betterleaks.toml \
            || fail "a secret or a path outside the project in the history"
    fi
elif [ ! -f "$PERSONAL" ]; then
    fail "no personal rules at \$PERSONAL_LEAKS or the default (AUDITING.md §2)"
else
    leaks dir . -c "$PERSONAL" \
        || fail "personal data in the working tree"
    everything | leaks stdin -c "$PERSONAL" \
        || fail "personal data, read through standard input"
    if git rev-parse --verify -q HEAD >/dev/null; then
        # The history too: a commit made with --no-verify skipped the hooks.
        leaks git . -c .betterleaks.toml \
            || fail "a secret or a path outside the project in the history"
        leaks git . -c "$PERSONAL" \
            || fail "personal data in the history"
        git log --format='%an%n%ae%n%cn%n%ce%n%B' \
            | leaks stdin -c "$PERSONAL" \
            || fail "personal data in a commit message or author"
    fi
fi
[ $ERROR -eq 0 ] && echo "  PASS"
[ $ERROR_BEFORE -eq 0 ] || ERROR=1

# The list is held before the tests run, and its failure ends the gate there: building the
# test binaries takes a minute, running them the most of the gate (ADR-0022).
echo "[T2] Every test is in its crate's test-list.txt, and every listed test exists..."
if ! python3 scripts/audit/tests.py; then
    echo "  The tests are not run until the list is mended: python3 scripts/audit/tests.py --update"
    echo "=== AUDIT FAILED ==="; exit 1
fi

# Each test binary behind `rss_guard.py`, as the mutation run's are, so that a test that
# runs away is killed rather than taking the machine down; doctests run without it, rustdoc
# taking no runner (ADR-0023).
# They are left out, and GitHub Actions alone runs them, where nothing they read changed
# since a commit they passed at; where the check cannot tell, they run (ADR-0003).
echo "[Gate] cargo test --workspace --all-features, each binary under a memory and CPU limit..."
without_tests=0
if since=$(python3 scripts/audit/unchanged.py 2>&1); then
    without_tests=1
    echo "  LEFT OUT: only documents and the version changed since $since, where the tests passed"
else
    echo "  They run: $(tail -1 <<<"$since")"
fi
guard_log=target/rss_guard-gate.log; rm -f "$guard_log"
host=$(rustc -vV | sed -nE 's/^host: //p' | tr 'a-z-' 'A-Z_')
if [ $without_tests -eq 1 ]; then :
elif out=$(env "CARGO_TARGET_${host}_RUNNER=$PWD/scripts/audit/rss_guard.py" \
        RSS_GUARD_MIB="$(setting TEST_GUARD_MIB)" \
        RSS_GUARD_CPU_SECONDS="$(setting TEST_GUARD_CPU_SECONDS)" \
        RSS_GUARD_LOG="$PWD/$guard_log" cargo test --workspace --all-features --quiet 2>&1); then
    passed=$(grep -oE 'test result: ok\. [0-9]+ passed' <<<"$out" | awk '{s += $4} END {print s + 0}')
    guarded=$(wc -l <"$guard_log" 2>/dev/null | tr -d ' ')
    if [ "${guarded:-0}" -eq 0 ]; then fail "rss_guard.py logged nothing: the test binaries ran unguarded"
    elif [ "$passed" -eq 0 ]; then fail "cargo test passed no test"
    else echo "  PASS ($passed tests, $guarded binaries guarded)"; fi
else echo "$out" | grep -E "^test .* FAILED|^error|panicked|^rss_guard" | head -20; fail "cargo test"; fi

if [ $ERROR -ne 0 ]; then echo "=== AUDIT FAILED ==="; exit 1; fi
if [ -z "$clean_at_start" ] && [ -n "$head_at_start" ] && [ -z "$(git status --porcelain)" ] \
        && [ "$(git rev-parse HEAD)" = "$head_at_start" ]; then
    # An empty record is a pass with the tests, which one without them never replaces.
    record="target/gate-passed/$head_at_start"
    mkdir -p target/gate-passed
    if [ $without_tests -eq 0 ]; then : >"$record"
    elif [ ! -e "$record" ]; then echo "without the tests, since $since" >"$record"; fi
    # Each check that ran, with the release `semver.py` compared with.
    baseline=$(cd scripts/audit && python3 -c "import semver; print(semver.baseline()[0])")
    for check in $ran; do
        mkdir -p "target/gate-ran/$check"
        echo "$baseline" >"target/gate-ran/$check/$head_at_start"
    done
    echo "  Recorded a pass at $head_at_start for scripts/hooks/pre-push"
else
    echo "  No pass recorded: the tree changed or held changes, so a push of HEAD is refused"
fi
echo "=== AUDIT PASSED ==="
