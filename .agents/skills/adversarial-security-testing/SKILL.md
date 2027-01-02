---
name: adversarial-security-testing
description: >-
  Conduct STRIDE threat modeling, active adversarial vulnerability hunting,
  exploit-first permanent negative regression testing, and mandatory root-cause
  hardening across auth, RBAC, IDOR, printing, CSV exports, updater, Ed25519
  licensing, AI proxy/SSRF, diagnostics, and supply chain. Use alongside
  security-audit for every bug fix or new feature before release.
---

# Adversarial Security Testing & Hardening (`Injezly Cafe Rust`)

Inspired by [`cloudflare/security-audit-skill`](https://github.com/cloudflare/security-audit-skill)
and [`trailofbits/skills`](https://github.com/trailofbits/skills) (multi-phase
threat modeling, exploit-first validation, and supply-chain security).

## When to Activate

Mandatory alongside [`security-audit`](../security-audit/SKILL.md) for **every**
bug fix or new feature before release — especially anything touching:
- Authentication, sessions, rate limiting, or password resets.
- RBAC, multi-branch isolation (`branch_id`), or approval workflows.
- POS checkout, discounts, refunds, shifts, or inventory deduction.
- HTML/ESC-POS printing, `raw_device` transport, or CSV/Excel exports.
- Differential updater (`qbsdiff`/ZIP), installer scripts, or backup/restore.
- `Ed25519` licensing, anti-tamper clock checks, or diagnostic ZIP bundles.
- Outbound HTTP requests, AI assistant/proxy endpoints, WebSockets, or Tauri IPC.
- Dependencies (`Cargo.toml` / `web/package.json`) or external skills.

## Phase 1 — STRIDE Threat Modeling & Attack Surface Enumeration

Before writing or approving code, map every new or modified entry point
(HTTP route, query param, JSON body, WebSocket message, Tauri IPC command,
file path, outbound HTTP call, printer payload) and test your design against:
- **Spoofing:** Can an attacker impersonate another role, terminal, or IP (`x-forwarded-for` spoofing)?
- **Tampering:** Can payloads alter totals, prices, branch IDs, license files, or `.injzpatch`/ZIP archives?
- **Repudiation:** Are sensitive actions (refunds, voids, discounts, approvals, license/updater changes) written to the activity log (`log_activity`)?
- **Information Disclosure:** Could another branch, lower role, error message, or diagnostic bundle leak PII, tokens, PATs, or SQL errors?
- **Denial of Service:** Can huge JSON bodies, unbounded `limit` queries, Zip-Bombs, or unthrottled requests exhaust CPU, RAM, disk, or DB pool?
- **Elevation of Privilege:** Can a `cashier`, `waiter`, or `kitchen` user reach `branch_manager` or `owner` routes or self-approve restricted actions?

Ask directly: *How would a malicious cashier, rival branch user, untrusted LAN host, compromised printer/endpoint, or crafted payload abuse this?*

## Phase 2 — Active Vulnerability Hunting (Injezly Threat Matrix)

Probe every relevant category with adversarial inputs:
1. **Auth & Session:** brute-force/lockout bypass, spoofed `x-forwarded-for`, missing/expired/tampered tokens, session fixation, role escalation across all 5 roles (`owner`, `branch_manager`, `cashier`, `waiter`, `kitchen`).
2. **Multi-Branch IDOR & Approval Abuse:** cross-branch read/update/cancel/export (`branch_a` user targeting `branch_b` ID), self-approval, replaying already-`consumed` or `rejected` approvals (`403`), TOCTOU concurrent approval races.
3. **Injection, XSS & Device Transport:**
   - SQL injection: Runtime SQLx parameterized queries (`$1..$N`) only; never string-interpolated SQL or `query!` macros.
   - HTML/Print XSS: `<script>`, `onerror=`, SVG/HTML payloads in customer names, product names, notes, modifiers, addresses, or footers must pass through `escape_html`.
   - CSV/Excel Formula Injection: leading `=`, `+`, `-`, `@`, `\t`, or `\r` neutralized via `csv_cell`.
   - ESC/POS `raw_device` path traversal: restrict strictly to allowed local/share prefixes (`\\.\`, `LPT`, `COM`, `\\host\share`), rejecting arbitrary filesystem paths.
4. **Filesystem, Updater & Diagnostics:**
   - Zip-Slip (`../`, absolute Windows/Unix paths, symlinks) rejected during extraction.
   - Zip-Bomb (excessive uncompressed size, high compression ratio, or entry count cap) rejected before filling disk.
   - Protected customer paths (`pgsql/`, `pgdata/`, `backups/`, `updates/`, `.env`, `unins000.exe`, `unins000.dat`) untouched by updater/rollback.
   - Diagnostic ZIP redaction: strip `.env`, tokens, passwords, GitHub PATs, API keys, and private keys.
5. **Licensing & Anti-Tamper:** invalid/forged `Ed25519` signatures, backward clock rollback, license downgrade/replay, and `APP_ENV=production` enforced in release `cafe-desktop` builds.
6. **Outbound Network & AI Proxy (SSRF):** reject private, loopback, link-local, and cloud metadata IPs on user-configurable endpoints; enforce strict connect/read timeouts, response body size caps, and rate/quota limits.
7. **Supply Chain Hygiene:** run `cargo audit` (via CI) and `npm audit --omit=dev --audit-level=high` (`web/`). Audit source and maintainer reputation before adopting any new crate, npm package, or external skill; never blindly execute third-party post-install scripts.

## Phase 3 — Mandatory Best-Solution Hardening & Permanent Exploit-Regression Tests

1. **Zero Deferred Security Debt:** Every vulnerability, bypass, or weak boundary discovered during testing MUST be fixed at the **root cause** using the strongest engineering solution:
   - Fail-closed validation at the domain/server boundary (never UI-only hiding).
   - Atomic SQL constraints / conditional `UPDATE ... WHERE status = 'approved'` / transactions.
   - Strongly typed wrappers and shared sanitization helpers (`escape_html`, `csv_cell`, `resolve_branch_scope`).
   - Re-scan the whole codebase for sibling variants before closing.
2. **Permanent Exploit-Regression Tests (Never Throwaway):**
   - Add automated negative tests in `crates/cafe-api/tests/stageN_*.rs` (building on `stage30`, `stage33`, `stage35`) proving malicious/unauthorized inputs are cleanly rejected (`400`/`401`/`403`/`422`) or safely neutralized — so the vulnerability can never regress in future releases.
   - Confirm zero `.unwrap()` / `.expect()` / `panic!()` reachable by hostile input.

## Verification

- All permanent negative security tests pass in GitHub Actions `CI` (`Rust Workspace + PostgreSQL Tests` + `Security & Dependency Audit`).
- Document every discovered vulnerability, its root-cause hardening fix, and the exact permanent test covering it before tagging any `beta` or `stable` release.
