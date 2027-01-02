---
name: security-audit
description: >-
  Perform differential security reviews, vulnerability auditing, RBAC and branch
  isolation checks, injection/XSS scans, secrets hygiene, and dependency audits
  on Injezly Cafe Rust. Use before shipping any bug fix, new feature, API
  route, database migration, auth/licensing change, print template edit, or
  dependency update.
---

# Security Audit (`Injezly Cafe Rust`)

Adapted from [`trailofbits/skills`](https://github.com/trailofbits/skills)
(`differential-review`, `rust-review`, `entry-point-analyzer`,
`insecure-defaults`, `variant-analysis`, `post-patch-validation`,
`supply-chain-risk-auditor`), [`semgrep/skills`](https://github.com/semgrep/skills),
and [`affaan-m/ECC`](https://github.com/affaan-m/ECC).

## When to Activate

Activate whenever a change touches:
- Authentication, sessions, password verification, rate limiting, or licensing (`Ed25519`).
- Any Axum route, WebSocket handler, Tauri IPC command, or `RBAC` role guard.
- `branch_id` scoping, approval requests, POS checkout, discounts, refunds, or shifts.
- SQL queries, migrations, HTML/ESC-POS print rendering, Excel/CSV exports, or file/updater paths.
- Dependencies in `Cargo.toml` / `Cargo.lock` or `web/package.json` / `web/package-lock.json`.

## Mandatory Differential Audit Checklist

1. **Entry-Point & Authorization (`RBAC` + Multi-Branch `IDOR`):**
   - Confirm every protected Axum route extracts `AuthenticatedUser`.
   - Verify role guards match the least-privilege matrix (`owner`, `branch_manager`, `cashier`, `waiter`, `kitchen`).
   - Verify `resolve_branch_scope` (or equivalent `branch_id` filter in SQL) prevents a user in Branch A from reading, modifying, approving, or cancelling records in Branch B.
   - Verify self-approval is blocked (`requester` cannot approve their own approval request).
   - Verify one-time tokens/approvals transition atomically (`approved` -> `consumed`) so reuse and replay fail with `403`.

2. **Injection, XSS, Device & Export Safety:**
   - **SQL:** Runtime SQLx parameterized queries ONLY (`sqlx::query` / `query_as` / `query_scalar` with `$1..$N`). Never interpolate user strings into SQL statements and never use `sqlx::query!` macros.
   - **HTML/Print XSS:** Every user-controlled field rendered in `crates/cafe-printer/src/html_templates.rs` (customer name, notes, modifiers, product names, addresses, footer) MUST pass through `escape_html`.
   - **CSV/Excel Formula Injection:** Neutralize cells beginning with `=`, `+`, `-`, `@`, `\t`, or `\r` via `csv_cell` before exporting.
   - **Printer `raw_device` Path Safety:** Restrict raw device paths strictly to validated OS printer/device prefixes (`\\.\`, `LPT`, `COM`, `\\host\share`); reject arbitrary filesystem paths or traversal.
   - **Path Traversal, Zip-Slip & Zip-Bomb:** Reject `..`, absolute escapes, excessive entry counts, and oversized uncompressed payloads in updater archives, backup filenames, and file downloads.
   - **Diagnostics Redaction:** Strip secrets, `.env` values, PATs, passwords, API keys, and private keys before bundling diagnostic ZIP archives.
   - **Outbound SSRF & AI Proxy Limits:** Block private/loopback/link-local/metadata IPs on configurable outbound URLs; enforce timeouts, body limits, and proxy quota/rate limits.
   - **Input Bounds:** Enforce size/range limits on pagination (`limit`), discounts, quantities, sound uploads, and request bodies (`DefaultBodyLimit`).

3. **Rust Safety & Error Hygiene (`rust-review`):**
   - No `.unwrap()`, `.expect()`, or `panic!()` in Axum handlers or DB repositories; map failures into `ApiError`.
   - Financial calculations use `rust_decimal::Decimal` only (never `f32`/`f64`).
   - Constant-time comparisons (`subtle`) for secrets, HMACs, and signatures.
   - Never log passwords, tokens, PATs, or license private keys.

4. **Insecure Defaults & Secrets Hygiene:**
   - Confirm no hardcoded dev credentials, bypass flags, or fallback secret keys are active when `is_production` / release mode is true (`APP_ENV=production` enforced in `cafe-desktop` release builds).
   - Confirm `.env`, signing keys, `secrets/`, and DB dumps are never tracked or staged in Git.
   - Confirm updater scripts never touch customer state (`pgsql/`, `pgdata/`, `backups/`, `updates/`, `.env`, `unins000.exe`, `unins000.dat`).

5. **Variant Analysis, Mandatory Remediation & Post-Patch Validation:**
   - When fixing any bug or vulnerability, search the entire workspace for sibling patterns (same helper, same query pattern, same UI component, same role route) and fix all confirmed instances together.
   - **Mandatory Best-Solution Hardening:** Any vulnerability, bypass, or weak security boundary discovered during review MUST be fixed and hardened at the **root cause** using the strongest engineering solution before release (never UI-only hiding or deferred TODOs). Pair with [`adversarial-security-testing`](../adversarial-security-testing/SKILL.md) for active STRIDE hunting and exploit-first tests.
   - Add a **permanent** negative regression test proving the unauthorized/malicious input is rejected (`400`/`401`/`403`/`422`/escaped HTML/neutralized CSV).

6. **Supply-Chain & Dependency Audit:**
   - Frontend: run `npm audit --omit=dev --audit-level=high` inside `web/`.
   - Backend: CI runs `cargo audit` (RustSec advisory database) on every push/PR via the `Security & Dependency Audit` job.
   - Never silence an advisory blindly without documenting root cause, reachability, and upgrade plan.

## Verification

- All permanent negative security assertions pass in:
  - `crates/cafe-api/tests/stage30_security_concurrency_and_non_regression_integration.rs`
  - `crates/cafe-api/tests/stage33_*` (Wave 1 security hardening, if applicable)
  - `crates/cafe-api/tests/stage35_print_backup_updater_ai_and_tamper_hardening_integration.rs`
  - Any new feature/fix-specific `stageN_*.rs` test suites.
- GitHub Actions `CI` job `Security & Dependency Audit` passes cleanly.
