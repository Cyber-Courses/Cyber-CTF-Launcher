#!/usr/bin/env bash
# Runs the desktop end-to-end (tests/e2e/desktop/runner/run.sh, its options as given) on an app
# built with coverage instrumentation, then writes the Rust lines it ran as LCOV to <lcov>: what
# only the real app runs (its startup, windows, menus) counted beside the unit tests' coverage
# (the gate merges both, scripts/release/coverage-merge.ts).
#
#   scripts/release/e2e-coverage.sh <lcov> --group shell
#
# The app writes its counters as it runs (LLVM's continuous mode, `%c`): the runner ends each app
# with SIGKILL, which would otherwise lose them. The opt-in integration tests are left out of the
# report, as the release check leaves them out (RUST_COV_IGNORE there).
# Knobs: E2E_COVERAGE_TARGET_DIR, the instrumented build's target folder (default
# src-tauri/target/e2e-coverage).
# Exit status: run.sh's, or the report's when run.sh passed.
set -uo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
cd "$ROOT" || exit 2
out=${1:?usage: e2e-coverage.sh <lcov> [run.sh options]}
shift
manifest=src-tauri/Cargo.toml

# A target folder of the instrumented build's own: cargo doesn't see the instrumentation (it goes
# through cargo-llvm-cov's rustc wrapper), so in the usual folder it would reuse a plain build.
export CARGO_TARGET_DIR="${E2E_COVERAGE_TARGET_DIR:-$ROOT/src-tauri/target/e2e-coverage}"
eval "$(cargo llvm-cov show-env --export-prefix --manifest-path "$manifest")" || exit 2
# Continuous mode: the counters live in the profile file, written as the code runs.
export LLVM_PROFILE_FILE="${LLVM_PROFILE_FILE%.profraw}-%c.profraw"
# Linux needs the counters relocatable at run time for it; macOS needs their section page-aligned
# in the binary ("Counters section not page-aligned" otherwise), which clang asks of the linker
# itself and rustc doesn't.
flags=$__CARGO_LLVM_COV_RUSTC_WRAPPER_RUSTFLAGS
case "$(uname -s)" in
  Linux) flags="$flags"$'\037'"-Cllvm-args=-runtime-counter-relocation" ;;
  Darwin) flags="$flags"$'\037'"-Clink-arg=-Wl,-sectalign,__DATA,__llvm_prf_cnts,0x4000"$'\037'"-Clink-arg=-Wl,-sectalign,__DATA,__llvm_prf_data,0x4000"$'\037'"-Clink-arg=-Wl,-sectalign,__DATA,__llvm_prf_bits,0x4000" ;;
esac
export __CARGO_LLVM_COV_RUSTC_WRAPPER_RUSTFLAGS="$flags"
cargo llvm-cov clean --workspace --manifest-path "$manifest" || exit 2

tests/e2e/desktop/runner/run.sh "$@"
ran=$?

eval "$(grep '^RUST_COV_IGNORE=' scripts/release/release-check.sh)"
cargo llvm-cov report --manifest-path "$manifest" --ignore-filename-regex "$RUST_COV_IGNORE" --lcov --output-path "$out" || exit 2
cargo llvm-cov report --manifest-path "$manifest" --ignore-filename-regex "$RUST_COV_IGNORE" --summary-only | tail -1
exit "$ran"
