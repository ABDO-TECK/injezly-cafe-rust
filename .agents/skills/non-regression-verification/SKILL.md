---
name: non-regression-verification
description: >-
  Enforce the Zero-Regression Guarantee before and after every bug fix or
  feature so changes never break existing working flows, API contracts, saved
  data, roles, languages, themes, or print layouts. Use for every code edit
  and always before committing, tagging, or claiming completion.
---

# Non-Regression Verification (`Injezly Cafe Rust`)

Adapted from [`obra/superpowers`](https://github.com/obra/superpowers)
(`verification-before-completion`, `systematic-debugging`),
[`trailofbits/skills`](https://github.com/trailofbits/skills)
(`post-patch-validation`), and [`garrytan/gstack`](https://github.com/garrytan/gstack)
(`review`, `qa`).

## The Iron Law

> **No bug fix or new feature may break any existing working capability — and
> no completion claim is valid without fresh verification evidence.**

## Phase 1 — Pre-Edit Blast-Radius Check (Before Editing)

Before modifying code, map everything that depends on it:
1. **Callers & Shared Helpers:** Search all usages across `crates/` and `web/src/`.
2. **API Contracts & HTTP Status Codes:** Preserve existing JSON field names, optionality, and exact status codes (e.g., keeping `422 UNPROCESSABLE_ENTITY` vs `403 FORBIDDEN` contracts expected by existing clients and `stage1`–`stage30` tests).
3. **Database & Saved Settings Compatibility:** Ensure new columns have safe defaults or nullable types, and saved JSON configs (e.g., legacy print templates with `table_or_waiter`) migrate automatically without crashing older installations.
4. **WebSocket Events & Real-Time Flows:** Preserve existing event names and payload shapes consumed by KDS, Waiter, Cashier, Branch Manager, and Owner views.
5. **Shared UI Components:** Inspect all pages reusing a modified component (`AppShell`, `DataTable`, `Dialog`, `MultiSelect`, `tokens.css`, `base.css`).

## Phase 2 — Post-Edit Non-Regression Matrix

Verify every dimension affected by the change:
- **Roles (all 5):** `owner`, `branch_manager`, `cashier`, `waiter`, `kitchen`.
- **Languages (`ar` + `en`):**
  - Arabic (`RTL`): translated labels, note arrow `↲` on customer receipts, proper switch/layout mirroring.
  - English (`LTR`): zero stray Arabic UI strings or printed labels, note arrow `↳`, Western digits, `label_en` payment method names.
- **Themes (`Dark` + `Light`):** No hardcoded dark hex backgrounds/borders, readable contrast in pages, modals, toasts, and `ErrorBoundary`.
- **Viewport Fit & Modals:** POS checkout button stays visible without vertical page scroll on Windows 10/11 (including with top trial/status banners visible); dialog footers wrap cleanly with no hidden action buttons.
- **Financial & Print Integrity:** Exact `rust_decimal` math, consolidated identical receipt lines, unmerged kitchen tickets, intact default print template (`qr_size_mm: 28`, `64% / 36%`, split `table_number` / `waiter_name`).
- **Desktop & Updater Safety:** Clean `InjezlyCafe.exe` startup/shutdown (`pg_ctl -m fast`), safe port probing (`>= 15432`), customer state untouched during updates (`pgsql/`, `pgdata/`, `backups/`, `updates/`, `.env`).

## Phase 3 — Evidence Gate (Before Claiming Done)

1. Frontend checks inside `web/`:
   - `npm run typecheck` (exit `0`)
   - `npm run build` (exit `0`)
   - `npm audit --omit=dev --audit-level=high` (exit `0`)
2. Full GitHub Actions `CI` on `main` (ALL 4 jobs must pass 100%):
   - `Frontend (React + TypeScript)`
   - `Rust Workspace + PostgreSQL Tests` (`clippy -- -D warnings`, ALL `stage1`–`stage30`+ tests, `cargo fmt --all -- --check`)
   - `Tauri v2 Desktop Check (Windows)`
   - `Security & Dependency Audit` (`npm audit` + `cargo audit`)
3. Never use phrases like "should pass", "probably fixed", or "looks good" — cite the actual command exit status, CI Run ID, and test results.
4. For bug fixes, confirm the original failing symptom has a regression test that passes now.
