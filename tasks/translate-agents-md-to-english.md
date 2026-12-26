# Task Plan: Translate All Project Files and Comments to English

## Overview
Audit the entire repository for non-English content (files, comments, docstrings, and strings) and ensure all project files are written in English while strictly following the rules in `AGENTS.md`.

### Investigation Findings
- All Rust source files (`src/*.rs`, `src/bin/rustmark.rs`) and integration tests (`tests/*.rs`, `tests/common/mod.rs`, `tests/servers/fixture.rs`) are already in English.
- `Cargo.toml`, `README.md`, `LICENSE`, and `.gitignore` are already in English.
- `AGENTS.md` (622 lines) is currently written in Portuguese and is the only non-English file in the repository.
- Note: The workspace is not a Git repository (`git status` reports `not a git repository`), so Git branch/commit steps (`dev` branch, Conventional Commits) cannot be executed in this environment.

---

## Tasks

### TASK-01: Translate `AGENTS.md` to English (Status: Completed)
- **Identifier:** `TASK-01`
- **Title:** Translate `AGENTS.md` from Portuguese to English
- **Objective:** Translate all sections, rules, tables, examples, and instructions in `AGENTS.md` into clear, accurate English without altering any rules, constraints, project context, or technical details.
- **Context:** `AGENTS.md` is the only file in the repository not in English. Preserving every rule and detail faithfully is critical because agents follow it strictly.
- **Scope:**
  - Translate sections 1 through 8 of `AGENTS.md` into English.
  - Keep all code identifiers, file paths, command examples, crate/binary names (`rustmark`), dependency versions, and Conventional Commits examples intact.
  - Do not modify any Rust source files, tests, `Cargo.toml`, or `README.md` (already in English).
- **Files to Create:**
  - `tasks/translate-agents-md-to-english.md` (this task plan)
- **Files to Modify:**
  - `AGENTS.md`
- **Planned Implementation:**
  1. Translate `AGENTS.md` section by section from Portuguese to English, preserving Markdown structure, headings, tables, and formatting. (Done)
  2. Verify no Portuguese text or accented non-English prose remains in `AGENTS.md` or any other repository file. (Done: 0 accented lines across all files)
- **Dependencies:** User approval of this plan (per `AGENTS.md` Phase 2). (Approved)
- **Tests / Validation Required:**
  1. Typecheck: `cargo check --all-targets` — Passed
  2. Lint: Not available (`clippy` not installed in current toolchain)
  3. Fix: Not available (`rustfmt` / `clippy` not installed)
  4. Tests: `cargo test` — Passed (78/78 integration tests)
  5. Coverage: Not configured (`cargo-llvm-cov` / `cargo-tarpaulin` not installed)
  6. Build: `cargo build --release` — Passed
  7. Final check: Scan all repository files (excluding `target/` and `Cargo.lock`) to confirm no non-English text or comments remain. — Passed (0 accented lines)
- **Acceptance Criteria:**
  - `AGENTS.md` is completely in English with 100% fidelity to the original rules, constraints, and project context.
  - No non-English text or comments exist in any repository file.
  - `cargo check --all-targets`, `cargo test`, and `cargo build --release` pass.
- **Completion Criteria:**
  - `AGENTS.md` updated and verified.
  - All applicable validation steps executed and reported.
  - `tasks/translate-agents-md-to-english.md` updated with final status.
  - Final report delivered to the user.
