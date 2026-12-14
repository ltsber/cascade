#!/usr/bin/env bash
# gate.sh -- one-command quality gate for the mc189 (Minecraft 1.8.9) repo.
#
# Usage:
#   scripts/gate.sh [--quick] [--release] [-h|--help]
#
#   (default)   fmt + build + test + clippy (workspace), fallback crates,
#               public-tree check, launcher + game smokes.
#   --quick     Same, but SKIP smokes and the release build (CI-fast path).
#   --release   Default stages PLUS: build mc189-game in release mode and
#               run `cascade --help` on the release binary. Wins over
#               --quick if both are given (a warning is printed).
#
# Exit codes: 0 = every stage PASS or SKIP, 1 = at least one stage FAIL,
#             2 = usage error / fatal setup failure (bad flag, cannot cd,
#                 cannot create TMPDIR). Never uses `set -e`: stages are
#                 collected and reported in a summary table at the end.
#
# Environment:
#   CARGO_BUILD_JOBS  Cargo parallelism. Default 2 (this machine: HDD,
#                     4 GB RAM; .cargo/config.toml also says jobs = 2).
#                     Values > 2 are clamped to 2 with a warning, values
#                     that are not a positive integer fall back to 2.
#   TMPDIR            Scratch dir for captured stage logs. Default
#                     /home/ltsber/.cache/mc189-tmp (created with mkdir -p).
#                     The only writes outside cargo's target/ dirs are here
#                     (plus, for standalone fallback crates, cargo's normal
#                     per-crate Cargo.lock/target refresh -- see below).
#
# Everything cargo does runs --offline (CARGO_NET_OFFLINE=true is also
# exported). No network, no sudo. Idempotent: safe to re-run at any time;
# cargo incremental artefacts under target/ are the only persistent state.
#
# Stages (in order):
#   preflight       cargo / repo layout sanity.
#   fmt             cargo fmt --all --check            (workspace members)
#   fmt-fallback    cargo fmt --check per non-member crate (see below)
#   build           cargo build --workspace --offline
#   test            cargo test --workspace --offline
#   clippy          cargo clippy --workspace --all-targets --offline -- -D warnings
#   test-fallback   cargo test --manifest-path <crate> --offline, per non-member
#   clippy-fallback cargo clippy --all-targets --manifest-path <crate> -- -D warnings
#   public-tree     python3 tools/check_public_tree.py --history
#                   (SKIP, not FAIL, if the script / python3 / git is absent)
#   smoke-launcher  CASCADE_LAUNCHER_SMOKE=1 cascade-launcher   (timeout 20)
#                   [skipped by --quick]
#   smoke-game      cascade --help and cascade --version        (timeout 20)
#                   Both paths exit before any window is opened
#                   (mc189-game main.rs: --help prints USAGE and returns 0,
#                   --version prints and returns 0), so no display is needed.
#                   [skipped by --quick]
#   release-game-help  cargo build --release -p mc189-game, then
#                   cascade --help on the release binary.    [--release only]
#   (`cargo fmt` takes no --offline flag -- it only runs the local rustfmt --
#    so that one stage omits it; every network-capable cargo call has it.)
#
# Workspace transition (Wave 1 unification): the root Cargo.toml members
# list is parsed simply (awk range + grep of quoted strings) and re-parsed
# before the fallback and smoke/release stages, so the gate works both
# before and after a crate joins the root workspace:
#   * Member crates are covered by the --workspace stages.
#   * Non-member crates with their own empty [workspace] table are built
#     standalone via --manifest-path (their TEMPORARY pre-integration mode).
#   * Non-member crates WITHOUT a [workspace] table cannot be built via
#     --manifest-path yet (cargo refuses: "believes it's in a workspace
#     when it's not" / workspace-inheritance errors). Those are reported
#     as SKIP (pending integration), never as a false FAIL, and are fully
#     covered by the --workspace stages as soon as they become members.
# Known limitation: membership is a snapshot per stage; if another agent
# edits the members list mid-run, later stages see the new list but earlier
# stages already ran against the old one. Re-run the gate when the tree
# settles. The --release stage is likewise only lightly exercised during
# the transition (release builds are slow on this machine).
#
# Smoke binaries are never taken on faith when stale: if the workspace
# build failed, a member binary smoke is SKIPped ("refusing stale binary")
# instead of passing on an old artefact. Non-member smokes build fresh via
# --manifest-path first (subject to the membership SKIP above).

set -u

PROG="$(basename "${BASH_SOURCE[0]}")"

usage() {
    cat <<EOF
Usage: scripts/${PROG} [--quick] [--release]

  (default)   fmt, build, test, clippy, fallback crates, public-tree, smokes
  --quick     skip smokes and the release build
  --release   additionally build mc189-game (release) and run: cascade --help
  -h, --help  show this help

Exit: 0 = all stages PASS/SKIP, 1 = a stage FAILED, 2 = usage/setup error.
Env:  CARGO_BUILD_JOBS (default 2, clamped to <=2), TMPDIR
      (default /home/ltsber/.cache/mc189-tmp).
EOF
}

# ---- flags ---------------------------------------------------------------
QUICK=0
RELEASE=0
for arg in "$@"; do
    case "$arg" in
        --quick)   QUICK=1 ;;
        --release) RELEASE=1 ;;
        -h|--help) usage; exit 0 ;;
        *) echo "${PROG}: unknown argument '${arg}'" >&2; usage >&2; exit 2 ;;
    esac
done
if [ "$RELEASE" -eq 1 ] && [ "$QUICK" -eq 1 ]; then
    echo "${PROG}: WARNING: --quick and --release given together; --release wins (smokes + release build will run)." >&2
    QUICK=0
fi

# ---- locations, jobs, tmpdir ---------------------------------------------
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)" || exit 2
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)" || exit 2
cd "$REPO_ROOT" || { echo "${PROG}: FATAL: cannot cd to ${REPO_ROOT}" >&2; exit 2; }

JOBS="${CARGO_BUILD_JOBS:-2}"
case "$JOBS" in
    ''|*[!0-9]*)
        echo "${PROG}: WARNING: CARGO_BUILD_JOBS='${CARGO_BUILD_JOBS:-}' is not a positive integer; using 2." >&2
        JOBS=2 ;;
esac
case "$JOBS" in
    1|2) ;;
    *)
        echo "${PROG}: WARNING: CARGO_BUILD_JOBS=${JOBS} is outside the gate cap of 1..=2; clamping to 2." >&2
        JOBS=2 ;;
esac
export CARGO_BUILD_JOBS="$JOBS"
export CARGO_NET_OFFLINE=true

TMPDIR="${TMPDIR:-/home/ltsber/.cache/mc189-tmp}"
mkdir -p "$TMPDIR" || { echo "${PROG}: FATAL: cannot create TMPDIR ${TMPDIR}" >&2; exit 2; }
export TMPDIR

SMOKE_TIMEOUT=20
GATE_START=$(date +%s)
WORKSPACE_BUILD_RC=1   # set by the build stage; guards smokes vs stale binaries

# ---- result collection ----------------------------------------------------
STAGE_NAMES=()
STAGE_STATUSES=()
STAGE_SECS=()
STAGE_DETAILS=()

fmt_dur() { # seconds -> "12s" / "1m05s"
    local s="$1"
    if [ "$s" -ge 60 ]; then printf '%dm%02ds' $((s / 60)) $((s % 60));
    else printf '%ds' "$s"; fi
}

stage_begin() { printf '\n==> RUN  %s\n' "$1"; }

record() { # name status start_epoch detail
    local now rc_name="$1" status="$2" start="$3" detail="${4:-}"
    now=$(date +%s)
    local secs=$((now - start))
    STAGE_NAMES+=("$rc_name")
    STAGE_STATUSES+=("$status")
    STAGE_SECS+=("$secs")
    STAGE_DETAILS+=("$detail")
    printf '==> [%s] %s (%s)%s\n' "$status" "$rc_name" "$(fmt_dur "$secs")" \
        "$( [ -n "$detail" ] && printf ' -- %s' "$detail" )"
}

status_of() { if [ "$1" -eq 0 ]; then printf 'PASS'; else printf 'FAIL'; fi; }

# ---- workspace membership (parsed simply, re-parsed per stage group) -----
MEMBERS=""
parse_members() { # prints newline-separated member paths, no trailing slash
    [ -f "$REPO_ROOT/Cargo.toml" ] || return 0
    awk '
        /^members[[:space:]]*=/ { inm=1; print; if ($0 ~ /\]/) inm=0; next }
        inm { print; if (/^\]/) inm=0 }
    ' "$REPO_ROOT/Cargo.toml" | grep -o '"[^"]*"' | tr -d '"' | sed 's:/$::' || true
}
refresh_members() { MEMBERS="$(parse_members)"; }

is_member() { # $1 = relative crate dir, e.g. crates/mc189-sim
    [ -n "$MEMBERS" ] && printf '%s\n' "$MEMBERS" | grep -Fxq "$1"
}

is_membership_error() { # $1 = log file: cargo refused, not a code failure
    grep -qE "believes it's in a workspace when it's not|error inheriting .* from workspace|is not a member of .*workspace|did not match any packages" "$1" 2>/dev/null
}

locate_binary() { # $1 = binary name, $2 = profile (debug|release); prints path or empty
    local bin="$1" profile="$2" cand
    cand="$REPO_ROOT/target/${profile}/${bin}"
    if [ -x "$cand" ]; then printf '%s' "$cand"; return 0; fi
    for cand in "$REPO_ROOT"/crates/*/target/"${profile}"/"${bin}"; do
        if [ -x "$cand" ]; then printf '%s' "$cand"; return 0; fi
    done
    printf ''
}

BIN_PATH=""
BIN_REASON=""
# ensure_binary <bin> <crate-relpath> <profile> <pkg>
#   0 = BIN_PATH set to a fresh binary; 1 = real failure (BIN_REASON set);
#   2 = pending-integration SKIP (BIN_REASON set).
ensure_binary() {
    local bin_name="$1" rel="$2" profile="$3" pkg="$4"
    BIN_PATH=""
    BIN_REASON=""
    refresh_members
    if is_member "$rel"; then
        if [ "$profile" = "debug" ] && [ "$WORKSPACE_BUILD_RC" -ne 0 ]; then
            BIN_REASON="workspace build failed; refusing stale ${bin_name} binary"
            return 2
        fi
        BIN_PATH="$(locate_binary "$bin_name" "$profile")"
        if [ -n "$BIN_PATH" ] && [ "$BIN_PATH" = "$REPO_ROOT/target/${profile}/${bin_name}" ]; then
            return 0
        fi
        if [ "$profile" = "release" ] && [ -n "$BIN_PATH" ]; then
            return 0   # release stage built it just before calling
        fi
        BIN_REASON="${bin_name} not found at target/${profile}/${bin_name} (member crate)"
        return 1
    fi
    # Non-member: build fresh via --manifest-path, classifying membership refusal.
    local manifest="$REPO_ROOT/${rel}/Cargo.toml"
    local log="${TMPDIR}/gate-build-${pkg}-${profile}.log"
    local rc
    echo "  building ${pkg} (${profile}) via --manifest-path ${manifest} ..."
    if [ "$profile" = "release" ]; then
        cargo build --release --offline -j "$JOBS" --manifest-path "$manifest" >"$log" 2>&1; rc=$?
    else
        cargo build --offline -j "$JOBS" --manifest-path "$manifest" >"$log" 2>&1; rc=$?
    fi
    cat "$log"
    if [ "$rc" -ne 0 ]; then
        if is_membership_error "$log"; then
            BIN_REASON="${pkg} is not a root member yet and not standalone; --manifest-path refused (pending integration)"
            return 2
        fi
        BIN_REASON="--manifest-path build of ${pkg} failed (exit ${rc})"
        return 1
    fi
    BIN_PATH="$(locate_binary "$bin_name" "$profile")"
    if [ -n "$BIN_PATH" ]; then return 0; fi
    BIN_REASON="${bin_name} not found after --manifest-path build of ${pkg}"
    return 1
}

# ---- fallback stage runner (fmt / test / clippy over non-member crates) --
FB_STATUS="SKIP"
FB_DETAIL=""
run_fallback_stage() { # $1 = fmt|test|clippy
    local kind="$1"
    local ran=0
    local failed_list="" skipped_list="" tested_list="" ran_list=""
    local manifest rel pkg log rc
    refresh_members
    for manifest in "$REPO_ROOT"/crates/*/Cargo.toml; do
        [ -f "$manifest" ] || continue
        rel="${manifest#"$REPO_ROOT"/}"
        rel="${rel%/Cargo.toml}"
        if is_member "$rel"; then continue; fi
        pkg="$(basename "$rel")"
        tested_list="${tested_list}${tested_list:+, }${pkg}"
        log="${TMPDIR}/gate-fallback-${kind}-${pkg}.log"
        echo "  [${kind}] ${rel} (not a root member; --manifest-path) ..."
        case "$kind" in
            fmt)    cargo fmt --manifest-path "$manifest" --check >"$log" 2>&1; rc=$? ;;
            test)   cargo test --offline -j "$JOBS" --manifest-path "$manifest" >"$log" 2>&1; rc=$? ;;
            clippy) cargo clippy --offline -j "$JOBS" --manifest-path "$manifest" --all-targets -- -D warnings >"$log" 2>&1; rc=$? ;;
            *)      echo "  internal error: bad fallback kind ${kind}" >&2; rc=1 ;;
        esac
        if [ "$rc" -ne 0 ] && is_membership_error "$log"; then
            # Pending-integration refusal: show only the one-line reason
            # (cargo fmt otherwise dumps its whole usage text per crate).
            local msg
            msg="$(grep -m1 -E "believes it's in a workspace|error inheriting|is not a member of|did not match any packages" "$log" | sed 's/.*error: //')"
            printf '  | (pending integration) %s\n' "${msg:-see ${log}}"
        else
            cat "$log"
        fi
        if [ "$rc" -eq 0 ]; then
            ran=$((ran + 1))
            ran_list="${ran_list}${ran_list:+, }${pkg}"
        elif is_membership_error "$log"; then
            skipped_list="${skipped_list}${skipped_list:+, }${pkg}"
        else
            failed_list="${failed_list}${failed_list:+, }${pkg}"
        fi
    done
    if [ -z "$tested_list" ]; then
        FB_STATUS="SKIP"; FB_DETAIL="no non-member crates"
    elif [ -n "$failed_list" ]; then
        FB_STATUS="FAIL"; FB_DETAIL="failed: ${failed_list}"
        [ -n "$skipped_list" ] && FB_DETAIL="${FB_DETAIL}; skipped (pending integration): ${skipped_list}"
    elif [ "$ran" -eq 0 ]; then
        FB_STATUS="SKIP"; FB_DETAIL="all non-members pending integration: ${skipped_list}"
    else
        FB_STATUS="PASS"; FB_DETAIL="passed: ${ran_list}"
        [ -n "$skipped_list" ] && FB_DETAIL="${FB_DETAIL}; skipped (pending integration): ${skipped_list}"
    fi
}

# ---- banner ----------------------------------------------------------------
refresh_members
MODE="default"
[ "$QUICK" -eq 1 ] && MODE="--quick"
[ "$RELEASE" -eq 1 ] && MODE="--release"
echo "=================================================================="
echo "${PROG}: mc189 gate -- mode=${MODE} jobs=${JOBS} TMPDIR=${TMPDIR}"
echo "repo: ${REPO_ROOT}"
echo "workspace members: $(printf '%s' "$MEMBERS" | tr '\n' ' ')"
echo "=================================================================="

# ---- stage: preflight -------------------------------------------------------
stage_begin "preflight"
S=$(date +%s)
PRE_OK=1; PRE_DETAIL=""
if [ ! -f "$REPO_ROOT/Cargo.toml" ]; then PRE_OK=0; PRE_DETAIL="root Cargo.toml missing"; fi
if ! command -v cargo >/dev/null 2>&1; then PRE_OK=0; PRE_DETAIL="${PRE_DETAIL:+${PRE_DETAIL}; }cargo not found in PATH"; fi
if [ "$PRE_OK" -eq 1 ]; then record preflight PASS "$S" "cargo $(cargo --version 2>/dev/null | awk '{print $2}')"; else record preflight FAIL "$S" "$PRE_DETAIL"; fi

# ---- stage: fmt (workspace) --------------------------------------------------
stage_begin "fmt"
S=$(date +%s)
cargo fmt --all --check; RC=$?
record fmt "$(status_of "$RC")" "$S" "cargo fmt --all --check"

# ---- stage: fmt-fallback ------------------------------------------------------
stage_begin "fmt-fallback"
S=$(date +%s)
run_fallback_stage fmt
record fmt-fallback "$FB_STATUS" "$S" "$FB_DETAIL"

# ---- stage: build (workspace) -------------------------------------------------
stage_begin "build"
S=$(date +%s)
cargo build --workspace --offline -j "$JOBS"; RC=$?
WORKSPACE_BUILD_RC=$RC
record build "$(status_of "$RC")" "$S" "cargo build --workspace --offline -j ${JOBS}"

# ---- stage: test (workspace) --------------------------------------------------
stage_begin "test"
S=$(date +%s)
cargo test --workspace --offline -j "$JOBS"; RC=$?
record test "$(status_of "$RC")" "$S" "cargo test --workspace --offline -j ${JOBS}"

# ---- stage: clippy (workspace) ------------------------------------------------
stage_begin "clippy"
S=$(date +%s)
cargo clippy --workspace --all-targets --offline -j "$JOBS" -- -D warnings; RC=$?
record clippy "$(status_of "$RC")" "$S" "cargo clippy --workspace --all-targets -- -D warnings"

# ---- stage: test-fallback ------------------------------------------------------
stage_begin "test-fallback"
S=$(date +%s)
run_fallback_stage test
record test-fallback "$FB_STATUS" "$S" "$FB_DETAIL"

# ---- stage: clippy-fallback ----------------------------------------------------
stage_begin "clippy-fallback"
S=$(date +%s)
run_fallback_stage clippy
record clippy-fallback "$FB_STATUS" "$S" "$FB_DETAIL"

# ---- stage: public-tree ---------------------------------------------------------
stage_begin "public-tree"
S=$(date +%s)
if [ ! -f "$REPO_ROOT/tools/check_public_tree.py" ]; then
    record public-tree SKIP "$S" "tools/check_public_tree.py not found (SKIP per spec, not a failure)"
elif ! command -v python3 >/dev/null 2>&1; then
    record public-tree SKIP "$S" "python3 not found"
elif ! command -v git >/dev/null 2>&1; then
    record public-tree SKIP "$S" "git not found (check needs git history)"
else
    python3 tools/check_public_tree.py --history; RC=$?
    record public-tree "$(status_of "$RC")" "$S" "python3 tools/check_public_tree.py --history"
fi

# ---- stages: smokes (skipped by --quick) ---------------------------------------
if [ "$QUICK" -eq 1 ]; then
    S=$(date +%s); record smoke-launcher SKIP "$S" "--quick: smokes skipped"
    S=$(date +%s); record smoke-game SKIP "$S" "--quick: smokes skipped"
else
    # smoke-launcher: CASCADE_LAUNCHER_SMOKE=1 fast-exit (timeout 20)
    stage_begin "smoke-launcher"
    S=$(date +%s)
    if ! command -v timeout >/dev/null 2>&1; then
        record smoke-launcher SKIP "$S" "timeout(1) not found; cannot bound smoke run"
    else
        ensure_binary cascade-launcher crates/cascade-launcher debug cascade-launcher; ERC=$?
        if [ "$ERC" -eq 2 ]; then
            record smoke-launcher SKIP "$S" "$BIN_REASON"
        elif [ "$ERC" -ne 0 ]; then
            record smoke-launcher FAIL "$S" "$BIN_REASON"
        else
            OUT="$(timeout "$SMOKE_TIMEOUT" env CASCADE_LAUNCHER_SMOKE=1 "$BIN_PATH" 2>&1)"; RC=$?
            printf '%s\n' "$OUT" | sed 's/^/  | /'
            if [ "$RC" -eq 124 ]; then
                record smoke-launcher FAIL "$S" "timed out after ${SMOKE_TIMEOUT}s"
            elif [ "$RC" -ne 0 ]; then
                record smoke-launcher FAIL "$S" "exit ${RC}"
            elif printf '%s' "$OUT" | grep -q 'cascade-launcher smoke ok'; then
                record smoke-launcher PASS "$S" "CASCADE_LAUNCHER_SMOKE=1 ${BIN_PATH#"$REPO_ROOT"/}"
            else
                record smoke-launcher FAIL "$S" "exit 0 but no 'cascade-launcher smoke ok' marker"
            fi
        fi
    fi

    # smoke-game: --help / --version exit codes (no window, no display)
    stage_begin "smoke-game"
    S=$(date +%s)
    if ! command -v timeout >/dev/null 2>&1; then
        record smoke-game SKIP "$S" "timeout(1) not found; cannot bound smoke run"
    else
        ensure_binary cascade crates/mc189-game debug mc189-game; ERC=$?
        if [ "$ERC" -eq 2 ]; then
            record smoke-game SKIP "$S" "$BIN_REASON"
        elif [ "$ERC" -ne 0 ]; then
            record smoke-game FAIL "$S" "$BIN_REASON"
        else
            GAME_OK=1; GAME_DETAIL=""
            OUT="$(timeout "$SMOKE_TIMEOUT" "$BIN_PATH" --help 2>&1)"; RC=$?
            printf '%s\n' "$OUT" | sed 's/^/  | /'
            if [ "$RC" -ne 0 ]; then GAME_OK=0; GAME_DETAIL="--help exit ${RC}";
            elif ! printf '%s' "$OUT" | grep -q 'Usage:'; then GAME_OK=0; GAME_DETAIL="--help exit 0 but no Usage text"; fi
            OUT="$(timeout "$SMOKE_TIMEOUT" "$BIN_PATH" --version 2>&1)"; RC=$?
            printf '%s\n' "$OUT" | sed 's/^/  | /'
            if [ "$RC" -ne 0 ]; then GAME_OK=0; GAME_DETAIL="${GAME_DETAIL:+${GAME_DETAIL}; }--version exit ${RC}";
            elif [ -z "$OUT" ]; then GAME_OK=0; GAME_DETAIL="${GAME_DETAIL:+${GAME_DETAIL}; }--version printed nothing"; fi
            if [ "$GAME_OK" -eq 1 ]; then
                record smoke-game PASS "$S" "--help/--version exit 0 (${BIN_PATH#"$REPO_ROOT"/})"
            else
                record smoke-game FAIL "$S" "$GAME_DETAIL"
            fi
        fi
    fi
fi

# ---- stage: release-game-help (--release only) ---------------------------------
if [ "$RELEASE" -eq 1 ]; then
    stage_begin "release-game-help"
    S=$(date +%s)
    if ! command -v timeout >/dev/null 2>&1; then
        record release-game-help SKIP "$S" "timeout(1) not found; cannot bound cascade --help"
    else
        refresh_members
        REL_OK=1; REL_DETAIL=""; REL_SKIP=""
        if is_member crates/mc189-game; then
            cargo build --release --offline -j "$JOBS" -p mc189-game; RC=$?
            if [ "$RC" -ne 0 ]; then REL_OK=0; REL_DETAIL="cargo build --release -p mc189-game exit ${RC}"; fi
        else
            ensure_binary cascade crates/mc189-game release mc189-game; ERC=$?
            if [ "$ERC" -eq 2 ]; then REL_SKIP="$BIN_REASON";
            elif [ "$ERC" -ne 0 ]; then REL_OK=0; REL_DETAIL="$BIN_REASON"; fi
        fi
        if [ -n "$REL_SKIP" ]; then
            record release-game-help SKIP "$S" "$REL_SKIP"
        elif [ "$REL_OK" -ne 1 ]; then
            record release-game-help FAIL "$S" "$REL_DETAIL"
        else
            BIN_PATH="$(locate_binary cascade release)"
            if [ -z "$BIN_PATH" ]; then
                record release-game-help FAIL "$S" "release cascade binary not found after successful build"
            else
                OUT="$(timeout "$SMOKE_TIMEOUT" "$BIN_PATH" --help 2>&1)"; RC=$?
                printf '%s\n' "$OUT" | sed 's/^/  | /'
                if [ "$RC" -ne 0 ]; then
                    record release-game-help FAIL "$S" "cascade --help exit ${RC}"
                elif printf '%s' "$OUT" | grep -q 'Usage:'; then
                    record release-game-help PASS "$S" "release build + cascade --help exit 0 (${BIN_PATH#"$REPO_ROOT"/})"
                else
                    record release-game-help FAIL "$S" "cascade --help exit 0 but no Usage text"
                fi
            fi
        fi
    fi
fi

# ---- summary ---------------------------------------------------------------------
TOTAL_SECS=$(( $(date +%s) - GATE_START ))
N_PASS=0; N_FAIL=0; N_SKIP=0
printf '\n==================================================================\n'
printf 'SUMMARY  (mode=%s jobs=%s total=%s)\n' "$MODE" "$JOBS" "$(fmt_dur "$TOTAL_SECS")"
printf '%-22s %-6s %8s  %s\n' "STAGE" "RESULT" "TIME" "DETAIL"
printf '%-22s %-6s %8s  %s\n' "----------------------" "------" "--------" "------"
if [ "${#STAGE_NAMES[@]}" -gt 0 ]; then
    for i in "${!STAGE_NAMES[@]}"; do
        printf '%-22s %-6s %8s  %s\n' "${STAGE_NAMES[$i]}" "${STAGE_STATUSES[$i]}" "$(fmt_dur "${STAGE_SECS[$i]}")" "${STAGE_DETAILS[$i]}"
        case "${STAGE_STATUSES[$i]}" in
            PASS) N_PASS=$((N_PASS + 1)) ;;
            FAIL) N_FAIL=$((N_FAIL + 1)) ;;
            *)    N_SKIP=$((N_SKIP + 1)) ;;
        esac
    done
fi
printf '%-22s %-6s %8s  %s\n' "----------------------" "------" "--------" "------"
printf 'passed=%s failed=%s skipped=%s\n' "$N_PASS" "$N_FAIL" "$N_SKIP"
printf '==================================================================\n'

if [ "$N_FAIL" -gt 0 ]; then
    echo "${PROG}: GATE FAIL (${N_FAIL} stage(s) failed; see above)"
    exit 1
fi
echo "${PROG}: GATE PASS"
exit 0
