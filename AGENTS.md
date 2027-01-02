# AGENTS.md — Injezly Cafe Rust Engineering Constitution

**MANDATORY FOR EVERY AI MODEL & DEVELOPER WORKING ON THIS REPOSITORY.**
Before editing any file, read this constitution and inspect [`docs/PROGRESS.md`](docs/PROGRESS.md) to know the latest shipped version, open branch state, and active stage.

---

## 1. Repository Boundaries & Non-Negotiable Red Lines

1. **Active workspace ONLY:** All edits happen inside `c:\xampp\htdocs\injezly_cafe_rust` (`ABDO-TECK/injezly-cafe-rust`).
   - **NEVER** modify `c:\xampp\htdocs\injezly_cafe_laravel` (reference legacy app only) or `design-reference/Injezly-Industrial-Pro/` (visual token baseline).
2. **Runtime SQLx ONLY:** Always use `sqlx::query`, `sqlx::query_as`, and `sqlx::query_scalar`. **NEVER** use compile-time `sqlx::query!` / `sqlx::query_as!` macros (builds & tests must work offline without `DATABASE_URL` at compile time).
3. **CI is the source of truth for Rust & Security:** Local Windows dev machines may not have `rustc`/`cargo` installed. After verifying frontend locally (`npm run typecheck`, `npm run build`, and `npm audit --omit=dev --audit-level=high` in `web/`), **push to `main` and wait for GitHub Actions `CI` to pass 100% across all 4 jobs** (`Frontend`, `Tauri v2 Desktop Check`, `Rust Workspace + PostgreSQL Tests` including `cargo fmt --all -- --check` and `clippy -- -D warnings`, and `Security & Dependency Audit` including `npm audit` + `cargo audit`).
   - **NEVER tag or release before `CI` on `main` is 100% green.**
4. **Beta-First Release Rule & Post-Stable Channels (`ALWAYS`):** Every bug fix or new feature — **even when a `stable` version (`v1.0.0+`) is already live in production** — MUST ship to the **`beta` channel (`vX.Y.Z-beta.N`) FIRST**, including:
   - Incremental Binary Delta patch (`Injezly-Cafe-delta-*.injzpatch`)
   - Slim app archive (`Injezly-Cafe-*-app-files.zip`)
   - Full standalone Windows installer (`Injezly-Cafe-*-Windows-x64-Setup.exe`)
   - Updated `update-manifest.json` & `SHA256SUMS.txt`
   - **Channel Switching & No-Downgrade Rule (`resolve_channel_manifests`):** Both `beta` and `stable` only offer releases strictly greater than the installed version (`candidate > current`). No automatic downgrade from `v1.0.0` back to older `v0.2.0-beta.*` releases is allowed (protects PostgreSQL migrations & data). After `v1.0.0`, every new test release MUST be numbered higher (`v1.0.1-beta.1` for fixes, `v1.1.0-beta.1` for features). Once matching `stable` ships, `beta` users see the one-click `stable_migration_available` upgrade banner.
   Promotion to `stable` (`vX.Y.Z`) happens **only after explicit verification/approval on `beta`**.
5. **Secrets & Customer Data Protection:**
   - **NEVER** commit `.env`, GitHub PATs, signing keys, or database dumps.
   - **NEVER** let update/patching scripts touch customer data directories or state: `pgsql/`, `pgdata/`, `backups/`, `updates/`, `.env`, `unins000.exe`, `unins000.dat`.
6. **Repository Sync Rule:** Always keep local `main` and `origin/main` 100% synchronized (`git status` clean, `HEAD == origin/main`) and keep `docs/PROGRESS.md` accurate at the end of every shipped change.
7. **Evidence-Only Reporting:** Never claim a test, CI run, or release passed unless directly verified in tool/command output after your final edit.
8. **Zero-Regression Guarantee:** No bug fix or new feature may break any existing working capability, API contract, HTTP status code (e.g., `422` vs `403`), saved setting/migration, role permission (`owner`, `branch_manager`, `cashier`, `waiter`, `kitchen`), `RTL`/`LTR` view, `Dark`/`Light` theme, printed layout, or desktop/LAN startup/shutdown. Always perform a pre-edit blast-radius check and post-edit regression matrix (`.agents/skills/non-regression-verification/SKILL.md`).
9. **Permanent Load, Resilience & Security-Hardening Gate:** Every bug fix or new feature MUST add **permanent automated tests** (never throwaway) covering: (a) functional, boundary, financial-invariant & non-regression checks (`stageN` + `resilience-and-property-testing`), (b) **performance, concurrency & load/stress tests** (`tokio::task::JoinSet` + `k6` `tests/load/pos_stress.js` / `.github/workflows/load-test.yml`), and (c) **security & adversarial vulnerability hunting** (`security-audit` + `adversarial-security-testing`, RBAC/`branch_id` IDOR, parameterized SQLx, HTML `escape_html` XSS, `csv_cell`, `raw_device`, SSRF, Zip-Slip/Zip-Bomb, diagnostics redaction, `Ed25519`, `npm audit` + `cargo audit`) — with **mandatory root-cause remediation & hardening using the best engineering solution** for every discovered security flaw before release.
10. **Tech Currency (`Context7`):** Verify pinned versions in `Cargo.toml` / `web/package.json` and consult `Context7` (`resolve-library-id` + `query-docs`) or official upstream docs before adopting new/changed APIs or upgrading dependencies.

---

## 2. Workspace Skills Directory (`.agents/skills/`)

Antigravity auto-discovers these **10 tailored, locally audited skills** via progressive disclosure (no untrusted third-party installer scripts):

| Skill | Path | Trigger |
|---|---|---|
| `security-audit` | [`.agents/skills/security-audit/SKILL.md`](.agents/skills/security-audit/SKILL.md) | Auth, RBAC, `branch_id` scoping, POS/payments, printing, `CSV`, `raw_device`, updater, `Ed25519`, deps |
| `adversarial-security-testing` | [`.agents/skills/adversarial-security-testing/SKILL.md`](.agents/skills/adversarial-security-testing/SKILL.md) | STRIDE threat modeling, active exploit hunting, permanent negative tests & mandatory hardening |
| `stress-and-concurrency-testing` | [`.agents/skills/stress-and-concurrency-testing/SKILL.md`](.agents/skills/stress-and-concurrency-testing/SKILL.md) | Checkout, orders, inventory, approvals, shifts, WebSockets, heavy reports (`JoinSet` + `k6` + `load-test.yml`) |
| `resilience-and-property-testing` | [`.agents/skills/resilience-and-property-testing/SKILL.md`](.agents/skills/resilience-and-property-testing/SKILL.md) | `Decimal` financial invariants, boundary/fuzz inputs, illegal state transitions, idempotency & E2E resilience |
| `non-regression-verification` | [`.agents/skills/non-regression-verification/SKILL.md`](.agents/skills/non-regression-verification/SKILL.md) | Every edit before modifying code and before claiming completion |
| `rust-axum-sqlx-stack` | [`.agents/skills/rust-axum-sqlx-stack/SKILL.md`](.agents/skills/rust-axum-sqlx-stack/SKILL.md) | `.rs` files, `Cargo.toml`, Axum `0.8`, Tokio, Runtime SQLx |
| `postgres-performance` | [`.agents/skills/postgres-performance/SKILL.md`](.agents/skills/postgres-performance/SKILL.md) | SQL migrations, indexes, locking, `EXPLAIN ANALYZE`, Windows embedded PG16 |
| `tauri-react-ui-quality` | [`.agents/skills/tauri-react-ui-quality/SKILL.md`](.agents/skills/tauri-react-ui-quality/SKILL.md) | `web/src/`, CSS tokens (`Dark`/`Light`, `RTL`/`LTR`), `cafe-desktop` Tauri v2 |
| `frontend-design-system` | [`.agents/skills/frontend-design-system/SKILL.md`](.agents/skills/frontend-design-system/SKILL.md) | New/redesigned UI pages, `IIDS v1.0` visual craft, WCAG AA, POS ergonomics, 4 async states |
| `tech-currency-and-docs` | [`.agents/skills/tech-currency-and-docs/SKILL.md`](.agents/skills/tech-currency-and-docs/SKILL.md) | New APIs, version-specific debugging, dependency upgrades via `Context7`, supply-chain hygiene |

---

## 3. Mandatory 8-Step Development Lifecycle (Bugs & Features)

Follow this exact sequence for every bug report or new feature:

1. **Analyze & Reproduce (Read-Only First):**
   - Inspect relevant files, logs, and exact reproduction steps before touching code.
   - For UI reports, check both Arabic (`RTL`) and English (`LTR`) views plus `web/src/styles/base.css` and role views.
2. **Verify Root Cause & Full Impact:**
   - Trace the exact line(s) causing the bug or the exact API/DB/UI surface required by the feature.
   - Check affected roles (`owner`, `branch_manager`, `cashier`, `waiter`, `kitchen`), migrations, and Windows desktop integration.
3. **Record on GitHub (`gh issue`):**
   - **Mandatory before coding:** Open/update a detailed GitHub Issue on `ABDO-TECK/injezly-cafe-rust` using `.github/ISSUE_TEMPLATE/` (`bug_report.md` or `feature_request.md`) documenting symptoms/goal, root cause/design, **full step-by-step execution plan**, acceptance criteria, permanent load/stress & security test plan, and target `beta` tag (`v1.0.1-beta.N` / `v1.1.0-beta.N` after `v1.0.0`).
   - Reference `#<issue-number>` in commit messages (e.g., `fix(ui): ... (#12)`).
4. **Implement Cleanly, Harden Security & Add Permanent Tests:**
   - Follow workspace crate boundaries (`cafe-domain` → `cafe-db` → `cafe-api` → `cafe-server`/`cafe-desktop`, `cafe-updater`, `web/`, `installer/`).
   - Keep money math in `rust_decimal` (never floats), enforce `branch_id` isolation & RBAC, preserve IIDS v1.0 tokens (`Dark` + `Light` via `frontend-design-system`), consult latest docs via `tech-currency-and-docs`, and activate relevant `.agents/skills/*`.
   - Add **permanent** automated tests: functional/boundary/invariant (`resilience-and-property-testing`), concurrency/load/stress (`stress-and-concurrency-testing`), and adversarial security/vulnerability tests (`security-audit` + `adversarial-security-testing`) — fixing & hardening every discovered security flaw at root cause before release.
5. **Local Build + 100% Green GitHub `CI`:**
   - In `web/`: `npm run typecheck`, `npm run build`, and `npm audit --omit=dev --audit-level=high` (all must exit 0).
   - Verify the non-regression matrix and security checklist; for heavy/high-contention endpoints run `k6 run tests/load/pos_stress.js` or trigger `.github/workflows/load-test.yml` (`gh workflow run load-test.yml`).
   - For shipped app changes, bump the version to the next `vX.Y.Z-beta.N` across the version files (see `docs/UPDATES_AND_RELEASES.md`). Commit, push to `main`, and wait for `gh run watch <ci-run-id> --exit-status` to pass **all 4 CI jobs** (`Frontend`, `Rust Workspace + PostgreSQL Tests` incl. `stage1`–`stage36`+, `Tauri v2 Desktop Check`, and `Security & Dependency Audit`).
6. **Publish `beta` Release (`vX.Y.Z-beta.N`) & Verify All 5 Assets:**
   - Create annotated tag `git tag -a vX.Y.Z-beta.N -m "..."` and `git push origin vX.Y.Z-beta.N`.
   - Watch `.github/workflows/release.yml` (`gh run watch <release-run-id> --exit-status`).
   - Run `gh release view vX.Y.Z-beta.N` and verify ALL 5 artifacts exist:
     1. `Injezly-Cafe-delta-<prev>-to-<ver>.injzpatch` (generated & SHA-256 verified by `cafe-patchgen verify`)
     2. `Injezly-Cafe-<ver>-app-files.zip`
     3. `Injezly-Cafe-<ver>-Windows-x64-Setup.exe` (complete installer for fresh PCs)
     4. `update-manifest.json` (containing `deltas` + `app_bundle` + `full_setup`)
     5. `SHA256SUMS.txt`
7. **Verify Live on `beta` → Promote to `stable` (Only When Approved):**
   - Test via Owner → **التحديثات (Updates)** (`fetches beta channel`) on an existing installation AND test `Setup.exe` when installer/runtime files changed.
   - Once approved for production, cut `vX.Y.Z` (without `-beta.N`); `release.yml` marks `channel = "stable"`, `prerelease = false`, builds deltas from both latest `beta` and prior `stable`, and existing `beta` users automatically see the one-click **"الترقية إلى النسخة المستقرة (Stable)"** banner.
   - Any subsequent fix/feature starts a new beta cycle: `vX.Y.(Z+1)-beta.1` or `vX.(Y+1).0-beta.1`.
8. **Update Documentation, Close Issue & Sync:**
   - Update [`docs/PROGRESS.md`](docs/PROGRESS.md) with CI Run ID, Release Run ID, asset sizes, and fix/feature summary.
   - Close/comment on the GitHub Issue with the release link, commit docs, push to `origin/main`, and confirm `git status` clean + `HEAD == origin/main`.

---

## 4. Hard-Won Technical Rules (Do Not Regress)

- **Windows Embedded PostgreSQL 16 (`crates/cafe-server/src/embedded_pg.rs`):**
  - Never spawn `postgres.exe` directly under Windows Admin (fails with restricted-token error); always use `pg_ctl.exe -w -t 25 start`.
  - Never bind ports inside Windows Hyper-V/WinNAT excluded ranges (`49152–65535`); probe safe ports starting at `15432` via `TcpListener::bind`.
  - Cluster `data_dir` MUST stay pure-ASCII (`C:\ProgramData\InjezlyCafe\pgdata`) with `Users: full` ACLs.
  - Never pass inherited PowerShell pipes (`*>>`) to `pg_ctl.exe` inside Inno Setup `[Run]` (causes installer hang); `init-db.ps1` uses `Start-Process` with file logs, and `InjezlyCafe.exe` self-initializes PG16 on launch.
  - Closing the desktop window (`X`) must stop Axum + `pg_ctl -m fast` + process tree cleanly; uninstall must delete firewall rules and all runtime/data folders cleanly.
- **SQLx / Postgres Tests (`crates/cafe-db` & `crates/cafe-api/tests/`):**
  - `users.username` uses a partial unique index `WHERE deleted_at IS NULL` — always write `ON CONFLICT (username) WHERE deleted_at IS NULL`.
  - `cafe_db::system_repo::log_activity` takes **5** arguments: `(pool, user_id, action, details, ip)`.
  - Integration tests run against shared PostgreSQL in CI; serialize DB resets cleanly with advisory locks.
- **IIDS v1.0 UI (`web/`):**
  - Never put `.ids-num` (`display: inline-block`) directly on `<td>` or `<th>` — keep table cells `display: table-cell` (`.ids-table-num-col`) and wrap inner text in `<span className="ids-num">`.
  - All UI must work cleanly in Arabic (`RTL`) and English (`LTR`).
- **Windows PowerShell 5.1:** Use `;` and check `$LASTEXITCODE` (never bash `&&` or `||`).

---

## 5. Detailed Project Manuals

- **[`docs/ENGINEERING_CONSTITUTION.md`](docs/ENGINEERING_CONSTITUTION.md)** — Full Arabic + English engineering constitution, crate map, commit/issue standards, testing & CI gates, and AI agent protocol.
- **[`docs/UPDATES_AND_RELEASES.md`](docs/UPDATES_AND_RELEASES.md)** — Differential binary updater (`qbsdiff` `.injzpatch`, `app-files.zip`, `Setup.exe`), Beta ↔ Stable channel sequence, exact 18-file version-bump checklist & test-fixture exclusions, and private vs public distribution setup.
- **[`docs/PROGRESS.md`](docs/PROGRESS.md)** & **[`docs/ROADMAP.md`](docs/ROADMAP.md)** — Live release history and master roadmap.
