#!/usr/bin/env python3
import hashlib
import json
import os
from pathlib import Path
import subprocess

WORKSPACE = Path(os.environ["BIP_TOOLS_WORKSPACE"])
REPO = WORKSPACE / "mnemocode"
OUT = WORKSPACE / "tmp/mnemocode-aud-016"
EVIDENCE = OUT / "evidence"
REPORTS = OUT / "reports"
COMMIT = "3d6a9c6091b1847e86a0c96489fda8a547377533"
SHORT = "3d6a9c6"
DATE = "2026-12-07"
SNAPSHOT = json.loads((EVIDENCE / "snapshot.json").read_text())
PROCEDURE = json.loads((EVIDENCE / "procedure-hashes.json").read_text())


def record(label):
    return json.loads((EVIDENCE / f"{label}.command.json").read_text())


def finding(id, title, severity, status, blocking, affected, evidence, reproduction, expected, observed, impact, fix, verification, fix_commit=None, tags=None):
    return {
        "id": id,
        "category": id.split("-")[2].rstrip("0123456789"),
        "kind": "finding",
        "title": title,
        "severity": severity,
        "status": status,
        "releaseBlocking": blocking,
        "releaseBlockingReason": "A mandatory release acceptance check failed on the reviewed commit." if blocking else None,
        "affected": affected,
        "evidence": evidence,
        "reproduction": reproduction,
        "expected": expected,
        "observed": observed,
        "impact": impact,
        "recommendedFix": fix,
        "requiredVerification": verification,
        "fixCommit": fix_commit,
        "afterFixReview": None,
        "tags": tags or [],
    }


findings = [
    finding(
        "AUD-016-BLD001",
        "The candidate's serde_json pin fails two RustSec advisories and the mandatory audit gate",
        "medium",
        "fixed",
        True,
        ["Cargo.toml:119", "Cargo.lock:1191-1200", ".github/workflows/audit.yml:35-41", ".github/workflows/release.yml:46-53"],
        "Local rustsec-main log SHA-256 8866d3d99e9f13e2bca84b96a59d2927909ccc7b6355a1c8c07822106209e68a; exact-commit RustSec run 47912336526; local ci-rustsec-failed log SHA-256 a7f3e8dd26e6d7f14deca7cef3af8fc72eaafab5c4bd7abbe225e7307c4c54a6.",
        "Run `cargo audit --no-fetch --deny warnings` on the reviewed Cargo.lock, or read exact-commit run 47912336526. Both report RUSTSEC-2026-0649 and RUSTSEC-2026-0650 for serde_json 1.0.156; exit 1.",
        "The candidate uses versions free of known applicable advisories and its mandatory RustSec workflow passes before the canonical release build.",
        "Two vulnerabilities are reported; the exact workflow's fuzz-lock step is skipped after the root failure. The ordinary CI fast gate passes only because its local RustSec step reports no database and does not run.",
        "This is a demonstrated mandatory build/release-gate failure. The crate is used by tests and xtask rather than shown to be exploitable in the shipped CLI; no secret compromise is inferred.",
        "Move the root manifest and lockfile to serde_json 1.0.157 and audit every active lockfile. Review the advisories' affected parsing paths rather than treating a version bump as proof of a runtime exploit.",
        "Exact corrected commit passes root and fuzz RustSec checks, the fast gate and the release's pre-canonical audit. Preserve the failed original run.",
        "18dcfe4d782de20f24852213e1591c16462bd18a",
        ["supply-chain", "release-blocker"],
    ),
    finding(
        "AUD-013-SEC006",
        "More library word-index working copies are freed without wiping in a host without the zeroing allocator",
        "low",
        "open",
        False,
        ["crates/mnemocode/src/modes/seedshift.rs:108-114", "crates/mnemocode/src/modes/seedshift.rs:298-305", "crates/mnemocode/src/modes.rs:303-314", "crates/mnemocode/src/backup/re_encoding.rs:213-225", "crates/mnemocode/src/recovery/date_search/candidates.rs:360-374", "crates/mnemocode/src/sskr/split.rs:222-230"],
        "Source review at 3d6a9c6; variant of the earlier working-copy finding. The earlier allocator scan is not accepted as proof (AUD-015-BLD004).",
        "Call the public backup encode/read paths in a native library host that does not register ZeroingAllocator. Each listed path collects secret indexes into an ordinary Vec<usize>, which is dropped without Zeroizing or an explicit zeroize.",
        "Secret working copies are wiped where they end even without a host-wide allocator, as CORE-24 and the changelog's library guarantee require.",
        "Six additional ordinary Vec<usize> construction sites remain outside protected owners. CLI and WASM register the zeroing allocator; a native library host need not.",
        "Freed heap blocks can retain word indexes until reuse. Disclosure additionally needs access to that memory through a dump, swap or another defect; no direct disclosure was demonstrated.",
        "Build these indexes in SecretVec or Zeroizing storage at allocation, avoiding growth copies. Add a sound initialized-range wipe regression rather than reusing the uncredited whole-allocation scan.",
        "A defined-read probe detects an intentionally unwiped public marker and proves each listed production path frees no marked initialized range, with and without the zeroing allocator.",
        tags=["secrets", "library", "reopened-variant"],
    ),
    finding(
        "AUD-013-SEC005",
        "A trailing-period Win32 alias bypasses the missing-Startup-folder guard",
        "low",
        "open",
        False,
        ["crates/mnemocode-cli/src/os/windows.rs:211-235", "crates/mnemocode-cli/src/os/relay/host.rs:311-343", "SECURITY.md:40"],
        "Source review at 3d6a9c6 and Microsoft's path-format contract: https://learn.microsoft.com/en-us/dotnet/standard/io/file-path-formats . Existing positive/refusal tests pass but contain no trailing-period case.",
        "With the ordinary Startup directory initially absent, ask the guard about the normal DOS path `...\\Start Menu\\Programs\\Startup.\\notes.pdf`. real_location appends the nonexistent `Startup.` suffix unchanged, so the comparison misses `Startup`. This is a predicate-level source reproduction; no native end-to-end file placement was performed.",
        "Every normal path that resolves into either Startup folder is refused before creation and filling, including aliases of a folder not yet created.",
        "The source predicate admits the alias. Microsoft documents removal of a segment's single trailing period during normalization of non-verbatim Windows paths. No verbatim `\\?\\` path is claimed to normalize this way. A later guard call after a directory has been created can instead canonicalize and refuse it; the report does not establish an atomic create-and-fill sequence.",
        "The guard's accepted path set is broader than its contract and needs correction. A document reaching a next-logon viewer is not demonstrated: private_file does not create missing parents, and later reservation may refuse the alias after recursive folder creation. No code execution or completed placement is claimed.",
        "Normalize every non-verbatim component using Win32's actual name rules before comparison, or reject trailing periods/spaces in normal path components. Preserve the separate verbatim-path behavior.",
        "Native GNU and MSVC tests cover existing and missing Startup, case, `..`, trailing period and trailing space aliases, and prove the actual created path cannot land in Startup.",
        tags=["windows", "relay", "startup", "reopened-variant"],
    ),
    finding(
        "AUD-013-SEC001",
        "Private-screen exit clears the abort marker before the leave sequence is written",
        "low",
        "open",
        False,
        ["crates/mnemocode-cli/src/terminal/private.rs:376-385", "crates/mnemocode-cli/src/os/signals.rs:122-143", "Cargo.toml:122-127"],
        "Source review at 3d6a9c6; variant of the earlier abort-cleanup finding.",
        "With a secret visible, deliver SIGABRT or trigger the release panic/abort path immediately after `mark_private_screen(..., false)` and before `error_raw(LEAVE_ALTERNATE_SCREEN)`. The abort handler sees no marked stream and writes no leave sequence.",
        "The private screen is cleared and left on every abort path up to the point where the terminal itself has completed the transition.",
        "The marker is cleared before the fallible/external write that performs the transition. A signal in that interval leaves the alternate screen and its visible content behind for a directly started Unix command.",
        "A narrow timing window can leave a secret displayed after process termination. Menu, macOS session-leader and Windows parent cleanup can cover some configurations; no universal bypass is claimed.",
        "Keep the marker set until the leave write has completed, with ordering that remains correct if the write is interrupted. Review entry ordering separately.",
        "A deterministic PTY/fault test aborts at each marker/write transition and checks the final terminal buffer on Linux and macOS; retain the existing abort and signal regressions.",
        tags=["terminal", "signals", "reopened-variant"],
    ),
    finding(
        "AUD-016-SEC001",
        "Failure to install the ending-signal handlers is ignored",
        "low",
        "open",
        False,
        ["crates/mnemocode-cli/src/lib.rs:222-233", "crates/mnemocode-cli/src/os/signals.rs:332-368", "crates/mnemocode-cli/src/os/signals.rs:445-465"],
        "Source review at 3d6a9c6; the previous audit listed the ignored result as an observation, and the current failure path is concrete.",
        "Use a launcher policy or fault injection that refuses the initial sigaction, or Windows SetConsoleCtrlHandler, then start a secret command and deliver the corresponding ending signal while its private screen is active.",
        "A required cleanup handler that cannot be installed and read back stops the command before secret input, consistently with RUST-11.",
        "main discards the boolean returned by os::handle_signals on both platform families. On Unix the implementation also discards SIGABRT's separate install_with result before computing the Boolean. Default signal termination can then bypass ordinary private-screen, terminal and staging cleanup.",
        "This is fail-open setup with residual screen/files on abnormal termination, not an isolation bypass or direct secret read.",
        "Conjoin SIGABRT installation/read-back with the INT/QUIT/TERM/HUP results, and check the combined result at startup before any secret. Apply the same refusal to SetConsoleCtrlHandler on Windows. Preserve the worker's intentional parent-owned handler path.",
        "Fault injection separately refuses SIGABRT, each ending handler and the Windows console handler; each case stops before any secret. Native signal tests confirm normal cleanup still runs.",
        tags=["signals", "cleanup"],
    ),
    finding(
        "AUD-016-SEC002",
        "The WASM memory probe omits FoundBackups.shares",
        "low",
        "open",
        False,
        ["crates/mnemocode-wasm/src/files.rs:401-419", "crates/mnemocode-wasm/src/probe/embroidery.rs:75-93", "docs/audits/TARGETS.md:17"],
        "Source review of every binding entry and probe at 3d6a9c6; exact CI's 804-return/179-secret scan passed but does not call this entry.",
        "Trace `FoundBackups.shares(at)` from its secret UR result to the probe. The file probe calls only found.text(0); no probe calls found.shares on a set with a nonempty secret share result.",
        "Every secret-returning binding entry is exercised by the memory scan, as TARGETS.md and B-WIPE state.",
        "One public secret entry is absent from the scan, and no export-to-probe inventory check detects the omission.",
        "A residual-secret regression in this method could pass the gate. No actual leak in the method is established.",
        "Add a found share set to the probe and call shares(at), checking the returned public fixture and scanning after its return. Add an explicit secret-entry inventory assertion.",
        "The exact WASM probe reports a nonzero result for the added entry and a positive control finds an intentionally retained public marker; the full wasm verify passes.",
        tags=["wasm", "memory-scan"],
    ),
    finding(
        "AUD-016-FUN001",
        "MNC2 Unicode places use different separators from the ordinary Unicode reader",
        "low",
        "open",
        False,
        ["crates/mnemocode/src/forms.rs:184-214", "crates/mnemocode/src/forms.rs:303-315", "crates/mnemocode/src/forms.rs:478-504", "crates/mnemocode/src/text/codes.rs:14-47"],
        "Local public probe log SHA-256 d5ab4667fce0aec53b6f1dfd1fe14c8b32b68d5eb2dae8c96511e68798381119; source review.",
        "Call `Form::Unicode.read(\"7684,5728\")` and `Form::Unicode.places(\"7684,5728\")`; then compare U+0085 in the same two entries.",
        "The places reader splits as the form's other readers do, using the shared ECMAScript-space/comma/semicolon rules while retaining its whole-code `?` behavior.",
        "The ordinary reader accepts the comma form and rejects U+0085; places rejects the comma form and accepts U+0085. The probe records all four outcomes.",
        "Equivalent text can be accepted as an ordinary MNC1 backup but refused for the MNC2 repair path, or split differently by two public entries. No wrong phrase was produced in the probe.",
        "Use the shared code tokenizer/hex-unit reader with an explicit whole-code-mark mode instead of the separate character loop. Add comma, semicolon, U+0085 and joined-code parity vectors.",
        "A public regression asserts read/places separator parity and the documented `?` semantics; native and WASM vector suites pass.",
        tags=["unicode", "mnc2", "parser"],
    ),
    finding(
        "AUD-016-API001",
        "places_within divides by zero after a zero-valued candidate unit",
        "low",
        "open",
        False,
        ["crates/mnemocode/src/sskr/repair.rs:101-114"],
        "Local public probe log SHA-256 d5ab4667fce0aec53b6f1dfd1fe14c8b32b68d5eb2dae8c96511e68798381119.",
        "Call the public `places_within(&[(0, 0), (1, 1)], 10)` under catch_unwind. The first unit makes product zero; the second evaluates `limit / product` and panics with division by zero.",
        "A public helper returns the units that fit the stated limit, or a typed refusal at its boundary; its rustdoc does not declare zero counts or panics as a contract.",
        "The probe confirms a division-by-zero panic at repair.rs:107. Existing text recovery filters this case, so the confirmed surface is the public API.",
        "A library caller gets an unwind or abort instead of an empty selection/refusal. No secret exposure follows.",
        "Handle a zero count before division and define whether it contributes no choices or is refused. Keep overflow-safe product logic.",
        "Unit tests cover zero, zero limit, one, the exact limit, over-limit and multiple zero units; fuzz the helper's arithmetic.",
        tags=["public-api", "panic"],
    ),
    finding(
        "AUD-016-API002",
        "variants indexes an empty places slice instead of returning PlacesRefused",
        "low",
        "open",
        False,
        ["crates/mnemocode/src/recovery/shares/repair.rs:137-165", "crates/mnemocode/src/recovery/shares.rs:56-80", "crates/mnemocode/src/sskr/export.rs:50-88"],
        "Local public probe using the repository's public SSKR vector; log SHA-256 d5ab4667fce0aec53b6f1dfd1fe14c8b32b68d5eb2dae8c96511e68798381119.",
        "Restore the two public test shares into a PhrasesFound with that set, then call `variants(&found, &[], None)` under catch_unwind.",
        "The Result-returning public operation refuses fewer places than shares with ShareFlowError::Places, as the existing error variant and ShareExport contract provide.",
        "The probe confirms an out-of-bounds panic at repair.rs:159 (`len is 0`, `index is 0`) before ShareExport::of can validate the places.",
        "A public caller can be terminated instead of receiving its documented refusal. Internal callers pass consistent arrays.",
        "Validate places length and zero values before deriving variants, reusing ShareExport's one validation rule. Add the public-boundary regression.",
        "Empty, short, exact and zero-containing place lists are tested against every variant set; the expected typed error is returned without a panic.",
        tags=["public-api", "panic", "sskr"],
    ),
    finding(
        "AUD-016-BLD002",
        "Binary SSKR readers and public joint recovery lack direct fuzz coverage",
        "low",
        "open",
        False,
        ["crates/mnemocode/src/sskr/share.rs:205-260", "crates/mnemocode/src/sskr/restore.rs:572-604", "fuzz/fuzz_targets/text.rs:48-125", "fuzz/fuzz_targets/repair.rs:13-39", "fuzz/Cargo.toml:16-70"],
        "Call-graph review of all seven fuzz targets at 3d6a9c6. No target calls Share::of_transport, Share::of_payload, ShareSet::combine, JointAssessor or RestoreFlow with arbitrary input.",
        "Inspect the fuzz targets' call graph. The text target discards non-UTF-8 and reaches textual share parsing; the repair target covers MNC repair words, not binary SSKR or joint recovery.",
        "Every parser/decoder and public recovery entry that accepts untrusted input has a cargo-fuzz target, as RUST-18 requires.",
        "Direct binary transport/payload readers and public combine/joint flows are absent. A textual CRC/checksum rejection can prevent arbitrary bytes from reaching lower layers.",
        "Panic, overflow and boundary defects in these paths can remain unexercised. This is a coverage defect, not evidence of a runtime vulnerability.",
        "Add focused targets for binary transport/payload and public complete/marked recovery with bounded inputs and invariants; seed them with public valid and malformed SSKR vectors.",
        "Each new target links and runs for the audit budget without a crash; a positive-control instrumented run proves the intended readers are reached.",
        tags=["fuzzing", "RUST-18", "sskr"],
    ),
    finding(
        "AUD-016-BLD003",
        "The AUD-015 capture harness can label a dirty source tree as a clean baseline",
        "low",
        "open",
        False,
        ["docs/audits/harnesses/0.3.0/AUD-015/src/main.rs:84-128", "docs/audits/harnesses/0.3.0/AUD-015/src/main.rs:584-595"],
        "Source review at 3d6a9c6. The original AUD-015 snapshot's per-file hashes were independently compared with 55e8e8e and showed no mismatch, so its original evidence is not reopened.",
        "Run capture with HEAD equal to BASE but a tracked file modified. capture checks only HEAD, reads hashes from working files, and records workingTreeBefore; report later writes `workingTree: Clean baseline` unconditionally.",
        "A report binds its hashes and cleanliness claim to the actual working tree, refusing tracked changes or identifying their exact diff fingerprint.",
        "The current harness can misattribute dirty content to the commit in a reused report. No such mismatch was found in the original retained snapshot.",
        "Future replay evidence can receive a false clean-source identity. This is an audit-tool contract defect, not a product runtime defect.",
        "Refuse any tracked index/worktree difference from BASE, or record and bind a safe diff fingerprint; derive the Markdown/JSON workingTree value from captured evidence rather than a constant.",
        "Tests cover clean, modified-tracked, staged, untracked and concurrent-change states, including a refused/abandoned capture; original hashes remain unchanged.",
        tags=["audit-harness", "snapshot"],
    ),
    finding(
        "AUD-016-DOC001",
        "The dependency design still names secret-protection-core 0.4.0 in two current-version passages",
        "low",
        "open",
        False,
        ["docs/design/crates/crates.md:127-136", "docs/design/crates/crates.md:155-162", "Cargo.toml:107-110", "Cargo.lock:1144-1154"],
        "Document-to-manifest comparison at 3d6a9c6.",
        "Read the two prose passages against the manifest and lockfile. The block table elsewhere in the same document names 0.4.1.",
        "Current provenance consistently identifies secret-protection-core 0.4.1 and reed-solomon-core 0.4.0.",
        "The document says SPC =0.4.0 and later `0.4.0 of both`; the actual pins are SPC 0.4.1 and RSC 0.4.0.",
        "The security-sensitive dependency record is internally inconsistent, although the manifest, lockfile and notices agree.",
        "Correct only the two stale current-version statements, retaining historical version chronology.",
        "Document review and the notices/design consistency gates pass on the corrected snapshot.",
        tags=["documentation", "provenance"],
    ),
    finding(
        "AUD-016-DOC002",
        "The binding design incorrectly says method arguments never contain secret bytes",
        "low",
        "open",
        False,
        ["docs/design/architect/ARCHITECTURE.md:356-374", "crates/mnemocode-wasm/src/files.rs:235-250"],
        "Design-to-code comparison at 3d6a9c6.",
        "Compare the absolute design statement with `BackupFiles.add(&mut self, bytes: &[u8], name: JsValue)`, which accepts backup and share files containing secret material.",
        "The design records the actual exception and why its remaining argument is checked inside Rust after the secret byte copy.",
        "It says `The bytes a method takes are never secret`, contradicting an active public method and omitting the safety condition that the current signature satisfies.",
        "Future binding changes guided by the statement can miss the glue-refusal/secret-cleanup invariant. No current leak is inferred from the wording alone.",
        "Replace the absolute statement with the actual byte-bearing method contract and its refusal/cleanup conditions.",
        "Review every free function and method byte argument against the corrected rule and run the WASM refusal/memory suites.",
        tags=["documentation", "wasm", "secrets"],
    ),
    finding(
        "AUD-016-DOC003",
        "ShareRepairOutcome's rustdoc contradicts the intentional duplicate-share result",
        "low",
        "open",
        False,
        ["crates/mnemocode/src/recovery/shares/repair.rs:190-203", "crates/mnemocode/src/recovery/shares/repair.rs:253-267", "crates/mnemocode/src/sskr/export.rs:1-5", "vectors/ts-0.1.0/recovery-v1.json:7155-7191"],
        "Coordinator adjudication against the official TS parity vector; the behavioral finding proposed during review was rejected.",
        "Read the outcome's `copies given once` rustdoc, then the parity case with the same public UR share at places 1 and 2. The recorded result intentionally contains both shares and the note that copies are saved once.",
        "The rustdoc distinguishes shares shown as typed from those saved, matching ShareExport and the TS contract.",
        "The outcome uses written.shown(), which includes copies; only ShareExport::saved deduplicates. The code and vector agree, but the public outcome comment says the opposite.",
        "A host author can incorrectly deduplicate the display result or misread the note. No runtime behavior correction is needed.",
        "Change the rustdoc to say that copies are shown as typed and saved once. Keep the existing output and parity vector unchanged.",
        "Rustdoc review plus the existing TS recovery parity test; no product behavior change is required.",
        tags=["documentation", "rustdoc", "sskr"],
    ),
    finding(
        "AUD-015-DOC001",
        "The previous release record still aggregates mandatory package/artifact target rows",
        "low",
        "open",
        False,
        ["docs/audits/0.3.0.md:2065-2133", "docs/audits/json/0.3.0.json (AUD-014)"],
        "AUD-016 source/record review. Six `partial` outcomes were corrected and Miri/ASan/release triples split, but the required package/artifact separation remains incomplete.",
        "Read AUD-014's matrix: rows keyed `workspace` and `fuzz (7 targets)` aggregate distinct packages/artifacts rather than one row per package or artifact with exact target/profile/features/environment.",
        "Every V2 §17.3/17.5 row has a complete package-or-artifact key and allowed outcome, with original counts and qualifications retained.",
        "The previous record remains only partially corrected; schema validity alone does not establish the semantic row contract.",
        "Readers cannot trace every required target/tool artifact independently. This is evidence-contract debt, not a new runtime failure.",
        "Expand the remaining workspace and fuzz aggregates in an explicit documentation correction without changing historical results.",
        "Every one of the 40 checks and every required row has an allowed outcome and unique complete key; Markdown/JSON and hashes agree.",
        tags=["carried-forward", "audit-record"],
    ),
    finding(
        "AUD-015-DOC002",
        "Published audit records still contain prohibited personal decision attribution",
        "low",
        "open",
        False,
        ["docs/audits/0.3.0.md:258", "docs/audits/0.3.0.md:691", "docs/audits/0.3.0.md:796-822", "docs/audits/json/0.3.0.json:281", "docs/audits/json/0.3.0.json:1457"],
        "AUD-016 text review found remaining `owner's local budget` and `owner's permission` forms after the earlier correction.",
        "Search the complete published Markdown/JSON/index for the prohibited attribution patterns and inspect each match in context.",
        "Project decisions and scope are stated as facts with evidence, without naming or pointing to who requested, permitted or decided them.",
        "The earlier correction removed some instances but did not satisfy the required complete-record review; both Markdown and JSON retain examples.",
        "Published records violate the workspace attribution/privacy rule independently of schema validity.",
        "Apply a documented privacy/attribution-only correction that preserves findings, decisions, dates, execution counts and source hashes.",
        "A complete text review has no prohibited attribution and all substantive historical fields remain unchanged.",
        tags=["carried-forward", "privacy"],
    ),
    finding(
        "AUD-015-BLD003",
        "The negative-control harness still mutates and restores the authoritative fuzz lockfile",
        "low",
        "open",
        False,
        ["docs/audits/harnesses/0.3.0/AUD-013/negative-controls.sh:1-58"],
        "AUD-016 source review; the helper was not run against the shared checkout.",
        "Inspect the two sed -i mutations and restore(). The script writes HEAD:fuzz/Cargo.lock over the tracked file on exit; SIGKILL/power loss bypasses the trap, and an external write during the run is overwritten even with flock limited to this helper.",
        "Audit controls are read-only or use non-authoritative fixtures with unique ownership and explicit abandoned-path behavior.",
        "The added precheck/flock do not remove the shared-input mutation or preserve every concurrent/external write. The README's kill recovery also discards changes.",
        "Running the documented helper can damage unrelated lockfile work. No file loss was induced in this audit.",
        "Use immutable synthetic lock inputs or an isolated audit-owned data fixture; do not restore by overwriting the authoritative file.",
        "Positive controls fail for the intended lock errors while tracked hashes and an external sentinel write remain unchanged through normal, refused, concurrent and abandoned runs.",
        tags=["carried-forward", "audit-harness"],
    ),
    finding(
        "AUD-015-BLD004",
        "The allocator scan still cannot establish the recorded wipe assurance",
        "low",
        "open",
        False,
        ["docs/audits/harnesses/0.3.0/AUD-014/wipe-probe/src/main.rs:39-99", "docs/audits/harnesses/0.3.0/AUD-014/wipe-probe/src/main.rs:230-235"],
        "AUD-016 source review. The scan was not credited or rerun as sound verification.",
        "Follow Probe::dealloc to holds_mark: the memmem call still searches the entire allocation rather than a recorded initialized extent. The positive control does not itself prove that every read is defined for every typed value and padding lifetime.",
        "The replacement verifier observes only initialized secret ranges or uses a sound allocator/lifetime seam, with a positive control and actual production paths.",
        "The FFI rewrite and alloc_zeroed do not supply the required per-value initialized-extent evidence. The previous zero-hit claim therefore remains uncredited; this audit does not declare a new product leak.",
        "The harness cannot support the claimed general working-copy wipe assurance. AUD-013-SEC006 has independently confirmed unwiped source variants.",
        "Replace the scan with defined initialized-range observation and retain a positive control; qualify the earlier evidence without rewriting its original result.",
        "The replacement detects an intentionally unwiped initialized public marker and observes each affected product reader without undefined reads.",
        tags=["carried-forward", "memory-scan"],
    ),
]

findings.insert(11, finding(
    "AUD-016-BLD004",
    "The fuzz workspace does not pass the repository's Clippy rules",
    "low",
    "open",
    False,
    ["fuzz/fuzz_targets/candidates.rs:12-21", "fuzz/fuzz_targets/file.rs:7-11", "fuzz/fuzz_targets/relay.rs:8", "fuzz/fuzz_targets/keys.rs:8", "fuzz/fuzz_targets/picture.rs:8-12", "fuzz/fuzz_targets/repair.rs:13-40", "fuzz/fuzz_targets/text.rs:48-125"],
    "Local fuzz-clippy-stable log SHA-256 74e31836649af3196bd2d541a8db808812d6c7bb8afabe7da9019b14ffaf1726. The first nightly attempt was blocked because its Clippy component is absent, not a product failure.",
    "Run `cargo clippy --locked --offline --manifest-path fuzz/Cargo.toml --bins --target x86_64-unknown-linux-gnu -- -D warnings` with the pinned Rust 1.100.1 and `RUSTFLAGS=--cfg fuzzing` in an external target directory.",
    "Every crate, the fuzz workspace included, satisfies RUST-02's Clippy gate with warnings refused.",
    "The command exits 101: the fuzz_target macro expansion triggers disallowed std::fs::File on all seven binaries, and repair additionally triggers chunks_exact_to_as_chunks. The normal fast gate does not lint these fuzz binaries.",
    "The fuzz crate violates the current whole-snapshot coding/lint contract and has no green all-binaries Clippy evidence. The already completed fuzz runs remain valid and are not converted into failures.",
    "Add a reasoned macro-expansion exception or adjust the fuzz crate's lint scope without weakening the CLI's file-ownership rule; use the pinned idiom for fixed-size chunks. Add the fuzz binaries to an explicit Clippy gate.",
    "The exact corrected fuzz workspace passes Clippy --bins with warnings refused and every fuzz target still runs; preserve both failed local attempts.",
    tags=["fuzzing", "clippy", "RUST-02"],
))
findings.append(finding(
    "AUD-011-API002",
    "Ctrl+C still cannot end a worker that stops answering",
    "low",
    "open",
    False,
    ["crates/mnemocode-cli/src/os/relay/host.rs:72-76", "crates/mnemocode-cli/src/os/relay/host.rs:122-125", "secret-protection-core 0.4.1 src/worker.rs:104-120", "secret-protection-core 0.4.1 src/worker.rs:225-239"],
    "Source review at 3d6a9c6 and SPC 0.4.1 API/source. The earlier deferral depended on missing SPC support; start_within and call_within now exist, while MnemoCode deliberately calls the unlimited variants.",
    "Have a worker withhold its startup report or stop answering the next request, then send Ctrl+C. The parent remains in Worker::start or Worker::call until an external close. No real secret is needed for a fault-injected worker.",
    "Ctrl+C reaches a bounded wait and ends or abandons the worker with named cleanup ownership on the cancelled path (CORE-56).",
    "Every exchange is untimed. SPC 0.4.1 offers deadline variants, so the previous dependency-based deferral is no longer a current disposition without a fresh decision.",
    "A command can hang until its console/window or worker is ended externally. No secret disclosure follows.",
    "Use bounded start/call waits that inspect pending Ctrl+C, with explicit ownership and cleanup when the deadline expires; preserve normal worker calls and avoid a busy retry loop.",
    "A PTY/fault test hangs the worker before startup admission and after it, sends Ctrl+C, and checks process/terminal/staging cleanup on the affected targets.",
    tags=["carried-forward", "worker", "cancellation"],
))

for f in findings:
    if f["id"] in {"AUD-015-BLD003", "AUD-015-BLD004"}:
        f["severity"] = "medium"
    if f["id"] == "AUD-016-BLD001":
        f["status"] = "verified"
        f["verificationCommit"] = "18dcfe4d782de20f24852213e1591c16462bd18a"
        f["evidence"] += " Corrected commit 18dcfe4 passes root and fuzz RustSec in run 47918697986; local remediation-rustsec log SHA-256 6df729dd385c99aa1a25bd087f69b6b58193c25046661d1e1df191e96faed030."

assert len({f["id"] for f in findings}) == len(findings)

coverage_specs = [
    ("CHECK-SEC-001", "SEC / secret ownership", "failed", "Library, CLI, binding and relay owner traces; six unwiped Vec<usize> variants under AUD-013-SEC006."),
    ("CHECK-SEC-002", "SEC / isolation and transport", "failed", "Source plus exact native CI; the trailing-period Startup alias bypasses the missing-folder guard under AUD-013-SEC005."),
    ("CHECK-SEC-003", "SEC / network egress", "passed", "No new network path; local-drive/UNC review and SPC 0.4.1 release evidence. Mounted-share residuals remain documented."),
    ("CHECK-SEC-004", "SEC / randomness and cryptography", "passed", "OS/browser randomness, established dependencies and SPC 0.4.1 AUD-059/release evidence; no new cryptographic certification."),
    ("CHECK-SEC-005", "SEC / secret lifecycle", "failed", "Private-screen marker/write abort window and ignored signal-handler installation; owner cleanup and exact ordinary tests reviewed."),
    ("CHECK-SEC-006", "SEC / injection and persistence", "passed", "TerminalFilter integration, redaction, host glue and output sinks; no browser DOM application belongs to this repository."),
    ("CHECK-SEC-007", "SEC / availability bounds", "failed", "Two public API panics reproduced; parser and allocation bounds otherwise reviewed and fuzzed where targets exist."),
    ("CHECK-SEC-008", "SEC / grants and mechanisms", "failed", "Grant ledger walked in order; Startup alias and handler-setup failure are recorded with their extra authority."),
    ("CHECK-SEC-009", "SEC / Rust soundness", "blocked", "Unsafe/cfg/source ledgers reviewed, but no fresh exact-candidate Miri/ASan run; the earlier allocator scan remains uncredited."),
    ("CHECK-SEC-010", "SEC / processes and same-user attacker", "failed", "Worker start/call still wait indefinitely under AUD-011-API002; exact native jobs pass their implemented cases."),
    ("CHECK-FUN-001", "FUN / BIP39 and entropy", "passed", "Exact debug suites and retained public vectors; no real secret used."),
    ("CHECK-FUN-002", "FUN / wallet derivation and profiles", "passed", "Host and native fixed-answer suites passed; no live wallet or provider contact."),
    ("CHECK-FUN-003", "FUN / BIP85, BIP38 and messages", "not-applicable", "MnemoCode implements none of these workflows."),
    ("CHECK-FUN-004", "FUN / scripts and descriptors", "not-applicable", "No script, descriptor, Miniscript or multisig construction workflow."),
    ("CHECK-FUN-005", "FUN / transactions and PSBT", "not-applicable", "No transaction or PSBT workflow."),
    ("CHECK-FUN-006", "FUN / recovery and backup formats", "failed", "MNC2 Unicode separator mismatch reproduced; other recovery vectors passed in exact CI."),
    ("CHECK-FUN-007", "FUN / discovery and providers", "not-applicable", "Offline repository with no discovery/provider/accounting application."),
    ("CHECK-API-001", "API / dependency calls", "passed", "SPC 0.4.1, RSC 0.4.0 and binding calls traced; upstream internals are not fully audited here."),
    ("CHECK-API-002", "API / cancellation and revisions", "failed", "AUD-011-API002 is open because SPC 0.4.1 now offers deadline waits but MnemoCode uses unlimited ones; AUD-014-FUN001 has exact PTY/queue regression evidence and is verified."),
    ("CHECK-API-003", "API / exports and schemas", "passed", "Actual public result schemas and TS parity vectors checked; no monetary export surface exists."),
    ("CHECK-API-004", "API / encoding interoperability", "failed", "Unicode read/places separator mismatch; remaining codecs and parity suites passed."),
    ("CHECK-API-005", "API / platform and boundary inputs", "failed", "places_within and variants public panics reproduced; platform paths reviewed with native limits explicit."),
    ("CHECK-BLD-001", "BLD / manifests and features", "passed", "Exact fast gate and module-set Clippy passed; feature-manifest conditional exports are an observation, not a current profile failure."),
    ("CHECK-BLD-002", "BLD / matrix depth", "passed", "Exact native debug matrix and all four WASM profiles ran; release-artifact rows remain separately not-run."),
    ("CHECK-BLD-003", "BLD / lockfiles and provenance", "failed", "Root RustSec fails on serde_json 1.0.156; fuzz lock passes locally but its remote step was skipped after the root failure."),
    ("CHECK-BLD-004", "BLD / canonical bytes", "blocked", "Two identical parent builds at 488576f are retained; no canonical build of 3d6a9c6. Exact CI built and verified all WASM profiles."),
    ("CHECK-BLD-005", "BLD / CI and release workflows", "failed", "CI 47912336531 passed; separate mandatory RustSec 47912336526 failed and precedes canonical in release.yml. No release dispatch or publication."),
    ("CHECK-BLD-006", "BLD / every target linked and run", "blocked", "Every native debug target and WASM profile passed; exact release executables and their on-system runs were not produced."),
    ("CHECK-BLD-007", "BLD / dynamic analysis", "failed", "Seven fuzz targets requested at 30 seconds each passed without crashes; the fuzz workspace's all-binaries Clippy run failed under AUD-016-BLD004. Fresh Miri, ASan and full release 90-second runs remain gaps."),
    ("CHECK-UI-001", "UI / real files and viewports", "passed", "Linux PTY suites passed in exact CI; no browser UI or new viewport gallery belongs to this repository."),
    ("CHECK-UI-002", "UI / navigation and inputs", "passed", "Menu, editor, typed-ahead and navigation suites passed; native platform limits remain in TARGETS.md."),
    ("CHECK-UI-003", "UI / secret visibility", "failed", "A marker/write abort window can leave the private screen visible under AUD-013-SEC001."),
    ("CHECK-ARC-001", "ARC / ownership and imports", "passed", "Module map, dependency boundaries and active composition reviewed; exact code-rules gate passed."),
    ("CHECK-ARC-002", "ARC / dead code and duplication", "passed", "Copies gate and reviewer call-graph checks passed; no new dead branch was confirmed."),
    ("CHECK-ARC-003", "ARC / tests and production fidelity", "failed", "AUD-015's dirty-tree capture and the uncredited allocator scan remain; positive/negative controls were distinguished."),
    ("CHECK-ARC-004", "ARC / coding rules", "failed", "RUST-18 binary/joint fuzz omissions and current documentation/rustdoc rule violations are recorded."),
    ("CHECK-DOC-001", "DOC / capability and safety descriptions", "failed", "SECURITY.md's absolute Startup exclusion is contradicted by the trailing-period alias; three smaller documentation mismatches are recorded."),
    ("CHECK-DOC-002", "DOC / commands, metadata and legal", "failed", "Current SPC version prose is stale and published personal attribution remains under AUD-015-DOC002."),
    ("CHECK-DOC-003", "DOC / audit records", "failed", "AUD-015-DOC001 remains partially corrected; this report has a schema-valid round and a separate local evidence set."),
    ("CHECK-DOC-004", "DOC / claims per target", "failed", "The WASM probe omits a secret entry; target-specific native results are individually recorded rather than inferred."),
]
assert len(coverage_specs) == 40
coverage = [
    {
        "checkId": id,
        "group": group,
        "scope": "Whole reviewed snapshot; exact fresh and retained evidence are distinguished in the report.",
        "method": method,
        "outcome": outcome,
        "snapshot": COMMIT,
        "evidence": "Local tmp/mnemocode-aud-016 evidence and report references; native jobs belong to exact CI 47912336531.",
    }
    for id, group, outcome, method in coverage_specs
]


def grant(location, name, purpose, admits, narrowest, why, order, finding_id=None):
    return {
        "location": location,
        "grant": name,
        "purpose": purpose,
        "admits": admits,
        "narrowestForm": narrowest,
        "whyNoNarrower": why,
        "order": order,
        "findingId": finding_id,
    }


grants = [
    grant("crates/mnemocode-cli/src/os/inherited.rs", "Close inherited descriptors/handles at start", "Remove launcher-held channels before secret work", "The parent process and already-opened terminal remain trusted; Windows has no later handle census", "Keep nothing except the platform's required standard channels", "The program needs its standard terminal and explicitly prepared outputs", "Closed before argument processing and threads; residual open channels are checked before a secret"),
    grant("crates/mnemocode-cli/src/os/protect.rs", "Linux seccomp, Landlock, no dumps and no ptrace", "Restrict a compromised secret command", "Reads available to the account; writes only to new output folders and reserved files; terminal ioctls except prohibited injection", "Required process-wide controls plus held output descriptors and KeepAwake channel", "Inputs must be read and outputs written after isolation", "Output preparation, sleep hold, then isolation and read-back before any secret", "AUD-016-SEC001"),
    grant("crates/mnemocode-cli/src/os/macos.rs", "macOS hardened runtime, Seatbelt and controlling-terminal removal", "Prevent memory readers, network and unintended writes", "Reads and documented on-demand network mounts remain possible; external-volume ownership rules vary", "Ad-hoc hardened-runtime signature and new-output-only sandbox", "macOS provides no narrower mechanism used by this program", "Terminal and signature checks precede outputs and secret input; session leaders spawn a copy"),
    grant("crates/mnemocode-cli/src/os/relay/host.rs", "Windows AppContainer worker and parent relay", "Hold secret parsing away from network, files and console", "Parent can read worker-named local files and write allowed outputs; pre-isolation worker can create bounded empty documents/folders", "Capability-free LPAC, local drives, allowed file kinds, bounded messages, prepared outputs and terminal filtering", "Worker must parse inputs and present questions through the parent", "Worker starts before secrets; output preparation precedes parent isolation; every later write is checked", "AUD-013-SEC005"),
    grant("crates/mnemocode-cli/src/os/windows.rs", "Low-integrity labels and S-1-15-2-2 read/execute on the program file", "Allow parent output writes and AppContainer startup", "Other low-integrity programs can modify labelled outputs; every restricted package can read/run the executable", "New output folders and the executable alone; no folder-wide program grant", "Windows requires the executable grant and low labels for lowered-parent output", "Labels/grants precede worker start or isolation; FAT/exFAT residuals are documented"),
    grant("crates/mnemocode-cli/src/terminal/private.rs", "Private alternate screen and abort marker", "Keep secret results out of ordinary scrollback and clean up on exit", "The terminal and anyone observing it can retain secrets; an abort can race marker/write ordering", "One marked stream per actual terminal with atomic state and a single leave sequence", "The external terminal cannot be made transactional by the program", "Entry marks after writing; leave currently clears before writing, leaving a recorded window", "AUD-013-SEC001"),
    grant("crates/mnemocode-cli/src/os/protect.rs", "KeepAwake helper/process and descriptor", "Reduce automatic sleep/hibernation exposure while secrets are held", "Helper lifetime and signal group can end the hold; user-initiated sleep still proceeds", "One named non-secret reason and one admitted channel", "The operating system owns sleep policy", "Acquired before isolation and admitted to the channel census; duration is not overstated"),
    grant("crates/mnemocode-cli/src/os/relay/host.rs", "secret-protection-core TerminalFilter", "Pass only text and MnemoCode's terminal sequences", "A compromised worker can still show arbitrary questions and permitted cursor/style sequences", "Only known CSI/private-screen operations; standard-input writes refused", "The worker's legitimate output needs these sequences", "Filter precedes every sink write; terminal refusal stops further worker output"),
    grant("crates/mnemocode-wasm/src/lib.rs", "Browser getRandomValues, zeroing allocator and generated host glue", "Provide secret randomness and wipe freed WASM allocations", "Host JavaScript, DOM and browser copies remain outside erasure guarantees; a trap retains live secrets", "Only the browser CSPRNG and known bindgen imports; host must drop a trapped instance", "Browser randomness is the available cryptographic source", "after_secret wraps calls; the memory probe is incomplete for FoundBackups.shares", "AUD-016-SEC002"),
    grant("crates/mnemocode-cli/src/os/relay.rs", "MNEMOCODE_TEST_WORKER", "Exercise the Windows relay on Unix debug tests", "Only debug builds honor it", "cfg(debug_assertions) restriction", "Release behavior must not expose a test worker switch", "Selected before secret dispatch; exact CI runs the CLI suite twice on Linux"),
    grant(".github/workflows/ci.yml, audit.yml, fuzz.yml", "contents: read, pinned actions and persist-credentials: false", "Build and test the source", "Read repository content and execute pinned build/tool downloads", "Read-only token and commit-pinned actions", "Checkout and test require these rights", "No release credential is present in ordinary CI"),
    grant(".github/workflows/release.yml publish", "contents: write, id-token: write and attestations: write", "Create the draft and build provenance", "The job can write releases/tags and request its OIDC identity", "One final job after every required check", "Draft creation and attestation need these permissions", "Last job only; no tag or release was created by this audit"),
    grant(".github/workflows/ci.yml, release.yml", "codesign, Rust nightly, cargo-fuzz and hash-checked downloads", "Sign macOS builds and execute analysis/tooling", "Downloaded or installed code runs with the job's authority", "Exact versions, commits and SHA-256 where external archives are used", "The pinned toolchain and Apple signing operations require execution", "Checks precede publication; upstream success is not treated as MnemoCode integration evidence"),
    grant(".github/workflows/*.yml triggers and concurrency", "push, pull_request, workflow_call and workflow_dispatch triggers; cancellation groups", "Run checks on source revisions and supersede stale work", "Anyone able to push/dispatch can consume runner work; cancellation can end an older job", "Read-only tokens, branch/tag triggers and per-ref concurrency; release jobs do not cancel halfway", "The hosted CI model needs these triggers and no audit dispatch was made", "Cancellation precedes only superseded CI work; release waits are separate"),
    grant("actions-rust-lang/audit cache and tool installation", "cargo-audit binary cache and cargo registry access", "Install and run the advisory scanner", "A cache entry supplies an executable to later jobs; cache-backed state persists beyond one step", "Pinned action, fixed cache key and current advisory database; no secret is cached", "The action needs to restore its own tool and fetch public advisories", "Cache restore precedes execution; root failure skips the fuzz step and remains visible"),
    grant(".github/workflows/release.yml artifact upload/download", "canonical and macOS artifact transfers", "Carry built release files between jobs", "A job with artifact access can read or replace the transferred files before later verification", "Named artifacts, required upstream jobs, SHA-256 sidecars and final full-set comparison", "Separate runners cannot share the filesystem directly", "Publish waits for all checks; final hashes are checked before draft creation"),
    grant(".github/workflows/release.yml GitHub API calls", "GH_TOKEN for release enumeration and draft creation", "Reject an existing tag's release and create the intended draft", "The token is readable by every later step of its job and can act with that job's repository permissions", "Persisted checkout credentials are disabled; explicit token only on the API steps", "The API needs authentication; the token is not present in ordinary CI", "Duplicate check precedes canonical build; draft creation is the final publish job"),
    grant("packaging/Dockerfile.reproducible and supplied canonical runner", "Docker BuildKit context, package/tool downloads, network-free build step and local output", "Build canonical artifacts from the exact source", "The build context is executable input to the builder; fetch stages use network; the builder writes the selected output directory", "Digest-pinned base, hash-checked tools, Cargo --locked, RUN --network=none for build and a bounded builder", "Dependencies must be fetched before the offline build and artifacts copied out", "Fetch precedes offline build; no secret, privileged host mount or release credential is needed"),
    grant("crates/mnemocode-cli/src/os/relay/host.rs worker endpoint lifetime", "Worker start/call endpoints and their owning parent", "Keep the AppContainer exchange alive for a command", "A nonresponsive worker holds the parent in an unlimited wait and retains its endpoint until external termination", "Bounded waits with pending-Ctrl+C inspection and named owner on abandonment", "The exchange needs a request/response channel but no indefinite promise", "Endpoint opens before the secret; the unresponsive path currently has no cancellation window", "AUD-011-API002"),
]

remediation = [
    {"id": "AUD-015-BLD001", "status": "verified", "fixCommit": "abe583e", "verificationCommit": COMMIT, "evidence": "Exact CI job 146952882931 linked the Windows GNU release candidate and passed 9 imports, each a KnownDLL or API set; both KnownDLL enumeration jobs passed."},
    {"id": "AUD-015-BLD002", "status": "verified", "fixCommit": "370dd59", "verificationCommit": COMMIT, "evidence": "Exact native Windows jobs 146952883686 (GNU) and 146952883756 (MSVC) passed the preserved component-aware Startup positive/refusal tests; the new trailing-period alias is separately recorded under AUD-013-SEC005."},
    {"id": "AUD-015-BLD005", "status": "verified", "fixCommit": "7f5ff24", "verificationCommit": COMMIT, "evidence": "Exact macOS jobs 146952883591 and 146952883523 read flags=0x10002(adhoc,runtime), ran card_saves 9/9 on each target and completed all fast tests."},
    {"id": "AUD-015-DOC001", "status": "open", "fixCommit": None, "verificationCommit": None, "evidence": "Partial correction only: aggregated workspace and fuzz artifact rows remain in AUD-014."},
    {"id": "AUD-015-DOC002", "status": "open", "fixCommit": None, "verificationCommit": None, "evidence": "Published Markdown/JSON still contain prohibited attribution examples."},
    {"id": "AUD-015-BLD003", "status": "open", "fixCommit": None, "verificationCommit": None, "evidence": "The helper still uses sed -i and restores the authoritative lockfile from HEAD; not executed."},
    {"id": "AUD-015-BLD004", "status": "open", "fixCommit": None, "verificationCommit": None, "evidence": "The whole-allocation scan has no accepted initialized-extent replacement; not credited or rerun."},
    {"id": "AUD-014-FUN001", "status": "verified", "fixCommit": "d94156da9a7c651f1152e14d3bead432bc43ef37", "verificationCommit": COMMIT, "evidence": "recovery_choices_link_the_specific_kind_of_missing_material now sends Ctrl+C before answer keys and passed on Linux, Linux ARM64 and both macOS targets; Windows typed-ahead queue tests passed on GNU and MSVC."},
    {"id": "AUD-011-API002", "status": "open", "fixCommit": None, "verificationCommit": None, "evidence": "SPC 0.4.1 now offers start_within/call_within, while MnemoCode still uses the unlimited variants. The earlier dependency-based deferral is not retained without a fresh decision; the defect is open."},
]
for f in findings:
    if any(r["id"] == f["id"] for r in remediation):
        continue
    remediation.append({
        "id": f["id"],
        "status": f["status"],
        "fixCommit": f["fixCommit"],
        "verificationCommit": f.get("verificationCommit"),
        "evidence": f["evidence"],
    })
assert len({r["id"] for r in remediation}) == len(remediation)

observations = [
    "The proposed duplicate-share behavior defect was rejected: the official TS vector intentionally returns both displayed copies. Only its rustdoc mismatch is recorded as AUD-016-DOC003.",
    "wasm-profiles.json lists some browser-sskr-gated exports under cards/embroidery. Every current release profile includes browser-sskr, so no current artifact failure was demonstrated; this remains an observation rather than a finding.",
    "The exact CI fast gate passed with `audit: no local RustSec database ... not run here`. This is not treated as a RustSec pass; separate run 47912336526 failed and controls the release decision.",
    "Six successful SPC CI runs (47788643181, 47791653104, 47792350264, 47900241943, 47901222675, 47901983291) and AUD-059/release evidence are upstream evidence only. SPC 0.4.1 released from e1d6eeb has package SHA-256 36403eadefbe06c6dd8b862edf1daba7b273f734f02af17abfc66e207843d008, matching the candidate lockfile.",
    "The public API probe was an audit-owned crate with its own resolved lock graph. Its source-level panic/parser observations do not claim a candidate release-artifact result; the reviewed product source was unchanged by that probe.",
    "No real mnemonic, passphrase, key, share or wallet material was used. No CI run was dispatched, and no commit, tag, release or remote setting was created.",
]

checks = [
    {
        "label": "snapshot-preflight",
        "command": "git diff --exit-code 3d6a9c6 -- .",
        "outcome": "passed",
        "counts": "Exit 0: initial tracked worktree content matched the candidate; HEAD was parent 488576f. 707 tracked paths; 403 under crates/xtask/fuzz/.github/packaging.",
        "evidence": "Local snapshot.json; no repository edit. Later concurrent serde_json change is recorded separately.",
    },
    {
        "label": "source-review",
        "command": "Four read-only scopes: core/recovery, CLI/OS/security, build/AUD-015, WASM/API/documents; coordinator reproduction and adjudication.",
        "outcome": "failed",
        "counts": "Whole supported surface reviewed at stated source depth; confirmed findings are listed. Upstream internals and downstream browser acceptance are not claimed.",
        "evidence": "Exact source locations and local public probe; an independent final challenge is recorded after report assembly.",
    },
]
for label, outcome, counts in [
    ("rustsec-main", "failed", "191 crate dependencies; RUSTSEC-2026-0649 and RUSTSEC-2026-0650 for serde_json 1.0.156; exit 1."),
    ("rustsec-fuzz", "passed", "155 crate dependencies; no advisory or yanked warning in the retained local run; exit 0."),
    ("probe-public-api", "failed", "The observational probe itself exited 0 after confirming the Unicode mismatch and both public API panics."),
    ("fuzz-fetch-locked", "passed", "The separate fuzz workspace accepted its checked-in lockfile; exit 0."),
]:
    r = record(label)
    checks.append({"label": label, "command": r["command"], "outcome": outcome, "snapshot": COMMIT, "startedUtc": r["startedUtc"], "endedUtc": r["endedUtc"], "exitCode": r["exitCode"], "counts": counts, "evidence": f"Local evidence/{label}.log", "logSha256": r["logSha256"]})

checks.extend([
    {"label": "exact-ci", "command": "Existing GitHub Actions CI run 47912336531; no dispatch by this audit", "outcome": "passed", "snapshot": COMMIT, "counts": "Full fast gate and all portable jobs passed. The gate's local RustSec step was not run; separate audit workflow failed.", "evidence": "Local ci-candidate-final.log and ci-check-final.log", "logSha256": record("ci-check-final")["logSha256"]},
    {"label": "exact-rustsec", "command": "Existing GitHub Actions RustSec run 47912336526; no dispatch by this audit", "outcome": "failed", "snapshot": COMMIT, "counts": "Root audit found two entries and exited 1; the fuzz-lock step was skipped.", "evidence": "Local ci-rustsec-failed.log", "logSha256": record("ci-rustsec-failed")["logSha256"]},
    {"label": "exact-windows-imports", "command": "CI 47912336531 job 146952882931", "outcome": "passed", "snapshot": COMMIT, "counts": "Release GNU link passed; 9 imports, each a KnownDLL or API set.", "evidence": "Local ci-windows-imports-final.log", "logSha256": record("ci-windows-imports-final")["logSha256"]},
    {"label": "exact-native-windows", "command": "CI jobs 146952883686 and 146952883756", "outcome": "passed", "snapshot": COMMIT, "counts": "Both GNU and MSVC suites passed, including named Startup and typed-ahead tests; one APPDATA-mutating test per suite remains explicitly ignored.", "evidence": "Local ci-windows-gnu-final.log and ci-windows-msvc-final.log", "logSha256": [record("ci-windows-gnu-final")["logSha256"], record("ci-windows-msvc-final")["logSha256"]]},
    {"label": "exact-native-macos", "command": "CI jobs 146952883591 and 146952883523", "outcome": "passed", "snapshot": COMMIT, "counts": "Both targets read adhoc,runtime flags, passed card_saves 9/9 and the full fast suites.", "evidence": "Local ci-macos-arm-final.log and ci-macos-intel-final.log", "logSha256": [record("ci-macos-arm-final")["logSha256"], record("ci-macos-intel-final")["logSha256"]]},
    {"label": "exact-linux-arm", "command": "CI job 146952883810", "outcome": "passed", "snapshot": COMMIT, "counts": "Native Linux ARM64 Clippy, link and fast tests passed.", "evidence": "Local ci-linux-arm-final.log", "logSha256": record("ci-linux-arm-final")["logSha256"]},
    {"label": "exact-wasm", "command": "cargo xtask check within exact CI, including wasm build and verify", "outcome": "passed", "snapshot": COMMIT, "counts": "All four profiles built and verified; 804 entry returns searched for 179 secrets; stack data 392 bytes against 262144-byte scrub. FoundBackups.shares omission remains a source finding.", "evidence": "Local ci-check-final.log", "logSha256": record("ci-check-final")["logSha256"]},
    {"label": "canonical-parent", "command": "Existing tmp/mnemocode-canonical-488576f/run.sh evidence, second build with --no-cache", "outcome": "passed", "snapshot": "488576fae27e88c1213915f5e339e2d7ff70417c", "counts": "11 files identical across two builds. This is parent evidence, not candidate canonical evidence.", "evidence": "Local supplied run.log, first.sums and second.sums", "logSha256": "aa6d30990b8b7b043301bb7b82a21b4a888730cca45f28806a163436f3f18cc6", "sumSha256": "527ca231a88c56085ef626f2a7ba22489ecd21d7c96163c9c1ef1b065de50243"},
    {"label": "spc-upstream", "command": "Read SPC 0.4.1 AUD-059 and six existing successful CI runs", "outcome": "passed", "snapshot": "secret-protection-core e1d6eeb73ab3a55849e4cb69edc71cd923a283da", "counts": "Six all-green upstream runs; release package hash matches candidate lock. No MnemoCode integration run is inferred from them.", "evidence": "Local supplied tmp/spc-appcontainer and public SPC 0.4.1 audit/release records"},
])
remediation_rustsec = record("remediation-rustsec")
checks.append({"label": "remediation-rustsec", "command": remediation_rustsec["command"], "outcome": "passed", "snapshot": "18dcfe4d782de20f24852213e1591c16462bd18a", "startedUtc": remediation_rustsec["startedUtc"], "endedUtc": remediation_rustsec["endedUtc"], "exitCode": 0, "counts": "Corrected commit's root audit reports 0 entries; fuzz audit scans 155 crates and the workflow succeeds.", "evidence": "Local remediation-rustsec.log", "logSha256": remediation_rustsec["logSha256"]})
for label, outcome, counts in [
    ("fuzz-clippy", "blocked", "Nightly-2026-11-13 has no installed Clippy component; exit 1 before source checking."),
    ("fuzz-clippy-stable", "failed", "Pinned stable 1.100.1, exit 101: disallowed std::fs::File from fuzz_target on all seven binaries and chunks_exact_to_as_chunks in repair."),
]:
    r = record(label)
    checks.append({"label": label, "command": r["command"], "outcome": outcome, "snapshot": COMMIT, "startedUtc": r["startedUtc"], "endedUtc": r["endedUtc"], "exitCode": r["exitCode"], "counts": counts, "evidence": f"Local evidence/{label}.log", "logSha256": r["logSha256"]})
fuzz_lock = record("fuzz-lock-final")
checks.append({"label": "fuzz-lock-final", "command": fuzz_lock["command"], "outcome": "passed" if fuzz_lock["exitCode"] == 0 else "failed", "snapshot": COMMIT, "startedUtc": fuzz_lock["startedUtc"], "endedUtc": fuzz_lock["endedUtc"], "exitCode": fuzz_lock["exitCode"], "counts": "fuzz/Cargo.lock stayed byte-identical to the reviewed commit after all seven runs and both Clippy attempts." if fuzz_lock["exitCode"] == 0 else "fuzz/Cargo.lock differs from the reviewed commit after the fuzz runs; inspect the retained diff.", "evidence": "Local evidence/fuzz-lock-final.log", "logSha256": fuzz_lock["logSha256"]})

fuzz_targets = ["text", "file", "candidates", "picture", "repair", "keys", "relay"]
for target in fuzz_targets:
    r = record(f"fuzz-{target}")
    log = (EVIDENCE / f"fuzz-{target}.log").read_text(errors="replace")
    import re
    done = re.findall(r"Done (\d+) runs in", log)
    coverage_values = re.findall(r"cov: (\d+)", log)
    corpus = OUT / "fuzz-corpus" / target
    artifacts = OUT / "fuzz-artifacts" / target
    count = done[-1] if done else "not reported"
    cov = coverage_values[-1] if coverage_values else "not reported"
    corpus_count = sum(p.is_file() for p in corpus.iterdir()) if corpus.exists() else 0
    artifact_names = [p.name for p in artifacts.iterdir() if p.is_file()] if artifacts.exists() else []
    crash_count = sum(name.startswith(("crash-", "leak-", "timeout-", "oom-")) for name in artifact_names)
    slow_count = sum(name.startswith("slow-unit-") for name in artifact_names)
    outcome = "passed" if r["exitCode"] == 0 and done and crash_count == 0 else "failed"
    checks.append({
        "label": f"fuzz-{target}",
        "command": r["command"],
        "outcome": outcome,
        "snapshot": COMMIT,
        "startedUtc": r["startedUtc"],
        "endedUtc": r["endedUtc"],
        "exitCode": r["exitCode"],
        "counts": f"Requested -max_total_time=30; {count} runs; final reported cov {cov}; retained corpus files {corpus_count}; crash artifacts {crash_count}; nonfatal slow-unit artifacts {slow_count}.",
        "evidence": f"Local evidence/fuzz-{target}.log; audit-owned corpus and artifact directories in tmp",
        "logSha256": r["logSha256"],
    })


def matrix_row(package, target, profile, features, environment, required, clippy, link, run, evidence, checks_text, runner=None, revision=COMMIT):
    return {"package": package, "target": target, "profile": profile, "features": features, "environment": environment, "required": required, "revision": revision, "clippy": clippy, "link": link, "run": run, "runner": runner, "checks": checks_text, "evidence": evidence}


target_matrix = []
packages = ["mnemocode", "mnemocode-cards", "mnemocode-embroidery", "mnemocode-cli", "mnemocode-wasm", "shims/bc-crypto", "vendor/sskr-0.12.0", "vendor/bc-shamir-0.13.0", "xtask"]
native_rows = [
    ("x86_64-unknown-linux-gnu", "Exact GitHub ubuntu-24.04 CI check", True, "ci-check-final.log", "Native Clippy, link and fast tests; CLI also runs through the worker and the binding with all features.", "native"),
    ("aarch64-unknown-linux-gnu", "Exact GitHub ubuntu-24.04-arm", True, "ci-linux-arm-final.log", "Native Clippy, link and fast tests.", "native"),
    ("x86_64-pc-windows-gnu", "Exact GitHub windows-2025", True, "ci-windows-gnu-final.log", "Native GNU suite, Startup rules and typed-ahead queue tests.", "native"),
    ("x86_64-pc-windows-msvc", "Exact GitHub windows-2025", False, "ci-windows-msvc-final.log", "Native MSVC suite and typed-ahead queue tests.", "native"),
    ("aarch64-apple-darwin", "Exact GitHub macos-15, hardened runtime", True, "ci-macos-arm-final.log", "Native suite, adhoc,runtime read-back and card_saves 9/9.", "native"),
    ("x86_64-apple-darwin", "Exact GitHub macos-15-intel, hardened runtime", True, "ci-macos-intel-final.log", "Native suite, adhoc,runtime read-back and card_saves 9/9.", "native"),
]
for target, environment, required, evidence, checks_text, runner in native_rows:
    for package in packages:
        target_matrix.append(matrix_row(package, target, "debug", "default", environment, required, "passed", "passed", "passed", evidence, checks_text, runner))
        features = "default and each feature set" if package in {"mnemocode", "mnemocode-cards"} else "default"
        target_matrix.append(matrix_row(package, target, "release", features, environment + "; release-profile test evidence", required, "passed", "not-run", "not-run", "No fresh exact release-profile test result", "Release-profile tests for this package/target were not executed on the frozen candidate; no result is inferred from debug tests.", None))
profiles = json.loads(subprocess.check_output(["git", "-C", str(REPO), "show", f"{COMMIT}:wasm-profiles.json"], text=True))["profiles"]
for name, profile in profiles.items():
    target_matrix.append(matrix_row(f"mnemocode-wasm/{name}", "wasm32-unknown-unknown", "wasm", json.dumps(profile, sort_keys=True), "Exact CI, wasmi 2.0.4", True, "passed", "passed", "passed", "ci-check-final.log", "This exact profile built and started; the aggregate probe searched 804 returns for 179 secrets. FoundBackups.shares is omitted under AUD-016-SEC002.", "wasmi"))
for job, system in [(146952883603, "windows-2022"), (146952883722, "windows-2025")]:
    target_matrix.append(matrix_row("KnownDLL object-directory check", "x86_64-pc-windows-msvc", "debug tooling", "default", f"Exact GitHub {system}, job {job}", False, "passed", "passed", "passed", "ci-candidate-final.log", "The exact job read the runner's KnownDlls directory successfully.", "native Windows tooling"))
target_matrix.append(matrix_row("mnemocode-cli release imports", "x86_64-pc-windows-gnu", "release", "default", "Exact ubuntu-24.04 MinGW import gate", True, "passed", "passed", "passed", "ci-windows-imports-final.log", "Release link and 9-import KnownDLL/API-set gate; this is not native execution of the release file.", "cross-link/import gate"))
for model in ["Miri strict provenance", "Miri Tree Borrows"]:
    target_matrix.append(matrix_row("mnemocode portable analysis", "x86_64-unknown-linux-gnu", model, "Selected portable tests", "nightly-2026-11-13", True, "not-run", "not-run", "not-run", "No fresh exact run", "No new Miri claim; prior evidence is retained only.", None))
target_matrix.append(matrix_row("mnemocode portable analysis", "i686-unknown-linux-gnu", "Miri", "Selected portable tests", "nightly-2026-11-13", False, "not-run", "not-run", "not-applicable", "No fresh exact run", "No newly established 32-bit dependence requiring this optional row; no run claimed.", None))
for package in ["mnemocode", "mnemocode-cards", "mnemocode-embroidery", "mnemocode-cli", "mnemocode-wasm"]:
    target_matrix.append(matrix_row(package, "x86_64-unknown-linux-gnu", "AddressSanitizer", "default", "nightly-2026-11-13", True, "not-run", "not-run", "not-run", "No fresh exact run", "ASan-instrumented fuzz builds are not a substitute for this package's host tests.", None))
for target in fuzz_targets:
    check = next(c for c in checks if c["label"] == f"fuzz-{target}")
    target_matrix.append(matrix_row(f"fuzz/{target}", "x86_64-unknown-linux-gnu", "fuzz local 30-second run", "default; CLI targets use --cfg fuzzing", "nightly-2026-11-13, cargo-fuzz 0.13.2, ASan, external corpus/target/artifact directories", True, "failed", "passed" if check["exitCode"] == 0 else "failed", check["outcome"], f"fuzz-{target}.log; fuzz-clippy-stable.log", check["counts"] + " The shared all-binaries Clippy run failed (AUD-016-BLD004).", "libFuzzer"))
    target_matrix.append(matrix_row(f"fuzz/{target}", "x86_64-unknown-linux-gnu", "fuzz release workflow (90 seconds)", "default; CLI targets use --cfg fuzzing", "release.yml on the candidate", True, "failed", "not-run", "not-run", "No 90-second exact run; no fuzz.yml run exists", "The requested 30-second run does not satisfy the separate release budget; cargo fuzz cmin and the post-tag long campaign were not run.", None))
for target in ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu", "x86_64-pc-windows-gnu", "aarch64-apple-darwin", "x86_64-apple-darwin"]:
    target_matrix.append(matrix_row(f"mnemocode-cli release executable ({target})", target, "release", "default", "Candidate release/canonical or native Apple build", True, "passed", "not-run", "not-run", "No exact candidate release artifact", "Parent canonical evidence is not promoted to this row; no on-system executable run or attestation is claimed.", None))
assert len({(r["package"], r["target"], r["profile"], r["features"], r["environment"]) for r in target_matrix}) == len(target_matrix)

limitations = [
    "This is a full-scope release-candidate audit with incomplete execution and a FAIL verdict. The failed mandatory RustSec check takes priority; no release acceptance is stated.",
    "No exact-candidate canonical/rebuild, release executable, tagged package, attestation or release-workflow run exists in the reviewed evidence. Supplied canonical evidence covers only parent 488576f.",
    "The requested fuzz budget is 30 seconds per target, below TARGETS.md's 90-second release workflow budget and 30-minute post-tag campaign. Fresh Miri, ASan host tests, cargo-deny, main-workspace extra Clippy lints, cargo package and semver-checks were not completed on the frozen candidate. The separate fuzz Clippy run failed and is recorded as a finding, not as a missing pass.",
    "The full local xtask check was not run in the shared checkout because it rewrites dist/wasm and an internal target directory. Exact CI performed it successfully; its local RustSec step did not run and is not credited.",
    "After preflight, concurrent work changed the root serde_json pin and root Cargo.lock to the recorded fix; final control also recorded the later test-only synchronization change in stitch_terminal.rs. No later working-tree state is silently combined with 3d6a9c6. Fuzz sources, fuzz manifest and fuzz lockfile remained identical.",
    "Native tests cover their implemented assertions, not every physical console, FAT/exFAT volume, external macOS drive, Startup alias, signal-refusal or abort-timing path. Permanent gaps in TARGETS.md remain.",
    "The audit does not measure test or fuzz coverage, does not prove erasure by the operating system/browser, does not audit every transitive dependency body and is not independent specialist cryptographic certification.",
    "Repository reports and harnesses were not edited because the shared working copy was under concurrent gate work. The report pair, updated index and validation outputs are staged only in workspace tmp/mnemocode-aud-016/reports for later integration.",
]

checks = json.loads(json.dumps(checks).replace(str(WORKSPACE), "/home/user/Documents/bip_tools").replace(str(Path.home()), "/home/user"))

round_record = {
    "schemaVersion": 1,
    "auditId": "AUD-016",
    "auditNumber": 16,
    "date": DATE,
    "title": "MnemoCode 0.3.0 release-candidate full audit with security focus",
    "reviewer": {"name": "Kimi Code coordinator with four read-only scoped reviewers and an independent final challenge", "model": None, "reasoningEffort": None},
    "snapshot": {
        "commit": COMMIT,
        "commitComplete": True,
        "workingTree": SNAPSHOT["preflight"] + " " + SNAPSHOT["concurrentChange"],
        "sourceFingerprint": SNAPSHOT["sourceFingerprintSha256OfGitLsTreeRz"],
        "tree": SNAPSHOT["tree"],
        "nonAuditTreeFingerprint": SNAPSHOT["nonAuditTreeFingerprint"],
        "cargoLockSha256": SNAPSHOT["cargoLockSha256"],
        "fuzzCargoLockSha256": SNAPSHOT["fuzzCargoLockSha256"],
        "trackedPaths": SNAPSHOT["trackedPaths"],
        "evidence": "Local only: workspace tmp/mnemocode-aud-016/evidence; no repository evidence folder was created.",
    },
    "scope": "Whole MnemoCode snapshot at 3d6a9c6: core library, cards, embroidery, CLI and OS/relay, WASM binding/probe, xtask, fuzz workspace, vendored SSKR integration, workflows, packaging, public vectors, documents and audit harnesses. Security emphasis: secrets, untrusted parsing, process boundaries, grants, cancellation/cleanup, dependencies and release evidence. Four read-only reviewers had distinct scopes; the coordinator reproduced and adjudicated their reports. Earlier findings are a regression checklist, not a substitute for review. Public fixtures only.",
    "auditKind": "release",
    "releasePhase": "candidate",
    "verdict": "FAIL",
    "verdictReason": "The reviewed commit fails its mandatory RustSec workflow on serde_json 1.0.156 (RUSTSEC-2026-0649 and RUSTSEC-2026-0650). The correction at 18dcfe4 passes both RustSec lockfile checks, but that later commit is not the reviewed candidate and receives no release acceptance here. Additional low findings and missing release/dynamic evidence remain explicit.",
    "procedureHashes": PROCEDURE,
    "environment": SNAPSHOT["environment"],
    "checks": checks,
    "coverageLedger": coverage,
    "targetMatrix": target_matrix,
    "grants": grants,
    "findings": findings,
    "observations": [],
    "observationsText": observations,
    "remediation": remediation,
    "limitations": limitations,
    "reportStaging": "Local-only reports under tmp/mnemocode-aud-016/reports; no repository file was modified.",
    "finalReview": {"initial": "Local evidence/final-review-initial.json", "followUp": "Local evidence/final-review-followup.json", "outcome": "accepted after corrections", "verdict": "FAIL"},
}


def text(value):
    return "—" if value is None else str(value)


def cell(value):
    return text(value).replace("|", "\\|").replace("\n", " ")


def table(headers, rows):
    lines = ["| " + " | ".join(headers) + " |", "| " + " | ".join("---" for _ in headers) + " |"]
    lines.extend("| " + " | ".join(cell(value) for value in row) + " |" for row in rows)
    return lines


def command_text(command):
    if isinstance(command, list):
        return " ".join(json.dumps(part) for part in command)
    return str(command)


def markdown_report(section=False):
    top = "##" if section else "#"
    sub = "###" if section else "##"
    sub2 = "####" if section else "###"
    lines = []
    if section:
        lines.extend([f'<a id="aud-016"></a>', "", f"{top} AUD-016 — {DATE} — `{SHORT}` — FAIL", ""])
    else:
        lines.extend([f"{top} AUD-016 — {DATE} — `{SHORT}` — FAIL", ""])
    lines.extend([
        f"{sub} Release decision",
        "",
        "**FAIL** — release audit, candidate phase, full scope with incomplete execution. The exact candidate fails mandatory RustSec run 47912336526 on serde_json 1.0.156 under RUSTSEC-2026-0649 and RUSTSEC-2026-0650. AUD-016-BLD001 is verified on the later correction 18dcfe4, whose RustSec run passes both lockfiles; no release acceptance of that later candidate is inferred. Missing release-artifact and dynamic-analysis results remain gaps and are not converted into passes.",
        "",
        f"{sub} Record metadata",
        "",
        f"- **Audit number:** 16; completed {DATE} (UTC).",
        "- **Reviewer:** Kimi Code coordinator; four read-only scoped reviewers; independent final challenge. Exact model identifier and reasoning effort are unknown because the client did not retain them.",
        f"- **Reviewed commit:** `{COMMIT}`; tree `{SNAPSHOT['tree']}`; parent `488576fae27e88c1213915f5e339e2d7ff70417c`; branch `origin/draft/spc-0.4.1`.",
        f"- **Source fingerprint:** `{SNAPSHOT['sourceFingerprintSha256OfGitLsTreeRz']}` from `git ls-tree -rz`; non-audit fingerprint `{SNAPSHOT['nonAuditTreeFingerprint']}`; 707 tracked paths.",
        f"- **Working tree:** {SNAPSHOT['preflight']} {SNAPSHOT['concurrentChange']}",
        f"- **Lockfiles at the reviewed commit:** Cargo.lock `{SNAPSHOT['cargoLockSha256']}`; fuzz/Cargo.lock `{SNAPSHOT['fuzzCargoLockSha256']}`.",
        "- **Artifacts:** Exact CI source/native/WASM results are reviewed. Two identical canonical builds cover only parent 488576f. No exact-candidate canonical/release/tagged artifact was produced.",
        "- **Evidence:** Local only, workspace `tmp/mnemocode-aud-016/evidence/`; staged reports in `tmp/mnemocode-aud-016/reports/`. No repository file was changed.",
        "- **Procedure:** SHA-256 values are listed below and in the JSON `procedureHashes`.",
        "",
    ])
    lines.extend(table(["Procedure input", "SHA-256"], PROCEDURE.items()))
    lines.extend(["", f"{sub} Finding register", ""])
    lines.extend(table(["Finding ID", "Category", "Severity", "Status", "Release blocking", "Title"], [(f["id"], f["category"], f["severity"], f["status"], f["releaseBlocking"], f["title"]) for f in findings]))
    lines.extend([
        "",
        "The register above contains twelve new IDs, five carried-open earlier findings (four from AUD-015 and AUD-011-API002) and three reopened variants of earlier findings. Four earlier findings are separately verified in remediation: AUD-015-BLD001, AUD-015-BLD002, AUD-015-BLD005 and AUD-014-FUN001. AUD-011-API002 is open, not deferred.",
        "",
        f"{sub} Review evidence",
        "",
        f"{sub2} Scope and methodology",
        "",
        round_record["scope"],
        "",
        "Environment: Ubuntu 26.04.1 LTS, Linux 7.0.0-44-generic x86_64; rustc/cargo 1.100.1; nightly-2026-11-13; cargo-fuzz 0.13.2; cargo-audit 0.23.0; cargo-deny 0.20.2; wasm-bindgen 0.2.129; Docker 29.10.1. Heavy local commands used run-capped, whole-machine memory/thermal samples and external target/corpus/artifact directories. No coverage was measured.",
        "",
        f"{sub2} Coverage ledger",
        "",
    ])
    lines.extend(table(["Check ID", "Category / group", "Outcome", "Method and evidence"], [(c["checkId"], c["group"], c["outcome"], c["method"]) for c in coverage]))
    lines.extend(["", f"{sub2} Target matrix", ""])
    lines.extend(table(["Package or artifact", "Target", "Profile", "Features", "Environment", "Required", "Clippy", "Link", "Run", "Checks / evidence"], [(r["package"], r["target"], r["profile"], r["features"], r["environment"], r["required"], r["clippy"], r["link"], r["run"], r["checks"] + " Local evidence: " + r["evidence"]) for r in target_matrix]))
    lines.extend(["", f"{sub2} Checks", ""])
    lines.extend(table(["Check / command", "Outcome", "Counts / environment", "Evidence"], [(c["label"] + ": " + command_text(c["command"]), c["outcome"], c.get("counts", ""), c["evidence"] + ("; log SHA-256 " + c["logSha256"] if isinstance(c.get("logSha256"), str) else "") ) for c in checks]))
    lines.extend([
        "",
        "Initial CI log retrieval attempts while run 47912336531 was in progress exited 1 and retained the message that logs become available after completion; final completed-run logs were then captured separately. Those attempts are not product failures or passing checks.",
        "",
        f"{sub2} Separate verification of the seven open AUD-015 findings",
        "",
    ])
    seven = [r for r in remediation if r["id"].startswith("AUD-015-")]
    lines.extend(table(["Finding ID", "Status at AUD-016", "Fix commit", "Verification commit", "Evidence"], [(r["id"], r["status"], r["fixCommit"], r["verificationCommit"], r["evidence"]) for r in seven]))
    lines.extend([
        "",
        "Three findings are verified on the exact candidate. DOC001, DOC002, BLD003 and BLD004 remain open. The passing original Windows assertions do not cover the new Startup trailing-period alias, which is tracked under AUD-013-SEC005 rather than used to rewrite AUD-015-BLD002's original test result.",
        "",
        f"{sub2} Grants and mechanisms",
        "",
        "Each permission/mechanism was walked for its extra authority and order. A finding ID names a demonstrated gap; null means none was established in this audit. The table does not convert operating-system or browser compromise into a defendable boundary.",
        "",
    ])
    lines.extend(table(["Grant or mechanism", "Location", "Purpose", "Admits beyond purpose", "Narrowest form / why no narrower", "Order", "Finding"], [(g["grant"], g["location"], g["purpose"], g["admits"], g["narrowestForm"] + " " + g["whyNoNarrower"], g["order"], g["findingId"]) for g in grants]))
    lines.extend(["", f"{sub} Findings", ""])
    for f in findings:
        lines.extend([
            f"{sub2} {f['id']} — {f['severity'].capitalize()} — {f['title']}",
            "",
            f"- **Category:** {f['category']}; **status:** {f['status']}; **release blocking:** {str(f['releaseBlocking']).lower()}.",
            "- **Affected files and builds:** " + "; ".join(f["affected"]) + ".",
            "- **Reproduction:** " + f["reproduction"],
            "- **Expected behavior:** " + f["expected"],
            "- **Observed behavior:** " + f["observed"],
            "- **Impact and limits:** " + f["impact"],
            "- **Evidence:** " + f["evidence"],
            "- **Recommended fix:** " + f["recommendedFix"],
            "- **Required verification:** " + f["requiredVerification"],
        ])
        if f["fixCommit"]:
            if f.get("verificationCommit"):
                lines.append(f"- **Fix and verification:** `{f['fixCommit']}`, verified at `{f['verificationCommit']}` only for the corrected RustSec lockfile check.")
            else:
                lines.append(f"- **Fix, not verified here:** `{f['fixCommit']}`.")
        lines.append("")
    lines.extend([f"{sub} Remediation and follow-up", ""])
    lines.extend(table(["Finding ID", "Status", "Fix commit", "Verification commit", "Evidence"], [(r["id"], r["status"], r["fixCommit"], r["verificationCommit"], r["evidence"]) for r in remediation]))
    lines.extend(["", f"{sub} Informational observations and recommendations", ""])
    lines.extend(f"- {item}" for item in observations)
    lines.extend(["", f"{sub} Assessment and limitations", ""])
    lines.extend(f"- {item}" for item in limitations)
    lines.extend([
        "",
        "Independent final challenge: `final-review-initial.json` required evidence corrections; `final-review-followup.json` accepts the corrected report and the FAIL verdict. Both are local-only evidence.",
        "",
        "The practical conclusion is narrow: exact CI establishes the implemented debug/native/WASM cases, and the public probe establishes the recorded parser/API failures. It does not establish absence of other defects or readiness to publish. The reviewed candidate remains **FAIL**.",
        "",
    ])
    return "\n".join(lines)


REPORTS.mkdir(parents=True, exist_ok=True)
(REPORTS / "AUD-016.json").write_text(json.dumps(round_record, indent=2, ensure_ascii=False) + "\n")
standalone = markdown_report(False)
(REPORTS / "AUD-016.md").write_text(standalone)


def git_show(path):
    return subprocess.check_output(["git", "-C", str(REPO), "show", f"{COMMIT}:{path}"], text=True)


version = json.loads(git_show("docs/audits/json/0.3.0.json"))
version["rounds"].append(round_record)
by_id = {entry["id"]: entry for entry in version["register"]}
for r in remediation:
    f = next((f for f in findings if f["id"] == r["id"]), None)
    if r["id"] in by_id:
        entry = by_id[r["id"]]
        entry["status"] = r["status"]
        if r["fixCommit"]:
            commits = r["fixCommit"] if isinstance(r["fixCommit"], list) else [r["fixCommit"]]
            entry["fixCommits"] = commits
        entry["verificationCommit"] = r["verificationCommit"]
        entry["evidence"] = r["evidence"] + " (AUD-016)"
    elif f:
        entry = {
            "id": f["id"],
            "severity": f["severity"],
            "status": f["status"],
            "title": f["title"],
            "foundIn": {"auditId": "AUD-016", "commit": COMMIT},
            "fixCommits": [f["fixCommit"]] if f["fixCommit"] else [],
            "verificationCommit": f.get("verificationCommit"),
            "relatedIds": [],
            "evidence": f["evidence"],
        }
        version["register"].append(entry)
        by_id[entry["id"]] = entry
(REPORTS / "0.3.0.json").write_text(json.dumps(version, indent=2, ensure_ascii=False) + "\n")

full_markdown = git_show("docs/audits/0.3.0.md")
summary_updates = {
    "| [AUD-011](#aud-011) | 2026-11-26 | `10d1e31` | INCOMPLETE | 30 fixed (20 verified), 1 deferred |": "| [AUD-011](#aud-011) | 2026-11-26 | `10d1e31` | INCOMPLETE | 20 verified, 10 fixed, 1 open |",
    "| [AUD-013](#aud-013) | 2026-12-02 | `ab36967` | FAIL | All 20 fixed; 14 verified |": "| [AUD-013](#aud-013) | 2026-12-02 | `ab36967` | FAIL | 12 verified, 5 fixed, 3 open |",
    "| [AUD-014](#aud-014) | 2026-12-02 | `135b265` | INCOMPLETE | 1 deferred |": "| [AUD-014](#aud-014) | 2026-12-02 | `135b265` | INCOMPLETE | 1 verified |",
    "| [AUD-015](#aud-015) | 2026-12-02 | `55e8e8e` | FAIL | 7 open |": "| [AUD-015](#aud-015) | 2026-12-02 | `55e8e8e` | FAIL | 3 verified, 4 open |",
}
for old, new in summary_updates.items():
    assert old in full_markdown
    full_markdown = full_markdown.replace(old, new, 1)
audit_marker = summary_updates["| [AUD-015](#aud-015) | 2026-12-02 | `55e8e8e` | FAIL | 7 open |"]
audit_row = "| [AUD-016](#aud-016) | 2026-12-07 | `3d6a9c6` | FAIL | 19 open, 1 verified; 4 earlier findings verified |"
assert audit_marker in full_markdown
full_markdown = full_markdown.replace(audit_marker, audit_marker + "\n" + audit_row, 1)
for entry in version["register"]:
    if entry["foundIn"]["auditId"] == "AUD-016" or entry["id"] in {r["id"] for r in remediation}:
        row = "| {id} | {severity} | {title} | {audit} at `{commit}` | {status} | {fixes} | {verification} | {evidence} |".format(
            id=entry["id"], severity=entry["severity"], title=entry["title"], audit=entry["foundIn"]["auditId"], commit=entry["foundIn"]["commit"][:7], status=entry["status"],
            fixes=", ".join(f"`{c[:7]}`" for c in entry["fixCommits"]) if entry["fixCommits"] else "—",
            verification=f"`{entry['verificationCommit'][:7]}`" if entry["verificationCommit"] else "—", evidence=entry["evidence"],
        )
        prefix = f"| {entry['id']} |"
        if any(line.startswith(prefix) for line in full_markdown.splitlines()):
            full_markdown = "\n".join(row if line.startswith(prefix) else line for line in full_markdown.splitlines()) + "\n"
        else:
            register_anchor = "| AUD-015-BLD004 |"
            lines = full_markdown.splitlines()
            index = next(i for i, line in enumerate(lines) if line.startswith(register_anchor))
            lines.insert(index + 1, row)
            full_markdown = "\n".join(lines) + "\n"
summary_marker = "72 findings: 41 verified, 29 fixed, 2 deferred."
assert summary_marker in full_markdown
full_markdown = full_markdown.replace(summary_marker, summary_marker + "\n\nAUD-016 rechecks the seven AUD-015 findings: BLD001, BLD002 and BLD005 are verified at `3d6a9c6`; DOC001, DOC002, BLD003 and BLD004 remain open. It verifies AUD-014-FUN001, records AUD-011-API002 as open, and reopens variants of AUD-013-SEC001, SEC005 and SEC006. The new audit's own verdict is FAIL on the exact candidate's mandatory RustSec failure.", 1)
insert_before = '<a id="commits-before-the-regroup"></a>'
assert insert_before in full_markdown
full_markdown = full_markdown.replace(insert_before, markdown_report(True) + "\n" + insert_before, 1)
(REPORTS / "0.3.0.md").write_text(full_markdown)

index = git_show("docs/audits/README.md")
index_marker = "| [AUD-015](0.3.0.md#aud-015) | [0.3.0](0.3.0.md) | 2026-12-02 | `55e8e8e` | FAIL | 7 open |"
index_row = "| [AUD-016](0.3.0.md#aud-016) | [0.3.0](0.3.0.md) | 2026-12-07 | `3d6a9c6` | FAIL | 19 open, 1 verified; 4 earlier verified |"
assert index_marker in index
index = index.replace(index_marker, index_marker + "\n" + index_row, 1)
index_updates = {
    "30 fixed (20 verified), 1 deferred": "20 verified, 10 fixed, 1 open",
    "All 20 fixed; 14 verified": "12 verified, 5 fixed, 3 open",
    "| INCOMPLETE | 1 deferred |": "| INCOMPLETE | 1 verified |",
    "| FAIL | 7 open |": "| FAIL | 3 verified, 4 open |",
}
for old, new in index_updates.items():
    assert old in index
    index = index.replace(old, new, 1)
(REPORTS / "README.md").write_text(index)

print(json.dumps({"auditId": "AUD-016", "findings": len(findings), "checks": len(checks), "coverage": len(coverage), "targetRows": len(target_matrix), "register": len(version["register"]), "reports": [p.name for p in REPORTS.iterdir()]}, indent=2))
