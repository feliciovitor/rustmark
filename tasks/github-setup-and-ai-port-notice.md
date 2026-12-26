# Task Plan: Initialize Git, Set Up GitHub Repository, and Document 1:1 AI Port

## Overview
Initialize Git in the project, clearly state in `README.md` (and repository description) that `rustmark` is a 1:1 port of `site-to-md` created with AI, create the GitHub repository under `feliciovitor/rustmark`, and push the code following `AGENTS.md` rules.

---

## Tasks

### TASK-01: Clearly document in `README.md` that the project is a 1:1 port made with AI (Status: Completed)
- **Identifier:** `TASK-01`
- **Title:** Add explicit 1:1 AI-assisted port notice to `README.md`
- **Objective:** Update `README.md` so it clearly states at the top (and in credits) that `rustmark` is a 1:1 port of `site-to-md` (v0.2.0) created with AI, while preserving all original credits to Dylan Feltus (Stratus Labs) and the MIT license.
- **Context:** User requested making it clear that the project is a 1:1 port made with AI. `AGENTS.md` Section 2.2 requires keeping original credits in `README.md`, `LICENSE`, and library documentation.
- **Scope:**
  - Update `README.md` introduction to explicitly state it is a 1:1 port made with AI.
  - Keep all existing usage instructions, credits, and license references intact.
- **Files to Create:**
  - `tasks/github-setup-and-ai-port-notice.md` (this task plan)
- **Files to Modify:**
  - `README.md`
- **Planned Implementation:**
  1. Edit `README.md` to clearly state that `rustmark` is a 1:1 port of `site-to-md` (v0.2.0) built with AI.
  2. Run validation checks (`cargo check --all-targets`, `cargo test`, `cargo build --release`).
- **Dependencies:** User approval of this plan (per `AGENTS.md` Phase 2).
- **Tests / Validation Required:**
  1. Typecheck: `cargo check --all-targets`
  2. Lint/Fix: Not available (`clippy`/`rustfmt` not installed)
  3. Tests: `cargo test`
  4. Coverage: Not configured
  5. Build: `cargo build --release`
- **Acceptance Criteria:**
  - `README.md` clearly states that `rustmark` is a 1:1 port of `site-to-md` made with AI.
  - Original credits and MIT license notice remain intact.
  - All checks and tests pass.
- **Completion Criteria:**
  - `README.md` updated, validated, and approved by user before proceeding to `TASK-02`.

---

### TASK-02: Initialize Git, create `dev` branch, create GitHub repo, and push (Status: Completed)
- **Identifier:** `TASK-02`
- **Title:** Initialize Git repository on `dev` branch and push to GitHub (`feliciovitor/rustmark`)
- **Objective:** Initialize Git, commit all project files on the `dev` branch using Conventional Commits, create the `feliciovitor/rustmark` repository on GitHub, and push `dev` to `origin`.
- **Context:** The workspace currently has no `.git` directory. `AGENTS.md` Section 3.1 forbids committing directly to `main` and requires all agent commits to be on `dev` using Conventional Commits.
- **Scope:**
  - Run `git init -b dev`.
  - Verify `.gitignore` excludes `target/` and `*-md/`.
  - Stage and commit all project files on `dev` with Conventional Commits (`chore(repo): initialize rustmark repository on dev branch`).
  - Create `feliciovitor/rustmark` on GitHub via `gh repo create` with the user-selected visibility (public or private) and a clear description noting it is a 1:1 AI port of `site-to-md`.
  - Push `dev` to `origin`.
- **Files to Create:**
  - `.git/` (Git repository metadata)
- **Files to Modify:**
  - None (unless `.gitignore` needs adjustments)
- **Planned Implementation:**
  1. Initialize Git with `dev` as the branch (`git init -b dev`).
  2. Verify `git status` shows no ignored artifacts (`target/`, `*-md/`).
  3. Commit on `dev` using Conventional Commits.
  4. Create `feliciovitor/rustmark` via `gh repo create` and push `dev`.
- **Dependencies:** Completion of `TASK-01`, user confirmation of repository visibility (public/private), and explicit user approval to execute `TASK-02`.
- **Tests / Validation Required:**
  - `git status` clean after commit.
  - `git log -n 1` shows Conventional Commit on `dev`.
  - `gh repo view feliciovitor/rustmark` confirms repository exists and `dev` is pushed.
- **Acceptance Criteria:**
  - Git initialized with commits exclusively on `dev` (no direct commits on `main`).
  - Repository `feliciovitor/rustmark` created on GitHub and `dev` pushed.
  - Repository description and `README.md` clearly state it is a 1:1 port made with AI.
- **Completion Criteria:**
  - Repository live on GitHub and `tasks/github-setup-and-ai-port-notice.md` updated.
