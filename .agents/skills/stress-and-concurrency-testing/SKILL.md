---
name: stress-and-concurrency-testing
description: >-
  Design and execute concurrency, race-condition, load, stress, and spike tests
  using Tokio JoinSet against PostgreSQL and k6 load scripts. Use whenever
  adding or modifying POS checkout, orders, inventory deduction, tables,
  approval requests, shifts, WebSockets, or heavy reporting endpoints.
---

# Stress & Concurrency Testing (`Injezly Cafe Rust`)

Adapted from [`sickn33/agentic-awesome-skills`](https://github.com/sickn33/agentic-awesome-skills)
(`k6-load-testing`) and [`trailofbits/skills`](https://github.com/trailofbits/skills)
(property-based & concurrency testing).

## When to Activate

Activate whenever a change touches:
- POS direct checkout, order creation/editing, invoice payment, cancellation, or refunds.
- Inventory/raw-material stock deduction or transfer.
- Approval request creation/approval/consumption (`approval_requests`).
- Cashier shift open/close or cash drawer totals.
- Real-time WebSocket broadcasts (`RealtimeHub`), rate limiting, or Excel/PDF/financial reports.
- Database connection pooling, locks, or hot SQL queries.

## Layer 1 — Automated Concurrency & Soak Tests in CI (`tokio::task::JoinSet`)

For every high-contention flow, add or extend a **permanent** Rust integration
test under `crates/cafe-api/tests/` (see `stage30_security_concurrency_and_non_regression_integration.rs`,
`stage34_*`, and `stage36_peak_load_latency_and_soak_readiness_integration.rs`):

1. **Parallel Burst Test (Throughput & Integrity):**
   - Launch `20+` concurrent requests via `tokio::task::JoinSet`.
   - Assert zero HTTP `500` errors, zero deadlocks, unique generated IDs (`HashSet::len() == N`), and exact `rust_decimal::Decimal` row counts and sums in PostgreSQL.
2. **TOCTOU / Double-Spend Race Test:**
   - Launch `10+` concurrent consumers competing for the same single-use resource (one-time `approval_request_id`, last stock item, or same open order payment).
   - Assert **exactly 1** succeeds and all others fail cleanly (`403`/`409`/`422`) without double deduction or corrupted state.
3. **Unique Client Context:**
   - Vary `x-forwarded-for` across synthetic concurrent requests when testing rate-limited endpoints so tests measure contention rather than IP throttling.

## Layer 2 — Live Load / Stress / Spike Testing with `k6`

Use the repository suite at [`tests/load/pos_stress.js`](../../../tests/load/pos_stress.js),
which simulates a **5-role peak cafe workload** (`Cashier` 45%, `Barista` 20%,
`Waiter` 15%, `BranchManager` 10%, `Owner` 10%) and tracks 5 custom latency
`Trend` metrics (`pos_latency`, `kds_latency`, `floor_latency`,
`reports_latency`, `checkout_latency`).

### Safety Guardrails (Mandatory)
- **Confirm target environment first:** Default `BASE_URL` is `http://127.0.0.1:8080`. The script refuses remote URLs unless `ALLOW_REMOTE=true` is explicitly provided.
- **Start small:** Always run `K6_MODE=smoke` (`2 VUs`) first before escalating.
- **Protect live customer data:** Only enable `K6_WRITE=true` against a disposable local/staging database.

### Profiles & Thresholds

| Profile (`K6_MODE`) | Purpose | Shape | Required Thresholds |
|---|---|---|---|
| `smoke` | Baseline functional & latency check | 2 VUs for 15s | `p(95) < 500ms`, `failed < 1%`, `checks > 99%` |
| `load` | Busy cafe peak traffic | 25 VUs for 2m | `p(95) < 500ms`, `failed < 1%`, `checks > 99%` |
| `stress` | Find saturation / breakpoint | Ramp 10 -> 50 -> 100 VUs | Observe latency knee, pool saturation, recovery |
| `spike` | Sudden rush surge | 5 -> 150 -> 5 VUs | Zero crashes, clean recovery after spike |

```powershell
# Smoke check against local server (safe read-only default)
k6 run tests/load/pos_stress.js

# Peak load profile (read-only)
k6 run -e K6_MODE=load tests/load/pos_stress.js

# Stress profile with checkout writes (LOCAL/STAGING DB ONLY!)
k6 run -e K6_MODE=stress -e K6_WRITE=true tests/load/pos_stress.js
```

## Layer 3 — Automated Live Load CI Workflow (`.github/workflows/load-test.yml`)

Run the full multi-role live `k6` workflow in GitHub Actions against a
disposable `postgres:16-alpine` instance and a `--release` build of
`cafe-server`:

```powershell
gh workflow run load-test.yml
```

- **`v1.0.0` Verified Baseline** (Run `53274137159`, `K6_WRITE=true`):
  - `41,777` total HTTP requests, **`0.00%` failed**, `100.00%` checks passed.
  - `smoke p(95)=154.43ms`, `load (25 VUs) p(95)=153.46ms`, `stress (100 VUs) p(95)=562.30ms`, `spike (150 VUs) p(95)=1.34s`.
  - Exact reconciliation (`3,911` orders == `3,911` invoices), **`0` panics, `0` deadlocks**.

## Permanent Tests Rule

Every performance, concurrency, or load test written for a new feature or bug
fix MUST be **permanent** — committed inside `crates/cafe-api/tests/` and/or
`tests/load/pos_stress.js` (never throwaway one-off scripts) so future releases
cannot regress throughput or latency.

## Verification

- Record exact request counts, unique ID counts, exact SQL sums, and any `k6` `p(95)` / error-rate numbers from tool output before claiming capacity or stability.
- Confirm zero panics, zero leaked DB connections, and zero lingering `deadlock detected` errors in PostgreSQL logs.
