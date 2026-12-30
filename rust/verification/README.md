# Wormhole Rust verification · FV-01 through FV-06

The two Verus harnesses import the production Rust modules compiled into the CLI and desktop. **Verus reported 41 verified checks and zero errors** across those harnesses. The guarantees apply to specific operations on the supplied data. Reading an arbitrary Office package, deciding what to protect and producing the right final XML still depend on the adapters below.

[Specification](../../specs/formal-verification-spec.md) · [Current evidence](document-results.json) · [Toolchain pins and targets](toolchain.json) · [Workflow](../../.github/workflows/verus.yml) · [Pilot record](pilot-results.json)

## Reproduce the checks

On x86-64 Linux use Rustup, Git, Bash, jq, curl, unzip, GNU coreutils, sed, grep and diff. Run these commands from the repository root.

```sh
rustup toolchain install "$(jq -r .rust rust/verification/toolchain.json)" --profile minimal
./rust/verification/verify.sh
cargo test --manifest-path rust/Cargo.toml --locked
cargo test --manifest-path rust/Cargo.toml --locked --no-default-features
```

[verify.sh](verify.sh) downloads the [pinned Verus archive](https://github.com/verus-lang/verus/releases/tag/release/0.2026.11.29.f823b28) and verifies its SHA-256 digest and the bundled vstd digest. Set `VERUS_ARCHIVE` to a previously downloaded ZIP for offline use. The normal Cargo builds have no Verus dependency. The tests use synthetic documents and local mock providers. Leave the paid test ignored.

Expect 10 verified checks for [fv01.rs](fv01.rs), 31 for [document.rs](document.rs), zero errors and nine rejected mutations. These counts include loop and recursion checks and differ from the number of named declarations. The script records the commit, working tree state, source digests, pinned versions, invocation, Verus JSON, diagnostics and mutation diffs in a new directory under `rust/target/verification/`. Each mutation must fail with its expected proof diagnostic. A successful mutation, compiler error, timeout, partial run or altered target list fails the check.

For an independent check, install LibreOffice Writer, Impress and Calc, unzip and Poppler's pdftotext. This opt-in test uses temporary LibreOffice profiles. It runs separately in the verification workflow.

```sh
WORMHOLE_OFFICE_CHECK=1 cargo test --manifest-path rust/Cargo.toml --locked --no-default-features --test office fv05_exact_output_bytes_and_fv06_recalculation
```

## Claims and boundaries

Each public function in the proof harnesses validates its input or defines its result for every input in the model. The adapter column lists the additional facts required to interpret the result as a property of a document. The proofs rely on sufficient resources for allocation.

| ID | Proved under the listed assumptions | Runtime checks and assumptions |
| --- | --- | --- |
| FV-01 | [`planner::plan`](../src/segment/planner.rs) accepts exactly positive weights that fit the effective budget or are atomic. Contiguous greedy ranges cover every occurrence once. Only an atomic singleton may exceed the budget. The generic `lossless` lemma reconstructs any payload sequence. | [`try_batches` and `materialize`](../src/segment.rs) count scalar values, classify multi-run units, check ranges and consume payloads in order. The 18-character compatibility fixture checks exact IDs, units, text and boundaries for all three formats. |
| FV-02 | [`ownership::disjoint`](../src/office/ownership.rs) accepts precisely nonempty, ordered intervals within a part, with valid owners and every earlier end at or before each later start. | [`Slot`](../src/office/slot.rs) captures node ID, role, source allocation and UTF-8 byte interval during extraction. [`Plan::validate`](../src/office/mod.rs) checks the package identity, role, part, boundaries, unit IDs, run IDs and location totals, then checks sorted claims before provider calls. Discovery and deduplication by the [paragraph](../src/office/paragraphs.rs) and [worksheet](../src/office/sheets.rs) readers remain tested. |
| FV-03 | [`pieces::index`, `distinct` and `encode`](../src/segment/pieces.rs) check full byte coverage, positive weights, budget and atomicity. Keys have the supplied unit and consecutive ordinals. Concatenating the indexed slices restores the original bytes. The encoding is exactly the unit, `#seg` and canonical decimal digits. The injectivity lemma rules out collisions for different units or ordinals. | The regex adapter chooses sentence, clause and word boundaries. It checks every chunk against a UTF-8 slice and measures it with `chars().count()`. Enumeration provides the unit index. Validated unit IDs are unique and exclude `#`. The encoder checks even the output of the decimal formatter. Linguistic quality is outside the proof. |
| FV-04 | [`routing::align`](../src/routing.rs) accepts exactly distinct reply indices in range and gives a two-way inverse. `independent` proves that permuting equal ID/value pairs preserves assignments. `settle` keeps an accepted value fixed. `assemble` succeeds exactly for complete units and concatenates ordinal buffers in order. `tally` counts both states independently and proves their sum. | [`associate`](../src/association.rs) maps actual IDs to dense positions. [Built-in providers](../src/providers/mod.rs) validate entries before collecting a map. A library map can hide earlier duplicates. [The runner](../src/runner.rs) checks visible keys, retries only unresolved IDs and appends once in request order. [`unpack` and `Plan::insert`](../src/office/mod.rs) reject invalid markup or incomplete run sets before accepting a whole unit. Identity counts as accepted. A skipped unit generates no edits. |
| FV-05 | [`splice::write`](../src/office/splice.rs) checks bounds, ordering, overlap, equal starts and arithmetic. Its result equals the mathematical concatenation of every unchanged original gap, replacement and final suffix. The prefix bound proves success for valid inputs whose output length fits. | Only accepted units supply targets to `Plan::finish`. The [renderer](../src/office/render.rs) resolves each original node again, escapes text, limits attribute changes to `xml:space`, checks UTF-8 boundaries and final length, and derives the only insertion point from the original string table. No raw-markup edit API remains. [Package saving](../src/office/package.rs) checks snapshot identity, stages, reopens and compares XML and member identities before publication. |
| FV-06 | [`isolation::project` and `resolves`](../src/office/isolation.rs) preserve reference count and every protected or unassigned index. Accepted offsets select the exact appended value in the concatenated table. Both original and resulting indices are in bounds, and the total fits a 32-bit count. | [Worksheet extraction](../src/office/sheets.rs) builds protection decisions across sheets first. The proof takes these decisions and the assignment of accepted text to appended slots as inputs. Original entries are immutable. Repeated new values share an appended entry. The renderer checks appended values, unchanged `count` and updated `uniqueCount` when present. The 32,767 UTF-16 limit is checked before accepting a unit. |

### Trust and remaining work

- **Runtime checked.** The private constructors, immutable unit list and consuming edit plan bind writes to the original snapshot. The source address is used only for identity while the package owns its XML. A separate package token prevents cross-package reuse. The reader also checks the central directory for duplicate ZIP names before relying on the library index.
- **Tested only.** XML parsing, relationship traversal, supported-node discovery, formula and validation-rule detection, map and iterator wiring, escaping, ZIP copying and staged publication depend on Rust and its libraries. The preservation claim for actual files is supported by fixture comparisons. An omitted or misclassified target could satisfy the interval proof. No proof covers provider meaning, layout or arbitrary spreadsheet recalculation.
- **Open for human review.** Review the protection policy, cost of extra buffers and append-only table growth, plus the production-to-proof wiring. Review native Office rendering separately. The dedicated workflow can archive results. Making it a required merge check is a repository decision.

The checks use Verus `0.2026.11.29.f823b28`, its bundled `vstd` from the same commit, Z3 `4.16.0` and Rust `1.100.0-x86_64-unknown-linux-gnu`. The [manifest](toolchain.json) binds the release archive and the `vstd.vir` file by digest. Ordinary application checks used Rust `1.100.1`. The proof assumes the relevant compiler and standard library semantics agree across these builds. Recheck pins and compatibility when updating the toolchain.

We rely on Rust, the Verus verifier and macros, Z3, and the library specifications for slice access, vectors and mathematical sequences. Resource exhaustion is outside the guarantee. Only the proof harnesses enable `proc_macro_hygiene` for loop annotations. Review that `verus_keep_ghost` enables only imports, specifications and proofs in the verified modules. There are no project-supplied axioms, trusted functions or unchecked termination exemptions.

The script uses [`--no-cheating`](https://verus-lang.github.io/verus/guide/tcb.html), a fixed whole-crate invocation in a clean environment, a 90-second limit per run, checks for trust exemptions and production wiring, the expected local symbol list and the pinned verification count. The source checks are review aids. Human review must still check changes to imports, conditional compilation, executable logic, contracts and the verification script itself. See [Verus guarantees](https://verus-lang.github.io/verus/guide/verus-guarantees.html).

## Local evidence for the expanded scope

Verus rejected the original three FV-01 faults and six additional mutations. These allowed overlapping targets, repeated an ordinal, selected the wrong reply position, discarded a retry, omitted the final byte gap or redirected a protected reference. See the [machine-readable results](document-results.json) for exact versions, checked sources and diagnostics.

The desktop-enabled suite passed 47 tests and the CLI-only suite passed 46. Both skipped the paid check. Formatting, strict Clippy for both feature sets and a desktop release build passed. [Unit tests](../src/office/tests.rs) and [segmentation tests](../src/segment/tests.rs) exercise invalid targets, repeated IDs, UTF-8, numeric limits, reversed runs and variable-size edits. [Policy tests](../tests/policy.rs) and [HTTP tests](../tests/http.rs) cover partial replies, retries, unknown IDs, cancellation and malformed entries.

[Office tests](../tests/office.rs) compare uncompressed members against explicit allowlists and expected bytes for every edited fixture part. Independently, unzip read the edited members and LibreOffice 26.2.7.3 exported the Word and PowerPoint results with the expected translated text. Calc exported A1 as `SRCYes`, B1 as `DSTYes` and A2 as `1`. The source has no cached answer. Separate tests cover a protected last reference across two sheets, a hidden-sheet rule affecting an earlier sheet, skipped cells, literal leading equals signs and the UTF-16 limit.

### Measured cost

Both binaries used the desktop release profile, offline echo, and the [validation workload sizes](../VALIDATION.md#performance-sample). Each pair gives **FV-01 / FV-01 through FV-06**. One warm-up preceded five timed fresh processes per case in alternating order. Times include file I/O. Peak memory is the largest maximum RSS reported by GNU time. The large presentation used synthetic media with padding to reach 72.4 MB. Every pair had identical uncompressed members and request counts.

| Synthetic input | Calls | Median job ms | Peak RSS KiB |
| --- | ---: | ---: | ---: |
| Word, 1,000 paragraphs | 21 | 19.57 / 19.64 | 13,668 / 14,328 |
| PowerPoint, 50 slides | 21 | 12.50 / 12.71 | 9,120 / 9,444 |
| PowerPoint, 200 slides | 84 | 100.06 / 100.52 | 13,416 / 13,428 |
| Excel, 1,000 labels | 21 | 6.84 / 7.13 | 8,748 / 9,360 |
| Excel, 100,000 inline cells | 3 | 218.11 / 230.17 | 82,108 / 79,596 |
| Excel, 100,000 shared references | 3 | 160.43 / 176.53 | 56,476 / 62,940 |

The five new verified modules total 697 lines including contracts and proofs. The largest measured increase was 16.10 ms and 6,464 KiB on the shared-string workbook. Checking roles during extraction avoids a second parse of unchanged worksheet XML. Sorting claims adds work per editable part. Retaining individual replies, modelling all shared references and rendering patches require additional storage. Echo leaves content unchanged, so these numbers omit rewrite costs and live provider latency.

The following pilot record describes the earlier commit baseline and the FV-01 working tree only.

## Pilot evidence · 30 December 2026

### Planner contract

Let `B = max(1, requested)`. A descriptor's position identifies an occurrence. Its weight is a `usize` and it has an atomic flag. The public entry to the proof, `planner::plan`, has no caller precondition about the descriptor values.

| Symbol | Contract checked by Verus |
| --- | --- |
| `valid_input` | Returns true exactly when every weight is positive and every weight over the effective budget is atomic. |
| `batch_end` | Given validated input and an in-bounds start, returns a strictly greater end within the slice. The group fits or is one oversized atomic item. If another item exists, adding it would exceed the budget. |
| `plan` | Rejects invalid input before grouping. On valid input returns a partition of the complete sequence, empty exactly for empty input. Each range starts at the preceding end, beginning at zero. |
| `lossless<A>` | Concatenating the slices of a partition recovers exactly the corresponding prefix of any equally long payload sequence. The planner instantiates the result with position IDs so equal texts remain distinct. |

The weight specification sums with mathematical integers. The production loop checks `used <= limit` before subtracting and tests the next weight against the remaining capacity before adding. This proves safe arithmetic even for `usize::MAX`. The loop invariants relate the running weight to the mathematical sum and the completed ranges to the consumed prefix. Each loop has a decreasing count of remaining elements. The inductive proof removes the last range, applies the result to the prefix and appends the last slice.


The [machine-readable record](pilot-results.json) identifies the working tree by source hashes against baseline `43eb66d`. Verus reported **10 verified, 0 errors** for the complete harness in **685 ms** on Linux, excluding download, extraction and mutations. The verifier's count includes checks for loops and recursion. It differs from the list of named declarations in the JSON.

| Fault injected into a temporary copy | Diagnostic required |
| --- | --- |
| Reject the next item when it exactly fits | Greediness postcondition failed |
| Omit the final group | Prefix partition invariant failed |
| Compare `used + next` before checking capacity | Arithmetic overflow possible |

The script requires a proof error and its expected diagnostic for each faulty copy. A compilation failure, a timeout or a successful proof of a mutation fails the check. The original source hashes are checked again at the end.

[Planner tests](../src/segment/tests.rs) cover the specification examples, zero weights, adjacent oversized items, integer limits and malformed consumption ranges. [Office tests](../tests/office.rs) compare the actual provider requests for all three formats with [the baseline](../tests/fixtures/fv01-batches.json). The baseline records each batch's wire IDs, original text and logical unit indices at an 18-character budget. A separate Unicode example splits a unit across requests and checks the exact fit of a combining sequence. Formatting and Clippy passed. The desktop-enabled suite passed 34 tests and the CLI-only suite passed 33. Both skipped the paid test.

### Cost and review

The pilot extracted a 94-line annotated planner and an 85-line specification and proof harness. The proof uses a separate validation pass, a loop growing one batch and a loop extending the partition. Keeping the partition inductive lets the losslessness lemma follow the same prefix structure. Future changes to the greedy rule must update the contract, relevant invariants, examples and negative controls together.

The adapter adds linear temporary descriptor and range storage and moves segments once into their final groups. It releases the descriptors before collecting payloads. The table compares the pre-change release binary with the new release on the same machine using the [validation workloads](../VALIDATION.md#performance-sample). Each pair gives **before / after**. Commands used `-t es -p echo --non-interactive -f -v`. One warm-up preceded five timed runs per case with alternating execution order.

| Input | Calls each | Median job ms | Median segmentation ms | Peak RSS KiB |
| --- | ---: | ---: | ---: | ---: |
| Word, 1,000 paragraphs | 21 | 18.95 / 19.26 | 0.43 / 0.41 | 13,732 / 14,052 |
| PowerPoint, 50 slides | 21 | 12.59 / 12.83 | 0.65 / 0.65 | 9,180 / 9,380 |
| PowerPoint, 200 slides with media | 84 | 98.29 / 96.10 | 1.99 / 1.86 | 13,420 / 13,632 |
| Excel, 1,000 labels | 21 | 6.94 / 6.75 | 0.54 / 0.52 | 8,808 / 8,916 |
| Excel, 100,000 inline cells | 3 | 220.96 / 219.34 | 0.20 / 0.17 | 82,068 / 82,196 |
| Excel, 100,000 shared-string cells | 3 | 167.09 / 170.86 | 0.18 / 0.17 | 69,248 / 69,340 |

All six pairs had identical member names and uncompressed bytes. Peak RSS increased by 92–320 KiB in these runs. Whole-job times moved in both directions. The largest slowdown was 3.77 ms on the shared-string workbook. These observations include startup and file handling. They do not predict live provider latency or memory use for much larger numbers of distinct segments.

**Review recommendation.** Retain the planner proof and review the unchecked adapters before widening the claim. The proof catches unsafe addition and lost or premature boundaries. Its main maintenance costs are the additional intermediate vectors, proof annotations and pinned toolchain. The expanded evidence above records subsequent work.
