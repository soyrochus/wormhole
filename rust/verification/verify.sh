#!/usr/bin/env bash
# Verify both complete harnesses and require all negative controls to fail.
set -euo pipefail
export LC_ALL=C
if (( $# != 0 )); then echo 'This check accepts no verification filters.' >&2; exit 2; fi
archive=${VERUS_ARCHIVE:-}
if [[ -n $archive ]]; then archive=$(realpath "$archive"); fi
cd "$(dirname "$0")/.."
pins=verification/toolchain.json
planner=src/segment/planner.rs
version=$(jq -er .verus "$pins")
toolchain=$(jq -er .rust "$pins")
rustup run "$toolchain" rustc --version
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
if [[ -z $archive ]]; then
    archive="$work/verus.zip"
    curl -fsSL --retry 3 --max-time 180 -o "$archive" \
        "https://github.com/verus-lang/verus/releases/download/release/$version/verus-$version-x86-linux.zip"
fi
echo "$(jq -er .sha256 "$pins")  $archive" | sha256sum --check
unzip -q "$archive" -d "$work"
tools="$work/verus-x86-linux"
echo "$(jq -er .vstd_vir_sha256 "$pins")  $tools/vstd.vir" | sha256sum --check
[[ $("$tools/z3" --version) == "Z3 version $(jq -er .z3 "$pins") - 64 bit" ]]

# --no-cheating permits explicit trust declarations. The project uses none.
roots=(verification/fv01.rs verification/document.rs)
cores=("$planner" src/office/{ownership,isolation,splice}.rs src/segment/pieces.rs src/routing.rs)
if grep -nE '\b(trusted|assume[a-z_]*|admit|external[a-z_]*|axiom|unsafe|include|exec_allows_no_decreases_clause|decreases_by|uninterp|proof_from_false|assume_specification)\b' "${roots[@]}" "${cores[@]}"; then
    echo 'Unexpected trusted surface.' >&2
    exit 1
fi
for core in "${cores[@]}"; do
    root=verification/document.rs
    if [[ $core == "$planner" ]]; then root=verification/fv01.rs; fi
    grep -Fxq "#[path = \"../$core\"]" "$root"
done
grep -Fxq 'mod planner;' src/segment.rs
grep -Fq 'planner::plan(&descriptors, limit)' src/segment.rs
grep -Fq 'try_batches(plan.units(), opts.batch_guidance)' src/runner.rs
grep -Fq 'ownership::disjoint(' src/office/mod.rs
grep -Fq 'pieces::index(' src/segment.rs
grep -Fq 'pieces::encode(' src/segment.rs
grep -Fq 'routing::align(' src/association.rs
for symbol in settle assemble tally; do grep -Fq "routing::$symbol(" src/runner.rs; done
grep -Fq 'splice::write(' src/office/render.rs
grep -Fq 'isolation::project(base,' src/office/sheets.rs

mkdir -p target/verification
out=$(mktemp -d "$PWD/target/verification/wormhole.XXXXXXXX")
echo "Evidence: $out"
cp "$pins" verification/README.md "$out/"
sources=("${roots[@]}" src/*.rs src/{office,segment,providers}/*.rs tests/*.rs tests/support/*.rs
    tests/fixtures/* "$pins" verification/verify.sh Cargo.toml Cargo.lock ../.github/workflows/verus.yml)
sha256sum "${sources[@]}" >"$out/sources.sha256"
flags=(--edition 2024 --crate-type lib --no-cheating --output-json --time)
{
    git rev-parse HEAD
    git status --porcelain --untracked-files=all -- "${sources[@]}"
    rustup run "$toolchain" rustc --version
    "$tools/z3" --version
    for root in "${roots[@]}"; do printf 'verus %s %s\n' "$root" "${flags[*]}"; done
    echo 'Project trust exemptions: none. Assumptions: verification/README.md'
} >"$out/run.txt"

verify() {
    env -i HOME="$HOME" PATH="$PATH" RUSTUP_HOME="$(rustup show home)" \
        RUSTUP_TOOLCHAIN="$toolchain" VERUS_Z3_PATH="$tools/z3" \
        timeout 90 "$tools/verus" "$1" "${flags[@]}" >"$out/$2.json" 2>"$out/$2.log"
}

for root in "${roots[@]}"; do
    crate=$(basename "$root" .rs)
    verify "$root" "$crate" || { cat "$out/$crate.log" >&2; exit 1; }
    jq -e --arg crate "$crate" --slurpfile pins "$pins" '
        $pins[0].proofs[$crate] as $expected |
        .verus.version == $pins[0].verus and .verus.commit == $pins[0].commit and
        ([."func-details" | keys[] | select(startswith($crate + "::"))] == $expected.targets) and
        (."verification-results" |
            .success and ."is-verifying-entire-crate" and .verified > 0 and
            .verified == $expected.verified and
            .errors == 0 and ."encountered-error" == false and ."encountered-vir-error" == false)
    ' "$out/$crate.json" >/dev/null
    jq --arg crate "$crate" '{ $crate, results: ."verification-results", elapsed_ms: ."times-ms".total}' "$out/$crate.json"
done

# One fault per disposable copy. Require actual proof failures, not compile
# errors, crashes, empty reports or timeouts.
mkdir -p "$work/src/segment" "$work/src/office" "$work/verification"
for file in "${roots[@]}" "${cores[@]}"; do cp "$file" "$work/$file"; done
mutation() {
    local name=$1 source=$2 change=$3 expected=$4 status=0 root=verification/document.rs
    if [[ $source == "$planner" ]]; then root=verification/fv01.rs; fi
    sed "$change" "$source" >"$work/$source"
    diff -u "$source" "$work/$source" >"$out/$name.diff" || [[ $? == 1 ]]
    test -s "$out/$name.diff"
    verify "$work/$root" "$name" || status=$?
    cp "$source" "$work/$source"
    [[ $status == 1 ]]
    jq -e '."verification-results" | .success == false and .errors > 0
        and ."is-verifying-entire-crate" and ."encountered-vir-error" == false' "$out/$name.json" >/dev/null
    grep -Fq "error: $expected" "$out/$name.log" || { cat "$out/$name.log" >&2; exit 1; }
    echo "Rejected $name ($expected)" | tee -a "$out/run.txt"
}
invariant='invariant not satisfied at end of loop body'
post='postcondition not satisfied'
mutation split-exact-fit "$planner" 's/input\[end\].weight <= limit - used/input[end].weight < limit - used/' "$post"
mutation drop-last "$planner" 's/ranges.push((start, end));/if end < input.len() { ranges.push((start, end)); }/' "$invariant"
mutation unchecked-sum "$planner" 's/input\[end\].weight <= limit - used/used + input[end].weight <= limit/' 'possible arithmetic underflow/overflow'
mutation overlap src/office/ownership.rs 's/a < end || a >= b/a >= b/' "$invariant"
mutation repeated-ordinal src/segment/pieces.rs 's/ordinal: i,/ordinal: 0,/' "$invariant"
mutation wrong-destination src/routing.rs 's/slots\[j\] = Some(i)/slots[j] = Some(j)/' "$invariant"
mutation lost-retry src/routing.rs 's/None => retry,/None => None,/' "$post"
mutation missing-tail src/office/splice.rs 's/copy(\&mut out, src, pos, src.len());/copy(\&mut out, src, pos, pos);/' "$post"
mutation protected-redirect src/office/isolation.rs 's/if r.protected || offset/if offset/' "$invariant"
sha256sum --check --quiet "$out/sources.sha256"
echo 'FV-01 through FV-06 passed' | tee -a "$out/run.txt"
