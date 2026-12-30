# Formal verification of Wormhole Rust with Verus

**Draft for human review · Revision 1 · 30 December 2026**

| Item | Scope |
| --- | --- |
| Application | Wormhole Rust, shared library used by the desktop and CLI |
| Baseline | [`43eb66d`](https://github.com/soyrochus/wormhole/tree/43eb66d9cbc13692f5eb57341359ccbb6ff40401) |
| Related documents | [Rust port specification](port-to-rust-spec.md) · [Rust validation record](../rust/VALIDATION.md) · [Rust usage and builds](../rust/README.md) |
| Decision requested | Review the scope and cost of FV-01 through FV-06 and decide which checks to require for merges. |
| Implementation evidence | [Production proofs, checked boundaries, fixture results and open risks](../rust/verification/README.md) cover FV-01 through FV-06. Human acceptance remains open. |

## 1. What should a user be able to rely on?

Consider an Excel workbook where A1 and B1 both display `SRCYes` and share one string table entry. A2 contains `=IF(A1="SRCYes",1,0)`. A1 is protected. Of the two cells, only B1 should change to `DSTYes`. Editing the shared entry in place would also change A1. The workbook could still open successfully while A2 silently returned the wrong answer.

[`Package::save`](../rust/src/office/package.rs) already reopens the staged package and compares its member index and XML with the **edited** in-memory package. This detects a mismatch during saving. An incorrect change to the in-memory package could pass that check. The new specification compares the transformation with the **original** document and the authority to change each location.

**Target guarantee.** Given a validated interpretation of a supported input, every successful transformation applies the accepted replacement to each intended location, preserves the original value at every protected or skipped location, and preserves all bytes outside the authorised edits in each uncompressed part. Every exception, including shared-string metadata, must have an explicit rule.

This is a target for the completed set of proofs and boundary checks. Each proof covers a specific step. Claims must name the proved function, its preconditions and any remaining assumptions.

### Scope and exclusions

- Cover the production Rust path for Word (`.docx`), PowerPoint (`.pptx`) and Excel (`.xlsx`). Keep the existing desktop, CLI, library, provider protocol, output names and build defaults compatible.
- Keep the work under `rust/`, apart from this specification and a dedicated verification job. Leave the legacy application, its dependencies and release process untouched. Keep Verus out of ordinary installation, builds, tests and runtime requirements.
- Treat provider content as arbitrary input. An ID can bind text to a location. It cannot establish that the text is a faithful translation, that a provider used the correct language or that it did not swap the meanings of two correctly labelled answers.
- Exclude complete Office Open XML conformance, detection of every formula dependency, formula evaluation, visual fit and pagination. Keep independent Office application checks for these properties.
- Make no claim about exact ZIP archive bytes, compression, timestamps, external services, crash durability or filesystem behaviour under concurrent changes.

## 2. Connect the document to its in-memory representation

Use mathematical views of the values that the production functions actually consume. Proof-only state can retain the original snapshot, identities and edit permissions without copying whole Office files in a release build.

| View | Existing implementation | Required relation |
| --- | --- | --- |
| Original package `P₀` | [`Package`](../rust/src/office/package.rs) | Each distinct member name maps to one part and its original uncompressed byte sequence. Editable XML has a valid UTF-8 view. |
| Extraction plan `U` | [`Plan`, `Unit`, `Targets`](../rust/src/office/mod.rs) and [`Slot`](../rust/src/office/slot.rs) | Ordered logical units refer to physical targets in `P₀`. A slot identifies one specific part and an original byte interval. |
| Workbook | [`Guard`, `Shared`, `Cell`](../rust/src/office/sheets.rs) | Each cell has a physical identity, protection decision and value. Resolve a shared value through its table index before comparing cells. |
| Segments and batches | [`Segment`, `segment_text`, `batches`](../rust/src/segment.rs) | Each segment belongs to a unit and has an ordinal within it. Keep occurrence identity even when two texts are equal. |
| Accepted results | [Provider replies](../rust/src/providers/mod.rs) and [runner buffers](../rust/src/runner.rs) | Each requested occurrence has at most one final accepted result. A unit is complete only when all required occurrences succeed. |
| Edit plan `E` | [`Changes`, `Plan::insert`, `Plan::finish`](../rust/src/office/mod.rs) and [`apply`](../rust/src/office/render.rs) | Each edit has an original part, interval, replacement bytes and justification derived from the validated plan. |
| Output `P₁` | [Staged package and reopen check](../rust/src/office/package.rs) | The reopened package must represent the result of the accepted edit plan. |

A paragraph may have several styled runs. A logical Excel unit may represent many cells. A shared string may have both editable and protected references. Keep these distinctions in the model. A count of logical units cannot establish that the correct physical locations changed.

### Success and failure contracts

The following is mathematical notation. `value(P, x)` resolves a logical value through the document structure. `expected(x)` is the accepted text for that specific cell or run after ordered reassembly and run decoding.

```text
For each successful transformation
    member_names(P₁) = member_names(P₀)
    for every part p
        bytes(P₁, p) = splice(bytes(P₀, p), E[p])
    for every protected or skipped location x
        value(P₁, x) = value(P₀, x)
    for every accepted target x
        value(P₁, x) = expected(x)
    translated_units + skipped_units = length(U)
```

Every eligible unit must end in exactly one of two disjoint states, translated or skipped. Derive these states from successful insertions and recorded failures so the count equality cannot pass merely by defining one count as a subtraction.

Establish edit authority independently of the generated edits. A permitted target must come from the original extraction and protection decisions, never from a provider-supplied offset or from inspecting which bytes changed. The relation between parsed XML and these views must be either proved, checked at runtime or recorded as a dependency of the claim.

Valid inputs with complete, admissible replies must produce the specified result when the pure transformation runs to completion with sufficient resources. An implementation that always rejects, silently skips everything or returns the original document fails this contract. A rejected unit contributes no partial edits. An invalid global plan or aborted job must never be passed to publication. I/O failures remain subject to the separate checks in section 5.

## 3. First milestone · prove the production batch planner

Start at the grouping loop in [`batches`](../rust/src/segment.rs). It serves all three formats and can be isolated without modelling XML, regular expressions, networking or the GUI.

### FV-01 · Ordered, lossless grouping

**Proposed interface.** Extract the greedy grouping logic into a small production function operating on an ordered sequence of segment descriptors. Each descriptor refers to the original segment index, its Unicode scalar count and whether the source unit is atomic. Return consecutive half-open index ranges, or use an equivalent representation that exposes the same facts. Keep the public `batches` signature and wire IDs unchanged.

**Input contract.** Let `S` be the ordered segment sequence and `B = max(1, requested_budget)`. Each segment has positive length measured by Rust `chars().count()`. Only a multi-run atomic unit may exceed `B`. The existing default is 2,000 characters, including the markup in tagged units. The adapter must establish these facts by construction or validation. Invalid descriptors must be rejected before grouping. Proving that segmentation supplies these inputs is FV-03.

**Required postconditions**

1. Empty input yields no batches. Nonempty valid input yields at least one batch.
2. Each returned range satisfies `0 ≤ start < end ≤ length(S)`. The first starts at zero, adjacent boundaries coincide and the last ends at `length(S)`.
3. Flattening the slices yields the exact original sequence of occurrences. No segment is lost, duplicated, reordered or reassigned.
4. Each batch fits `B`, except for one oversized atomic segment that must occupy its own batch.
5. The grouping is greedy. Adding the first segment of the next batch would exceed the limit. An exact fit stays together.
6. All indexing and arithmetic are safe for the represented input. Use mathematical integers in the specification and prove the executable `usize` operations safe, including when `B = usize::MAX`. The loop terminates.

**Proof strategy.** At cursor `i` the completed ranges followed by the open range partition precisely the prefix `S[0..i]`. Track its open weight and the already established boundaries. Advance the cursor or close a nonempty batch with a decreasing termination measure. Compare against remaining capacity only after accounting for the oversized singleton case. Verify that the production caller consumes the returned ranges in order, or describe that adapter as an outstanding boundary.

| Requested budget | Segment weights in order | Expected batches by original index |
| ---: | --- | --- |
| 0 | empty | none |
| 0 | 1, 1 | `[0,1) [1,2)` |
| 5 | 2, 3, 1 | `[0,2) [2,3)` |
| 5 | 2, 6 atomic, 3 | `[0,1) [1,2) [2,3)` |
| 5 | 6 ordinary | Reject at the descriptor boundary or split upstream |
| `usize::MAX` | `usize::MAX - 1`, 2 | `[0,1) [1,2)` in a descriptor-only test |

**Pilot exit criterion.** The same executable grouping code must be called by ordinary Rust builds and checked by Verus. Compare the resulting segment IDs, text, order and batch boundaries against the baseline. A deliberate local change such as permitting a one-character overflow or omitting the final batch must break verification. Revert the mutation and retain the evidence. A proof of an independent reference implementation alone does not pass. Until the input adapter and range consumption are covered, describe the result only as a proof about grouping valid descriptors.

## 4. Remaining proof obligations

Each obligation below needs separate evidence. A proof about a validated plan starts after that validation. It does not establish that the parser discovered all relevant content.

### FV-02 · Plan validity and ownership

- Check part existence, ownership by the original snapshot, ordered bounds and UTF-8 boundaries before slicing. A numerically valid interval must also denote the expected XML node or attribute in the intended part. Keep byte offsets separate from character counts.
- Require unique unit IDs and unique run IDs within a unit. Deduplicate physical targets reached through linked headers, merged cells or notes references. Preserve distinct paragraphs containing identical text. Repeated extraction of the same supported content in the same order must produce the same IDs.
- Every editable location belongs to exactly one logical unit. Represent shared-string references explicitly. Reject conflicting ownership or ambiguous targets before the first provider call. Establish the plan properties through checked constructors or validation at the public boundary.
- Keep counts for eligible locations, protected locations and logical units separate. Unknown coverage stays unknown. Never infer complete coverage of unexamined parts from a successful run.

### FV-03 · Segmentation and reassembly

For each nonempty input unit, the pieces form a contiguous partition of its original text, including whitespace, punctuation and line endings. Split only on character boundaries. Preserve the existing sentence, clause and word preferences. Keep multi-run units as one segment even when oversized. Empty ordinary text produces no pieces.

Model each segment key as `(unit_id, ordinal)`. Prove unique keys, consecutive ordinals starting at zero, correct unit indices and unambiguous encoding as `<unit_id>#seg<ordinal>`. Validate coverage of any candidate spans supplied by the regex library. For each processed unit, prove that concatenating its segments in increasing ordinal order restores its source text. Keep linguistic boundary quality outside the proof.

### FV-04 · Result association and atomic updates

- In the built-in adapters, check IDs against the current request before discarding multiplicity in a map. Reject duplicate or unknown IDs and malformed entries. A missing ID may be recovered by retry. If unresolved, skip its entire unit. Never use reply position to select the destination.
- A library provider already returning a map cannot reveal prior duplicate keys. State that limitation and check the keys visible at this boundary. Only an unresolved occurrence may acquire a result on retry. Once accepted, its contribution is fixed. Discard failed attempts without appending partial text twice.
- With all IDs present, arbitrary permutations of the reply must yield identical assignments. Assemble segments in original ordinal order. Keep skipped units unchanged even when their other segments belong to successful batches.
- For Word and PowerPoint, [`unpack`](../rust/src/office/mod.rs) must accept exactly the expected run IDs once each. Reordered valid IDs map to their original slots. Reject missing, extra or duplicate tags, nested markup or stray non-whitespace content before committing any change. Treat single-run replies as literal text. Exercise hyperlinks, grouped shapes, notes and linked headers through the [paragraph handlers](../rust/src/office/paragraphs.rs).
- Preserve current policy and reporting. A successful identity translation counts as translated even when it emits no edit. An abandoned unit counts once as skipped regardless of attempts. A job with no eligible text makes no translation request.

### FV-05 · Authorised XML edits and preservation of untouched bytes

For each part, sort the accepted edits by their original offsets. Each replacement `[a,b)` must satisfy `0 ≤ a < b ≤ original_length`. Allow zero-width insertion only at an approved boundary, such as the append point in a shared-string table. Coalesce or reject ambiguous insertions at the same offset. Adjacent intervals are valid. Overlap, reversed bounds, stale offsets, invalid character boundaries or an edit to a missing part must reject the plan before any unsafe slice or publication.

Define `splice` independently of the writer. For original bytes `X` and sorted edits `(aᵢ, bᵢ, rᵢ)`, concatenate the original gaps and replacements in sequence.

```text
splice(X, E) = copy_from(X, 0, E)
copy_from(X, pos, []) = X[pos..len(X)]
copy_from(X, pos, [(a,b,r)] ++ rest) =
    X[pos..a] ++ r ++ copy_from(X, b, rest)
```

Prove that every untouched gap occurs unchanged and in order, even when replacement lengths differ. Compare corresponding slices, since later offsets may shift. Validate the final length with checked arithmetic.

An interval proof alone would allow an entire element to be replaced with arbitrary XML. Therefore also constrain the replacement payload.

- Text edits encode valid XML text and may adjust only the relevant `xml:space` behaviour for whitespace preservation. Keep tag names, other attributes, formatting, hyperlinks and relationships intact.
- Restrict raw XML generation in the [renderer](../rust/src/office/render.rs) to explicitly validated internal operations such as adding escaped shared-string entries and updating their count. A provider must never supply raw markup for these operations.
- Preserve all unedited parts, including styles, relationships, charts and embedded media, by uncompressed content. Keep independent package comparison until the parser, renderer and ZIP boundary have sufficient evidence for this claim.

### FV-06 · Excel shared-string isolation

Build the protection set across all worksheets, including hidden ones, before grouping labels. Treat the results of [`inspect_rules`](../rust/src/office/sheets.rs) as an input to the isolation proof. Test the rule detector independently. A later sheet can protect a cell in an earlier sheet.

1. For every modelled shared-string reference, the original and final indices are in bounds. Preserve the original value and reference of protected cells. Keep rich-text runs, formula text and validation definitions unchanged.
2. Updating an entry in place is permitted only when **every** reference to that entry is authorised for the same final value. If reference coverage is uncertain, preserve the original entry and redirect only known eligible cells, or reject the operation.
3. When references have different permissions, reuse or append a suitable translated entry and update only the authorised references. Preserve existing index identities. Prove that fresh indices are valid and integer conversions cannot overflow. The number of cell references stays fixed when references are redirected. Track newly appended entries separately and check the emitted count metadata.
4. Inline strings obey the same logical value rules. An accepted value beginning with `=` remains text. Reject overlong translations before editing any cell in the unit, using the existing 32,767 UTF-16 code-unit bound.

**Regression witness.** In [`book.xlsx`](../rust/tests/fixtures/book.xlsx), substitute `SRCYes` with `DSTYes`. A1 must still resolve to `SRCYes`, B1 to `DSTYes`, and A2 must retain its original formula. Repeat with the protected reference encountered last, a skipped unit and multiple cells on different sheets. Recalculation yielding `1` is an independent spreadsheet-application check. It cannot be inferred solely from unchanged formula text.

## 5. Boundaries and independent checks

| Boundary | Evidence required in addition to proofs |
| --- | --- |
| ZIP and XML readers, relationship traversal | Exercise malformed packages, duplicate members, unsupported parts, sparse worksheets and incorrect references. Independently compare extracted locations against fixture expectations. |
| Provider and XML decoding | Keep invalid replies, unknown or repeated IDs, cancelled requests, escaped characters and malformed run markup in the [HTTP](../rust/tests/http.rs) and [policy](../rust/tests/policy.rs) tests. |
| Real package output | Use [Office integration tests](../rust/tests/office.rs) and an independent reader. Compare original and output member contents with an explicit allowlist. For changed parts, validate the exact intended edits within each permitted file. |
| Publication and cancellation | Stage, reopen and validate before publication. Test cancellation before commit, save failures, existing outputs and source aliases. Preserve the source and prior destination on failure before commit. No provider retry may be triggered by a save error. |
| Application behaviour | Open representative results in Office applications. Check pagination, slide overflow and workbook recalculation. Keep these observations separate from proof results. |

Use the [synthetic fixtures](../rust/tests/fixtures/) and generated inputs. Extend tests with empty plans, identical text at different locations, combining marks, emoji, long unbroken words, reversed responses, UTF-8 offsets inside a character, touching and overlapping edits, and shared references with different permissions. Use deterministic substitutions as well as echo. No real documents, credentials, live provider calls or paid tests are needed.

## 6. Implementation and review process

### Production code and trust

Keep the executable core on the shared Rust path. Put proof-only support, the toolchain manifest, reproducible verification command and evidence index under a proposed `rust/verification/` directory. Keep public types stable where practical. The implementation may use private checked representations and adapters for unsupported library operations. Keep UI, network and filesystem dependencies outside the proof target.

For each FV identifier, distinguish **open**, **proved under listed assumptions**, **runtime checked** and **tested only**. Split a claim when its components have different evidence. Record the executable symbol, mathematical contract, verified preconditions, runtime checks, trusted dependencies and residual risk. Record whether each precondition is proved by its caller or enforced at the boundary. An unverified caller must never be able to bypass required validation. Reviewers must check that release and verification builds select the same executable logic.

Pin a compatible Verus release, its Rust toolchain, `vstd` and solver, using the [Verus installation guide](https://github.com/verus-lang/verus/blob/main/INSTALL.md). Record the exact versions and target architecture in the first evidence report. Document assumptions about standard-library operations and any differences from the application toolchain. Consult [Verus guarantees](https://verus-lang.github.io/verus/guide/verus-guarantees.html) when describing proof coverage.

Use [Verus no-cheating mode](https://verus-lang.github.io/verus/guide/tcb.html) and audit the trusted surface. Disallow proof holes, circular assumptions, unchecked termination claims and unreviewed [external function specifications](https://verus-lang.github.io/verus/guide/calling-unverified-from-verified.html). Any necessary trusted adapter needs an explicit contract, rationale, caller checks and reviewer approval. Never assume the preservation property being proved.

### Milestones and acceptance

| Stage | Deliverable | Exit evidence |
| --- | --- | --- |
| Pilot | FV-01 on the production grouping function | Reproducible proof, mutation caught, compatibility tests and a review of cost versus benefit |
| Data model and routing | FV-02 through FV-04 | Checked plan boundaries, segmentation and ID proofs, complete and incomplete reply tests |
| Document preservation | FV-05 | Checked edit authority, splice proof, invalid-range tests and independent comparisons for all three formats |
| Spreadsheet isolation | FV-06 | Shared-reference proof and workbook regression evidence, including independent recalculation |
| Ongoing assurance | Reviewed proof coverage and CI enforcement | A clean checkout reproduces all accepted obligations and ordinary builds still work without Verus |

Introduce a separate Linux verification job during the pilot. Run it on changes to the verified sources, adapters, proof files, manifests, lockfile, toolchain or verification workflow. Keep the existing [Rust workflow](../.github/workflows/rust.yml) and its ordinary platform checks. After review, require the proof job for changes affecting accepted obligations.

The proof job must fail on errors, timeouts, missing expected targets, zero verified functions, disabled verification or unexpected additions to the trusted surface. Disallow partial-function filters in acceptance runs. Archive the commit, tool versions, invocation, checked targets, proof summary, elapsed time and assumption inventory. A green test run alone cannot mark an obligation proved.

Run ordinary regression checks from the repository root without installing Verus.

```sh
cargo test --manifest-path rust/Cargo.toml --locked
cargo test --manifest-path rust/Cargo.toml --locked --no-default-features
```

### Human review record

Before expanding the pilot, report implementation and proof effort, verification time, changes to production code, runtime or memory regressions and what remains trusted. Compare against the same inputs and build settings in the [validation record](../rust/VALIDATION.md). Narrow or defer a proof if its assumptions effectively restate the result or if the production code would become harder to maintain than the risk warrants.

| Decision | Proposed position | Reviewer, date and evidence |
| --- | --- | --- |
| Start FV-01 | Verify the grouping loop shared by all formats first. | Open |
| Accept the pilot | Require a non-vacuous proof of production behaviour and a measured maintenance cost. | Open |
| Expand coverage | Review FV-02 through FV-06 individually. Keep the spreadsheet protection policy subject to the port specification's review decisions. | Open |
| Enforce in CI | Require reproducible proof results for the reviewed scope. Publish only claims supported by those results. | Open |
