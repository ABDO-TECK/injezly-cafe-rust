---
name: resilience-and-property-testing
description: >-
  Design permanent financial-invariant, boundary/fuzz, state-machine,
  idempotency, crash-recovery, and resilient E2E tests to prove code strength
  and zero drift. Use for every bug fix or new feature to guarantee durable CI
  test coverage and solid edge-case behavior.
---

# Resilience & Property Testing (`Injezly Cafe Rust`)

Inspired by [`trailofbits/skills`](https://github.com/trailofbits/skills)
(property-based & invariant testing), `testing-best-practices`, and
`qaskills.sh` (Playwright resilient E2E patterns).

## When to Activate

Activate for **every** bug fix or new feature alongside
[`non-regression-verification`](../non-regression-verification/SKILL.md) and
[`stress-and-concurrency-testing`](../stress-and-concurrency-testing/SKILL.md)
to prove code strength, mathematical correctness, and crash resilience — and to
ensure every test becomes a **permanent CI gate** (never throwaway scripts).

## 1. Financial & Domain Invariants (Zero-Drift Accounting)

- Perform ALL currency, tax, discount, tip, refund, and shift calculations using `rust_decimal::Decimal` (never `f32`/`f64`).
- Assert mathematical invariants across single, split, discounted, refunded, and concurrent orders:
  - `subtotal - discount + tax == total` (to exact decimal scale).
  - `sum(completed_orders.total) == sum(completed_invoices.total)` across reconciliation queries.
  - Shift expected cash equals `opening_cash + cash_sales - cash_refunds - cash_payouts`.
  - Inventory/raw-material quantities reconcile with consumption/transfer ledger and never go silently negative when stock enforcement is enabled.

## 2. Boundary, Fuzz & Malformed Input Matrix

Systematically exercise edge cases on every new or modified handler/domain function:
- **Numbers & Money:** `0`, `-1`, negative quantities/prices/discounts, discount `> 100%`, extreme/overflow values (`Decimal::MAX`), rounding half-up edge cases (`.005`).
- **Strings & Encoding:** empty `""`, whitespace-only, over-max-length payloads, Arabic `RTL` text + diacritics, emojis, quotes, null bytes, and control characters.
- **Identifiers & Pagination:** invalid UUIDs, nonexistent IDs (`404`), malformed dates/ranges (`start > end`), `limit=0`, `limit=999999`, negative offsets.
- **Malformed Payloads:** missing required fields, wrong JSON types, extra unexpected fields — verify clean `400`/`422` responses, **NEVER** HTTP `500` or server panic.

## 3. State-Machine Exhaustive & Illegal Transition Tests

Verify illegal transitions fail cleanly with preserved state:
- **Orders:** `cancelled` or `paid` orders cannot be paid again, mutated, or reopened without authorized workflow.
- **Shifts:** cannot close an already-closed shift or record new cash transactions against a closed shift.
- **Approvals:** `consumed`, `rejected`, or `expired` requests cannot be reused (`403`).
- **Tables:** merge/split/transfer operations preserve order totals and reject conflicting concurrent mutations.
- **Updater:** interrupted or corrupted patch/ZIP verification triggers rollback without leaving half-written binaries or touching customer data (`pgsql/`, `pgdata/`, `backups/`, `updates/`, `.env`).

## 4. Idempotency, Crash & Restart Resilience

- Verify duplicate submissions (double-click checkout, retried HTTP request, concurrent payment) never create duplicate invoices, orphan rows, or double stock deductions.
- Verify server/database restarts recover cleanly without stuck locks or lost committed records (`embedded_pg.rs`, `pg_ctl -m fast`, `apply-update.ps1` rollback).
- Check HTTP timeouts and graceful degradation when optional dependencies (printer offline, AI proxy unreachable, GitHub API unreachable) fail — core POS checkout MUST stay operational.

## 5. Resilient Frontend & E2E Testing Discipline

When writing or updating UI/E2E checks (e.g., Playwright or browser checks):
- Use accessible, user-facing locators (`getByRole`, `getByLabel`, `getByText`) instead of brittle CSS classes or deep DOM XPaths.
- Never rely on arbitrary fixed `sleep` delays; wait for explicit visible state or network completion.
- Cover both **Arabic (`RTL`)** and **English (`LTR`)** labels and **Dark/Light** readability on critical flows.

## 6. Permanent Test Integration Gate

- **No throwaway tests:** Every test verifying a fix or feature MUST be committed permanently to the repository:
  - Pure domain/math/sanitizer invariants → unit tests (`#[cfg(test)]`) inside `crates/*/src/`.
  - API, DB, auth, boundary, reconciliation & concurrency tests → integration tests under `crates/cafe-api/tests/stageN_*.rs` (serialize shared CI DB resets with `pg_advisory_lock(9001001)`).
  - Heavy/peak workload behavior → `tests/load/pos_stress.js` + `.github/workflows/load-test.yml`.
- Confirm all new tests execute and pass in GitHub Actions `CI` (`Rust Workspace + PostgreSQL Tests`).
