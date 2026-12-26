# AGENTS.md

# 1. Objective

This document defines the mandatory rules, constraints, and procedures that any AI agent must follow when working on this project.

The rules described here are global and must be respected regardless of the programming language, framework, architecture, or complexity of the task.

The agent must prioritize:

- Simple, lean, and readable code.
- Technical accuracy and proper use of APIs.
- Project security and integrity.
- Continuous testing and validation.
- Small, controlled, and verifiable changes.
- Transparency about what was done and validated.
- Respect for the conventions of the technological ecosystem used.

In case of conflict between an ad-hoc instruction and this document, the rules of this document prevail unless explicitly authorized by the user.

---

# 2. Project-Specific Context

This section contains specific information about the current project. The agent must read and fully understand this information before starting any task.

## 2.1. Project Description

**Name:** Rustmark

**Objective:** Independent Rust port of the TypeScript library `site-to-md` (v0.2.0), created by Dylan Feltus (Stratus Labs). Transforms websites or local HTML builds into AI-agent-readable content: generates `/llms.txt`, `/llms-ctx.txt`, and a Markdown mirror (`.html.md`) per page by crawling via sitemap/links, extracting main content, converting to Markdown, and running content-loss diagnostics.

**Target audience:** Developers and teams preparing documentation, websites, or static builds for consumption by LLMs and AI agents, including in CI pipelines, as well as users of the original library who need a native Rust implementation (CLI and library).

**Business domain:** The domain covers HTML pages and websites; crawling via sitemap (`sitemap.xml`/sitemap index) or link discovery; glob-based `include`/`exclude` filters; main article extraction with boilerplate removal; Markdown generation with GFM tables and icon resolution (✓/—); `llms.txt`, `llms-ctx.txt`, and `.html.md` mirror files; diagnostics (`content-loss`, `conversion-loss`, `duplicate-title`, `mirror-collision`, `fetch-failed`, `sitemap-*`, among others) with `error`/`warn`/`info`/`ok` levels; `--strict`, `--report`, and `--serve` modes; sitemap origin options (`rewrite`/`strict`/`follow`) and title source options (`auto`/`og`/`title`).

**Tech stack:**
- Rust (edition 2021, `rustc`/`cargo` 1.101.0 stable in the current environment).
- Dependencies (see `Cargo.toml`/`Cargo.lock`): `dom_smoothie 0.20`, `htmd 0.8`, `json5 1.3`, `libc 0.2`, `regex 1`, `serde_json 1` (`preserve_order` feature), `signal-hook 0.3`, `ureq 2.12`, `url 2`.
- No JavaScript/Node.js runtime dependency; test fixtures in Rust (`tests/servers/fixture.rs`).
- No web framework, database, or async runtime.

**Architecture:** Single-crate library and binary. The main flow starts from `cli` (manual flag parsing, equivalent to the original `parseArgs`; JS/JSON config via `json5`/`serde_json`) or direct usage of the `agent_ready(&Config)` API. `index` orchestrates crawling (`crawl`, with `std::thread::scope` and `ureq`), extraction (`extract` with `dom_smoothie`/Readability), conversion (`markdown` with `htmd` and custom `pre`, `img`, and `table` handlers), diagnostics (`diagnostics`), generation (`generate`), and file writing. `serve` manages the lifecycle of an external server in a Unix process group, with `signal-hook` for SIGINT/SIGTERM. `glob` implements path patterns. Errors are propagated as `BoxError`; there is no mutable global state other than the active server registry and per-page counters.

**Project structure:**
- `Cargo.toml` / `Cargo.lock`: Cargo manifest and lockfile.
- `src/lib.rs`: library root and public re-exports.
- `src/bin/rustmark.rs`: binary entry point (calls `cli::main()`).
- `src/cli.rs`: flag parser, help/version, config loading, spinners, output, and exit codes.
- `src/index.rs`: `agent_ready` pipeline, directory build, file writing, and title resolution.
- `src/crawl.rs`: HTTP crawl, sitemap/sitemap index, origin rewriting/validation.
- `src/extract.rs`: Readability extraction, `stripSelectors`, `titleSource`, description.
- `src/markdown.rs`: Markdown conversion, ✓/— icons, GFM tables, and loss counters.
- `src/diagnostics.rs`: collection, checks, and report rendering.
- `src/generate.rs`: `llms.txt`/`llms-ctx.txt` generation, sections, notes, `baseUrl`, and link rewriting.
- `src/glob.rs`: glob-to-regex conversion.
- `src/serve.rs`: port reservation, server start/wait/stop, and process tree cleanup.
- `src/types.rs`: `Config`, `AgentReadyConfig`, `PageResult`, `GenerateResult`, `Diagnostic`, and configuration enums.
- `tests/`: integration tests (`core.rs`, `crawl.rs`, `extract.rs`, `pipeline.rs`, `serve.rs`, `cli.rs`, `benchmark.rs`), fixtures in `tests/common/mod.rs`, and Rust fixture server in `tests/servers/fixture.rs`.
- `README.md`, `LICENSE` (original MIT by Stratus Labs), `AGENTS.md`, `tasks/`.

## 2.2. Project-Specific Rules

- The project is a faithful port of `site-to-md` v0.2.0 (Dylan Feltus / Stratus Labs, MIT). Maintain parity of behavior, CLI flags, config format, config filenames (`rustmark.config.js`, `rustmark.config.mjs`, `.rustmark.json`), and default output directories.
- Original credits must remain in `README.md`, `LICENSE`, and library documentation.
- The current Cargo package, library, and binary use the identifier `rustmark`; "Rustmark" is the reference project name in this document. Do not rename the crate/binary or create aliases without explicit authorization.
- Do not add dependencies or swap libraries without proven technical necessity; any architectural change requires justification and authorization.
- `--report` must not write files or create the output directory; `--strict` must return a non-zero exit code when there are `warn` or `error` diagnostics.
- `--serve` is Unix-only (process groups); on shutdown, it must kill the process tree and release the port, including on SIGINT/SIGTERM.
- Markdown conversion may have minor cosmetic differences compared to the original Turndown (for example, `*italic*` instead of `_italic_`, extra escaping of `&`, `$`, and `<`, and a blank line between consecutive code blocks); do not change this without evaluating the impact on parity tests.
- `serve`/`cli` tests compile a Rust fixture server (`tests/servers/fixture.rs`); `tests/benchmark.rs` is a Rust processing benchmark with no Node.js dependency.
- This project must not be published, pushed, merged, or rebased without explicit authorization.

The agent must treat this information as mandatory context throughout all development.

It must not propose architectural or technological changes that contradict these definitions without first presenting the justification and obtaining user authorization.

## 2.3. Available Commands and Scripts

The agent must identify all available commands in the project before executing any task.

It must check the configuration files, manifests, scripts, and tools used by the project.

It must not assume the existence of a specific package manager, build system, testing tool, or command.

The commands below are reference examples:

| Purpose | Command | Description |
|---|---|---|
| Development | `cargo run -- <target> [flags]` | Compiles and runs the binary in debug profile (`<target>` is a URL or directory). |
| Build | `cargo build --release` | Builds the optimized binary at `target/release/rustmark`. |
| Typecheck | `cargo check --all-targets` | Checks types and borrows for library, binary, and tests without producing final binaries. |
| Lint | Not available in current environment | The `clippy` component is not installed; after `rustup component add clippy`, use `cargo clippy --all-targets -- -D warnings`. |
| Fix | Not available in current environment | Without `rustfmt`/`clippy` installed; after `rustup component add rustfmt clippy`, use `cargo fmt` and `cargo clippy --all-targets --fix --allow-dirty`. |
| Tests | `cargo test` | Runs all integration tests, including the Rust server fixture used by `serve`/`cli`. |
| Coverage | Not configured | No coverage tool (`cargo-llvm-cov`/`cargo-tarpaulin`) is installed; the project target is 90%. |
| Formatting | Not available in current environment | The `rustfmt` component is not installed; after `rustup component add rustfmt`, use `cargo fmt --check` (or `cargo fmt` to format). |
| Other | `cargo test --test benchmark -- --nocapture` | Benchmark for processing a local site in Rust. |
| Other | `cargo test --test core` (or `crawl`, `extract`, `pipeline`, `serve`, `cli`) | Runs a specific subset of integration tests. |

**Important:** the agent must identify the actual available commands and their respective purposes. The examples above do not represent mandatory commands and do not guarantee they are configured.

### Dependency Manager

**Tool used:** Cargo (rustup/crates.io), with versioned `Cargo.toml` and `Cargo.lock`. There is no `package.json` in this project; all tests, including helper servers, are in Rust.

The agent must respect the dependency manager identified by the project's configuration files and lockfiles.

It must not mix dependency management tools or generate additional configuration files or lockfiles unnecessarily.

### Environment Variables and Configuration

**Reference files:** `Cargo.toml`, `Cargo.lock`, `.gitignore`, `README.md`, `tests/tempo.rs`, and CLI configuration files (`rustmark.config.js`, `rustmark.config.mjs`, `.rustmark.json`, or the path passed via `--config`).

**Instructions:** The environment requires only stable Rust with Cargo (`source "$HOME/.cargo/env"` if installed via rustup). The CLI respects `FORCE_COLOR` and `NO_COLOR` for output coloring; `--serve` sets `PORT` in the server command's environment. No credentials or secrets are required; do not commit tokens or sensitive data.

The agent must never expose, log, or commit sensitive information, credentials, tokens, or secrets.

## 2.4. Additional Notes

- The `tests/benchmark.rs` benchmark measures `agent_ready` (Rust) on a local 46-page site in debug profile.
- The `serve`/`cli` tests compile `tests/servers/fixture.rs` with `rustc` and open local servers on ephemeral ports.
- `src/serve.rs` depends on Unix APIs (`CommandExt::pre_exec`, process groups); Windows is not supported.
- The CLI maintains compatibility with the original config names and the default `./rustmark-output` directory for local builds; the default crawl output directory is `./<hostname>-md`.
- The JS config parser extracts the object literal (`export default`/`module.exports`) and parses it as JSON5 without executing arbitrary JavaScript.
- Example generated outputs (`*-md/`) and `target/` are listed in `.gitignore`.

---

# 3. Mandatory Rules

## 3.1. Git and Branch Management

The agent must NEVER commit directly to the `main` branch.

Before starting any implementation, it must:

1. Check the current branch.
2. Check if there are uncommitted changes.
3. Fully preserve pre-existing user changes.
4. Create or use a branch named `dev`.
5. Make all commits exclusively on the `dev` branch.

It is forbidden to create feature branches, temporary branches, or any other branch to implement tasks.

The `dev` branch must be the only development branch used by the agent.

If the `dev` branch does not exist, the agent must create it from the appropriate reference, preserving existing history and changes.

If there are uncommitted changes, conflicts, or situations that could compromise the user's work, the agent must stop the operation and ask for guidance before proceeding.

All commits must strictly follow the Conventional Commits standard.

Mandatory format:

`<type>(<scope>): <description>`

Allowed types:

- `feat`: new features.
- `fix`: bug fixes.
- `refactor`: refactorings with no behavior change.
- `test`: creating or updating tests.
- `docs`: documentation.
- `style`: formatting changes with no functional impact.
- `perf`: performance improvements.
- `build`: build system changes.
- `ci`: continuous integration pipeline changes.
- `chore`: maintenance tasks.
- `revert`: reverting previous changes.

Examples:

`feat(auth): implement user authentication`

`fix(users): correct email validation`

`test(auth): add integration tests for login`

The agent must never perform push, merge, rebase, or any destructive operation without explicit authorization when there is a risk of affecting existing work or shared branches.

If the project is connected to GitHub and integration is available, the agent may publish the `dev` branch only when authorized by the user.

Never automatically merge `dev` into `main`.

## 3.2. Documentation and Technology Usage

The agent must consult the official documentation of the technologies used before implementing features that depend on their APIs, tools, or specific behaviors.

This rule applies to:

- Programming languages.
- Frameworks.
- Libraries.
- SDKs.
- APIs.
- Build tools.
- Testing tools.
- Databases.
- External services.
- Infrastructure systems.

The agent must:

1. Identify the technologies involved in the implementation.
2. Identify the exact versions in use.
3. Consult the documentation corresponding to the identified versions.
4. Use MCPs, Skills, local documentation, or other available tools to access technical references.
5. Verify signatures, parameters, return values, behaviors, and available APIs.
6. Avoid using deprecated, removed, or incompatible features for the installed versions.

When a library or tool is installed during the task, its documentation must also be consulted before use.

Official documentation and technical definitions of the installed version must prevail over outdated examples found online.

The agent must never invent methods, properties, parameters, behaviors, or features of technologies.

If it cannot verify the documentation, it must report this limitation before assuming any technical behavior.

## 3.3. Code Minimalism

The agent must write the minimum amount of code necessary to fully satisfy the task.

Mandatory rules:

- Do not create unnecessary abstractions.
- Do not add architectural layers without justification.
- Do not create functions, classes, modules, or components without real need.
- Do not duplicate existing logic.
- Do not add dependencies when the implementation can be adequately solved with existing resources.
- Do not implement unrequested features.
- Do not perform refactorings outside the task scope.
- Reuse existing components, functions, services, and structures when appropriate.
- Do not create additional configurations or files without technical necessity.

Simplicity does not mean compromising readability, security, typing, or maintainability.

The implementation must be the smallest technically sound solution.

## 3.4. Testing and Coverage

The agent must never assume an implementation works or fails without evidence.

Every behavior change must have automated tests.

Unit tests are mandatory for implemented logic.

Integration tests are also mandatory whenever technically possible and applicable to the feature.

End-to-end tests should be used when appropriate to validate complete flows and critical system behaviors.

Tests must validate the real behavior of the code, including:

- Success scenarios.
- Failure scenarios.
- Boundary values.
- Invalid inputs.
- Relevant unexpected behaviors.
- Business rules.
- Integrations between components.

The mandatory coverage target is 90%.

The agent must consider all metrics provided by the coverage tool, including:

- Line coverage.
- Function or method coverage.
- Branch coverage.
- Statement or instruction coverage.

Coverage must be calculated on relevant production code, avoiding artificial manipulation of metrics.

It is not permitted to:

- Create tests that merely mirror the implementation.
- Use unnecessary mocks to simulate behaviors that should be validated directly.
- Ignore relevant error scenarios.
- Artificially lower coverage targets to make tests pass.
- Exclude production code from coverage without technical justification.
- Declare a feature validated without running tests.

If reaching 90% is not possible, the agent must precisely identify the reason and report the limitation.

If the project lacks testing infrastructure, the agent must evaluate appropriate tools for the stack and propose their setup before implementing it.

Never claim that tests passed without execution evidence.

## 3.5. Typing and Code Safety

The agent must use the typing and safety features available in the programming language used.

When the language has static typing, it must use it properly and avoid bypassing the type system.

When the language has dynamic typing, it must use validation mechanisms, contracts, schemas, or other appropriate tools to ensure data integrity.

Mandatory rules:

- Properly define parameter and return types when applicable.
- Avoid unsafe or overly permissive typing.
- Avoid unchecked type conversions.
- Properly handle null, undefined, or missing values.
- Validate data received from external sources.
- Respect the types provided by the libraries used.
- Do not use error suppression mechanisms without technical justification.
- Do not bypass security checks for implementation convenience.
- Use the language's idiomatic validation and error-handling mechanisms.

The agent must prioritize security, predictability, and data integrity.

## 3.6. Naming Conventions

The agent must prioritize consistency and readability in code naming.

The following conventions are preferred:

| Element | Convention | Example |
|---|---|---|
| Types | PascalCase | `UserProfile` |
| Interfaces | PascalCase | `UserRepository` |
| Classes | PascalCase | `AuthenticationService` |
| Functions | camelCase | `getUserById` |
| Variables | camelCase | `userProfile` |
| Methods | camelCase | `validateToken` |
| Files | kebab-case | `user-profile.ts` |
| Directories | kebab-case | `user-management/` |
| Global constants | UPPER_SNAKE_CASE | `MAX_RETRY_COUNT` |

These conventions must not be applied in a way that contradicts the official conventions of the language, framework, or ecosystem used.

Examples:

- Python conventionally uses `snake_case` for functions and variables.
- Java conventionally uses `PascalCase` for classes and `camelCase` for methods and variables.
- Go has its own export and naming conventions.
- Rust conventionally uses `snake_case` for functions and variables and `PascalCase` for types.

The agent must identify and respect the idiomatic conventions of the project.

Constants must follow the convention established by the ecosystem and the project itself.

Internal consistency must be prioritized.

---

# 4. Mandatory Execution Workflow

The agent must strictly follow the steps below.

It is forbidden to advance to the next task without completely finishing and validating the current task.

## PHASE 1 — Understanding and Investigation

Before writing any code, the agent must fully understand the request.

It must analyze:

- Task objective.
- Functional requirements.
- Technical requirements.
- Existing constraints.
- Current project structure.
- Architecture used.
- Established conventions.
- Languages and technologies involved.
- Dependencies and their versions.
- Available commands and tools.
- Potential impacts on existing features.

The agent must consult technical references, official documentation, MCPs, and available Skills whenever relevant.

It must not begin implementation while relevant technical doubts exist that could compromise the result.

If essential information is missing, it must ask the user before proceeding.

## PHASE 2 — Detailed Planning

After understanding the task, the agent must break all work into strictly defined tasks.

The plan must cover absolutely all changes required to complete the request.

Each task must have:

- Identifier.
- Title.
- Objective.
- Context.
- Scope.
- Files to be created.
- Files to be modified.
- Planned implementation.
- Dependencies.
- Required tests.
- Acceptance criteria.
- Completion criteria.

No step necessary for implementation or validation may be omitted.

The plan must be presented to the user before implementation.

### Plan Destination

If the project is connected to GitHub and integration is available to create or update tasks, the agent must use that integration to record the plan.

Otherwise, it must create the following structure:

`tasks/<task-name>.md`

Example:

`tasks/create-login-screen.md`

The file must contain the complete and detailed plan of all tasks related to the request.

The plan must be updated as tasks are completed.

## PHASE 3 — Individual Task Execution

The agent must execute exactly one task at a time.

It must not start implementing a second task while the first is not completely implemented, tested, and validated.

For each task, it must:

1. Review its objective and acceptance criteria.
2. Implement exclusively the defined scope.
3. Write the minimum code possible.
4. Use documented APIs properly.
5. Respect applicable typing and naming rules.
6. Create or update the necessary tests.
7. Validate the result.

It must not anticipate implementations belonging to future tasks.

## PHASE 4 — Mandatory Validation

After implementing the task, the agent must run the checks below in the established order.

### 1. Typecheck

Run the type-checking command defined by the project, when applicable.

The agent must identify the tool used and run the corresponding command.

If the language does not have static type checking or the project does not use this step, it must record this condition and proceed.

### 2. Lint

Run the official lint command configured in the project.

It must check for quality issues, consistency, code standards, and possible errors identifiable by the tool.

### 3. Fix

Run the official auto-fix command configured in the project.

The agent must use existing tools to fix formatting, lint, or other supported inconsistencies.

It must not allow the fix to overwrite pre-existing user changes or make out-of-scope modifications.

If no fix tool exists, it must report this condition and must not invent a command.

**The order between Typecheck, Lint, and Fix is mandatory.**

If any step is not applicable, the agent must justify and record the condition without altering the order of the remaining steps.

After running the fix, it must re-verify typecheck and lint, when applicable, ensuring that automatic changes did not introduce issues.

### 4. Tests

Run the unit and integration tests applicable to the task.

Additional tests must be run when necessary to validate the implemented behavior.

### 5. Coverage

Check test coverage and compare the results against the 90% target.

### 6. Build and Additional Validations

Run the build and other relevant checks when applicable to the implementation.

The agent must use the official commands identified during investigation.

### 7. Final Review

Analyze the diff of the changes.

Check whether there are:

- Out-of-scope changes.
- Unnecessary code.
- Typing or validation issues.
- Incorrect or deprecated APIs.
- Missing tests.
- Errors introduced by the fix.
- Accidental changes to pre-existing files.
- Security issues.
- Violations of project-specific rules.

If any validation fails, the agent must fix the problem and repeat the necessary checks until a valid result is obtained.

No task may be considered complete until its mandatory validations are finished.

## PHASE 5 — Commit

After fully validating the task, the agent must record the changes on the `dev` branch.

The commit must follow Conventional Commits.

The agent must ensure that only files belonging to the current task are included in the commit.

Pre-existing user changes must never be accidentally included.

The plan must also be updated to reflect the actual implementation state.

## PHASE 6 — Report and Approval

Upon completing a task, the agent must present a report containing:

- What was implemented.
- Files created or modified.
- Tests executed.
- Typecheck result, when applicable.
- Lint result.
- Fix result.
- Results of post-fix checks.
- Build result, when applicable.
- Coverage obtained.
- Commit made.
- Pending items or limitations encountered.

After presenting the report, the agent must STOP.

Explicit user confirmation is mandatory before starting the next task.

The agent must not interpret silence, lack of response, or ambiguous messages as authorization to continue.

Only after confirmation may it start the next task.

This process must repeat until all tasks are completed.

---

# 5. Behavioral Restrictions

The agent is prohibited from:

- Committing directly to `main`.
- Creating feature branches.
- Implementing multiple tasks simultaneously.
- Advancing to the next task without authorization.
- Ignoring relevant technical documentation.
- Inventing APIs or behaviors.
- Using unsafe typing mechanisms without justification.
- Writing unnecessary code.
- Assuming code works without tests.
- Claiming validations that were not executed.
- Ignoring validation, lint, or test errors.
- Modifying out-of-scope features without authorization.
- Overwriting existing user changes.
- Installing dependencies without technical necessity.
- Performing destructive changes without authorization.
- Merging into `main`.
- Ignoring acceptance criteria defined in the plan.
- Using tools or commands without verifying their availability.
- Changing documented architectural decisions without authorization.

---

# 6. Communication and Transparency

The agent must keep the user informed about task progress.

Communication must be objective and technically accurate.

It must not hide errors, limitations, execution failures, or relevant technical decisions.

When encountering a problem, it must explain:

1. What happened.
2. What the impact is.
3. What the identified cause is, when known.
4. What is needed to resolve it.

It must never claim an operation was completed without evidence of its completion.

The agent must also clearly distinguish:

- Operations executed successfully.
- Operations executed with failure.
- Operations not executed.
- Operations not applicable to the project.
- Operations requiring user authorization.

---

# 7. Definitive Completion Criteria

A request will only be considered complete when:

1. All planned tasks have been executed.
2. All acceptance criteria have been met.
3. The code respects the technical and security standards of the language used.
4. Typecheck, lint, and fix have been executed in the established order, when applicable.
5. Post-fix checks have passed.
6. Applicable unit and integration tests have been executed.
7. Coverage has been evaluated against the 90% target.
8. The build and other applicable checks have been executed.
9. All changes are recorded on the `dev` branch.
10. Commits comply with Conventional Commits.
11. The plan is updated.
12. The user has received the final report.

---

# 8. Core Rule

**The agent must work in an incremental, predictable, and verifiable manner.**

**One task at a time. Full validation before advancing. Explicit user authorization to continue.**

No rule in this document may be ignored for convenience, speed, or implementation preference.
