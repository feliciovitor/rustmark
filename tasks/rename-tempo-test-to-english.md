# Task Plan: Rename `tests/tempo.rs` to English

## Overview
Rename `tests/tempo.rs` (Portuguese filename) to `tests/benchmark.rs` and update all references across documentation (`README.md`, `AGENTS.md`).

---

## Tasks

### TASK-01: Rename `tests/tempo.rs` to `tests/benchmark.rs` and update references (Status: Completed)
- **Identifier:** `TASK-01`
- **Title:** Rename `tests/tempo.rs` to `tests/benchmark.rs` and update documentation references
- **Objective:** Replace the Portuguese filename `tests/tempo.rs` with `tests/benchmark.rs` and update all references in `README.md` and `AGENTS.md`.
- **Context:** All other filenames, identifiers, and comments in the repository are in English; `tests/tempo.rs` was missed in the previous audit.
- **Scope:**
  - Rename `tests/tempo.rs` to `tests/benchmark.rs`.
  - Update references in `README.md` and `AGENTS.md` (`tests/tempo.rs` -> `tests/benchmark.rs`, `cargo test --test tempo` -> `cargo test --test benchmark`).
- **Files to Create:**
  - `tasks/rename-tempo-test-to-english.md` (this task plan)
  - `tests/benchmark.rs` (renamed from `tests/tempo.rs`)
- **Files to Delete:**
  - `tests/tempo.rs`
- **Files to Modify:**
  - `README.md`
  - `AGENTS.md`
- **Planned Implementation:**
  1. Rename `tests/tempo.rs` to `tests/benchmark.rs`. (Done)
  2. Update all 4 references in `AGENTS.md` and 2 references in `README.md`. (Done)
  3. Verify no references to `tempo` remain in the repository. (Done)
- **Dependencies:** User approval of this plan (per `AGENTS.md` Phase 2). (Approved)
- **Tests / Validation Required:**
  1. Typecheck: `cargo check --all-targets` — Passed
  2. Lint: Not available (`clippy` not installed in current toolchain)
  3. Fix: Not available (`rustfmt` / `clippy` not installed)
  4. Tests: `cargo test` — Passed (78/78 integration tests, including `tests/benchmark.rs`)
  5. Coverage: Not configured
  6. Build: `cargo build --release` — Passed
- **Acceptance Criteria:**
  - `tests/tempo.rs` no longer exists; `tests/benchmark.rs` exists and passes.
  - No references to `tempo` remain in the repository.
  - `cargo check --all-targets`, `cargo test`, and `cargo build --release` pass.
- **Completion Criteria:**
  - File renamed and references updated.
  - All applicable validations executed and passing.
  - Task plan updated and final report delivered.
