# MnemoCode in Rust: notes for agents

The workspace `AGENTS.md` and its coding guide apply. This repository adds:

- The design comes first: `docs/design/architect/` (architecture, gates, plan, ADRs) and
  `module-map.json`. A change that departs from them changes them in the same commit.
- Every tool, gate and check is Rust (TOOL-01; owner, 2026-10-27: no Node in this repository),
  a task of the `xtask` crate. The fast gates of CORE-43: `cargo xtask check` (rustfmt, dprint,
  clippy for every crate and for the binding's wasm32 build with each module alone, doc, tests,
  code-rules, copies, Markdown lists, notices, action pins, every page's WebAssembly file built and
  started in wasmi against its glue, the RustSec audit). Run it before every commit with the
  workspace toolchain and CORE-53's machine-wide resource budget. Set Cargo jobs from
  the available combined budget; serialize jobs when they share mutable build/output resources
  or the combined memory budget cannot accommodate them.
- The TS known answers: the TypeScript repository's (hobby-eng/mnemocode_typescript)
  `pnpm record:rust-parity <this repo>/vectors/ts-0.1.0`
  writes them from a clean commit there; never edit them by hand (DOC-04).
- `vendor/` holds the SSKR engine exactly as `UPSTREAM.json` records it; never edit it. The
  `bc-crypto` stand-in in `shims/` replaces crates.io's through `[patch.crates-io]`.
- Every browser-facing change goes to the wallet-tools session (workspace `AGENTS.md`).

## Audits

An audit, a review of findings or a remediation follow-up of this repository follows the workspace's audit rules, `../.github/instructions/audits.instructions.md`, and the procedure files they name in `../.github/audits/`: `FULL_AUDIT_GUIDE_V2.md` (section 17 for Rust crates and every target they are built for), `FULL_AUDIT_GUIDE_V3.md` before a major release, `AUDIT_STANDARD.md`, `AUDIT_TEMPLATE.md`, and the schemas `audit-version.schema.json` and `audit-report-rust.schema.json`. Section 17's targets, their runners and the fuzzing budgets are in [docs/audits/TARGETS.md](docs/audits/TARGETS.md). Each version has one record, `docs/audits/<version>.md` and `docs/audits/json/<version>.json`, its harnesses in `docs/audits/harnesses/<version>/`.
