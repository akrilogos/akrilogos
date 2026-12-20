# Automated Verification

Automated verification runs for each candidate change. Generation tools, editors, and CI use the same input description, diagnostics, and verification results. A result can serve as evidence for accepting a change only if its source digest matches the candidate.

## Verification Workflow

1. Pin the candidate source snapshot, locked dependencies, toolchain version, and build and test targets. Specify the behaviors the change must preserve and the new behaviors expected.
2. Check canonical formatting and core static rules. After name resolution, use the dependency graph to determine the scope of semantic checks, builds, and tests. When dependency information is missing, run the full set of potentially affected checks.
3. Run the affected conformance cases, behavior tests, and builds. Run the relevant compatibility and boundary checks when public interfaces, layouts, or the published ABI change. For changes to code generation or default optimization settings, run corresponding optimization equivalence and performance regression cases. Record passing, failing, and blocked statuses separately for tests and builds.
4. Failed results include diagnostics with identifiable locations, failing cases, and replayable inputs. Each revision creates a new snapshot and reruns the applicable checks. A fixed verification configuration and behavior assertions define acceptance. If the acceptance assertions themselves change, the verification record must include the assertion diff and corresponding expected behavior for review.
5. Publish the verification record after all required checks pass. Include source and dependency digests, the verification configuration and its digest, the toolchain version, targets, checks run and their individual statuses, test inputs or random seeds, and artifact digests. When a required step is blocked, report it with enough information to replay the blocked result.

Canonical formatting checks use a lexer and formatter for the same syntax version. The formatter normalizes only whitespace, line breaks, and indentation and preserves the relative order of tokens and comments. Acceptance checks verify that formatting is idempotent and that syntax trees before and after formatting are equivalent.

## Diagnostic Contract

Tools emit versioned structured diagnostics. Each diagnostic includes a persistent rule ID, severity, a human-readable message, and a primary span. Spans use workspace-relative paths and half-open byte ranges `[start, end)` in the current UTF-8 file. Related spans can indicate a declaration, the first move, or where a borrow started. The report envelope records the diagnostic contract version and source snapshot digest so tools can locate the current file. Diagnostics are sorted by path, start offset, end offset, and rule ID. Message wording may change.

For a single file, `check --json` reports the SHA-256 digest of the file contents. When multiple files are loaded, the digest binds the root file path and the relative paths and contents of all loaded files.

Pass `ak check --target <triple>` when checking for a different target. JSON reports for non-host targets include the selected `target` and the checker `usize_bits`, so tools can distinguish target-dependent diagnostics for identical source bytes. The source digest continues to identify the source snapshot.

Fix edits are an optional field. Each edit is tied to the file digest, the replacement span, and the replacement text. Tools may mark a fix as verified only after applying it to a copy of the same snapshot and rechecking it. At a minimum, verification must eliminate the target diagnostic without introducing new static errors. Behavioral acceptance still depends on the tests applicable to the change. [Verification workflow](#verification-workflow)

The following JSON shows a diagnostic for an assignment during a borrow. The example spans are byte positions in the current snapshot.

```json
{
  "schema_version": 1,
  "source_digest": "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
  "diagnostics": [
    {
      "rule_id": "B002",
      "severity": "error",
      "message": "Cannot overwrite n while a shared borrow is active",
      "primary": {"path": "src/main.ak", "start": 120, "end": 121},
      "related": [
        {"path": "src/main.ak", "start": 80, "end": 96, "message": "The shared borrow starts here"}
      ]
    }
  ]
}
```

The initial version reserves the following rule IDs. Each one identifies an acceptance and rejection boundary for conformance cases.

| ID | Rule | Acceptance case | Rejection case |
| --- | --- | --- | --- |
| `S001` | Source code conforms to the core lexical rules and EBNF | Terminating a return statement with a semicolon | Omitting the semicolon after a return value |
| `N001` | Names resolve unambiguously and are visible | Referring to a declared local binding | Referring to a binding outside its visible scope |
| `T001` | Types, literal ranges, generic arguments, and write permissions match their declarations | Initializing a `u32` with `1u32` | Initializing a `u32` with `1u8` |
| `T002` | Compile-time arguments and expansion stay within their declared contracts and limits | Passing `16usize` to `comptime n: usize` | Passing a runtime binding to a `comptime` parameter or exceeding the expansion or specialization limit |
| `T003` | Control flow follows return and jump rules | Explicit returns on all paths that can exit a `unit` function | Falling through the end of a function or using `break` outside a loop |
| `T004` | Each `match` variant belongs to the enum being matched and appears exactly once, with a payload binding that matches its definition | Handling both `Byte(value)` and `Eof` | Omitting `Eof`, duplicating an arm, or omitting a payload binding |
| `T005` | Task declarations and operations follow the suspension and frame layout rules | Awaiting a scalar future inside an async function | Constructing a task outside `start_task` or polling a coroutine with `poll` |
| `T006` | A named task is advanced or cancelled on every ordinary scope exit | Polling, resuming, awaiting or cancelling a bound task on each path, or discarding it with `let _` | Returning on a path that neither advances nor cancels a named task |
| `C001` | A native executable has a valid entry point | `fn main() -> unit` or `fn main() -> u32` | Missing `main` or using a signature that violates the entry point contract |
| `C002` | Imports use supported C signatures, symbols, and targets | Importing a C function returning `u32` in a Linux x86-64 or arm64 build | Using a mutable `u16` reference parameter in a C declaration, using a C import on WebAssembly, declaring the same C symbol twice, or using the reserved `ak_task_runtime_` prefix |
| `C003` | Calls to C declarations require an explicit unsafe expression | Calling a C declaration inside `unsafe { … }` with the correct effects | Calling a C declaration directly with only the `foreign` effect |
| `P001` | Target-specific operations are available only on supported targets | Building a portable core function for the selected target | Reaching a Linux system-call operation while targeting WebAssembly |
| `O001` | An owned value can be moved out only once, and its binding must be readable | Moving an owned value out of a parameter and returning it | Moving from the same binding twice or copying an owned value |
| `O002` | An owned binding holds no old resource when written | Explicitly filling a `var` after moving out its old value | Overwriting a `var` that still holds a resource |
| `O003` | Resource obligations are discharged before leaving scope | Moving a resource out of scope or explicitly consuming it | Leaving scope with a live resource |
| `O004` | Resource states agree at control flow joins | Both branches retaining the same ownership state | Only one branch moving a resource out of a binding that remains in scope |
| `B001` | Lifetimes and reference origins have explicit justification | Returning a reference from the shared parameter named in `from(value)` | Returning a reference from a parameter with the same lifetime that is absent from `from` |
| `B002` | Active borrow permissions are compatible, and after moving an exclusive reference, only its current binding can be used | Overwriting the original value after the last use of the borrow | Overwriting the original value while a shared borrow is active |
| `E001` | A function's external effects fit within its explicit upper bound | Declaring `effects(release)` and explicitly releasing a resource | Calling a release operation from an effect-free function |
| `E002` | External operations access resources through validly granted permissions | Passing a file capability granted at entry to a file operation | Constructing a file capability from an integer or directly accessing mutable global state |

When a syntax or name error leaves later checks without required information, suppress derivative diagnostics from the same root cause. Errors that independently apply to the same span each use their own rule ID.

## Snapshot and Replay

`ak snapshot` uses the package discovered from the current directory. `ak snapshot --manifest-path path/to/Ak.toml` selects a package explicitly. Both forms write version 1 JSON with the root source path, a map of loaded project sources, a map of module load errors, the target triple, checker `usize_bits`, and the expected `ak check --json` report. `ak snapshot path/to/file.ak` writes the same format with a single source file in the `sources` map. Pass `--target <triple>` to capture another target. Paths are relative to the package root or working directory. Save the JSON outside the package if you intend to remove the original sources before replay.

`ak replay case.json` resolves project modules from the captured inputs in memory and uses the replaying compiler's bundled standard library. Use the same compiler version to reproduce a report across machines. Replay exits with status 0 when the report matches, including when the recorded check rejected the program. It prints the new JSON report and exits with status 1 on a mismatch. Invalid snapshots exit with status 2. Replay accepts snapshot version 1.

## Conformance Cases and Replayable Acceptance

Conformance cases record rule IDs, source code, target configuration, and expected results. Rejection cases specify the primary diagnostic and its span. Acceptance cases require static checks to pass. Cases involving runtime behavior also supply observable inputs and assertions. Syntax cases additionally verify parse trees and canonical formatting. Incremental cases make a minimal change and verify which tasks are actually recomputed and whether incremental and full results agree. ABI cases retain the release baseline and callers built against it for the same target.

## Locality and Optimization Verification

- **Interface substitution.** Keep the caller's source and direct dependency interfaces fixed while replacing a dependency with a contract-compliant implementation. The caller's static acceptance criteria and diagnostics should agree. Repeat the check after removing the dependency's internal source from the caller's check inputs.
- **Interface changes.** Independently expand the upper bound on external effects, change the origin of a returned reference, and change capability permissions. Assert that public fingerprints change and dependency edges trigger the correct rechecks. Include caller cases rejected because of the contract changes.
- **State isolation.** Replay interleaved calls with two independent instances and check that only authorized targets change. Use rejection cases for hidden global state, missing capabilities, unauthorized access through borrows, and undeclared downstream effects.
- **Optimization equivalence.** Compare regular and release builds of the same program with fixed inputs. Compare return values, observable state, failure paths, resource handoffs, and explicit effect events. Use replayable test providers for external inputs such as clocks and I/O. Cases for erasing static constraints also examine core paths without implicit runtime checks and verify that the generated IR contains no runtime operations solely for tracking ownership, lifetimes, or effects. [Runtime performance acceptance](prototype-roadmap.md#runtime-performance-acceptance)

Language rule changes should update the specification, diagnostics, and cases together. For each release, replay conformance cases, keep dependencies locked, and check reproducibility for canonical IR, object files, and final binaries. [Builds and caching](build-and-cache.md#reproducible-builds)

## Native sanitizer replay

On Linux x86-64 with a Clang installation that provides the sanitizer runtimes, replay the generated-code checks from the repository root.

```sh
AK_TEST_SANITIZERS=address,undefined cargo test --locked --test byte_views
AK_TEST_SANITIZERS=address,undefined cargo test --locked --test cli task_driver_replays_allocation_failure_and_timer_wakes
AK_TEST_SANITIZERS=address,undefined cargo test --locked --test stdlib checks_owned_and_scoped_native_thread_transfers
AK_TEST_SANITIZERS=address,undefined cargo test --locked --test stdlib generated_scoped_thread_retries_after_native_create_failure
AK_TEST_SANITIZERS=thread cargo test --locked --test stdlib checks_owned_and_scoped_native_thread_transfers
AK_TEST_SANITIZERS=thread cargo test --locked --test stdlib generated_scoped_thread_retries_after_native_create_failure
```

Each replay builds and runs at `-O0` and `-O2`. The harness marks emitted LLVM functions for AddressSanitizer or ThreadSanitizer and compiles the C adapters with the matching sanitizer. UBSan checks C adapter operations. LLVM IR is already lowered, so C frontend UBSan checks for language operations in generated functions require separate lowering assertions. The Linux CI job also runs the native thread fault-injection harness under both sanitizer configurations.

The byte view fault test fails one reallocation and checks that the retry receives the original allocation, preserves the initialized prefix, and releases the final allocation once. The task provider checks which frames were started, the identity and order of deallocations, and cleanup when allocation of the second child fails. The scoped-thread test injects `pthread_create` failure, checks that both caller slots still hold their original values, then retries and checks both callback results after join.
