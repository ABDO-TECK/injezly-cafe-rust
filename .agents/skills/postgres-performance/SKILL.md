---
name: postgres-performance
description: >-
  Apply PostgreSQL 16 schema, migration, indexing, locking, query-tuning, and
  Windows embedded-Postgres rules for Injezly Cafe Rust. Use when creating or
  editing SQL migrations, SQLx queries, reports, inventory/payment
  transactions, or database startup logic.
---

# PostgreSQL 16 Performance & Safety (`Injezly Cafe Rust`)

Adapted from [`supabase/agent-skills`](https://github.com/supabase/agent-skills)
(`supabase-postgres-best-practices`), tailored to our embedded & LAN PostgreSQL 16 stack.

## When to Activate

Activate when writing migrations in `crates/cafe-db/migrations/`, queries in
`crates/cafe-db/src/*_repo.rs`, report aggregations, transactions, or modifying
`crates/cafe-server/src/embedded_pg.rs`.

## Schema & Migration Rules

1. **Idempotent, Backward-Compatible Migrations:**
   - Always use `CREATE TABLE IF NOT EXISTS`, `ADD COLUMN IF NOT EXISTS`, and `CREATE INDEX IF NOT EXISTS`.
   - Provide safe `DEFAULT` values or nullable columns so existing customer databases upgrade cleanly without losing rows.
   - Never drop or destructively alter active production columns without a documented compatibility migration.
2. **Partial Unique Index Awareness:**
   - `users.username` has a partial unique index `WHERE deleted_at IS NULL`.
   - Always write `ON CONFLICT (username) WHERE deleted_at IS NULL` in any `INSERT ... ON CONFLICT`.

## Concurrency & Atomicity Rules

1. **Atomic Conditional Updates (Prevent TOCTOU Races):**
   - For single-use tokens/approvals or status transitions, use conditional updates:
     `UPDATE approval_requests SET status = 'consumed', ... WHERE id = $1 AND status = 'approved' AND ... RETURNING ...`
   - Never do `SELECT status` followed by an unguarded `UPDATE` outside a transaction/condition.
2. **Transactions & Row Locking:**
   - Wrap multi-step financial and inventory operations (checkout + order items + invoice + stock deduction + shift totals) in a single `sqlx::Transaction`.
   - Lock rows consistently (`SELECT ... FOR UPDATE` in deterministic ID order) to prevent deadlocks under concurrent POS bursts.

## Query & Index Performance

1. **Index Hot Filter & Join Columns:**
   - Ensure indexes cover `branch_id`, `status`, `created_at`, and foreign keys used by POS lists, KDS queues, approvals, and financial reports.
   - Avoid N+1 queries inside loops; batch lookups or use SQL aggregations (`GROUP BY`, `JOIN`, `COALESCE`).
2. **Diagnose Slow Queries Properly:**
   - Inspect query plans with `EXPLAIN (ANALYZE, BUFFERS)` on realistic row counts before optimizing blindly.
   - Paginate/limit list endpoints (`orders`, `invoices`, `activity_logs`, `history`) with sane upper bounds.

## Embedded Windows PostgreSQL 16 & Test Rules

- Start PostgreSQL on Windows using `pg_ctl.exe -w -t 25 start` (never `postgres.exe` directly under Admin).
- Keep `data_dir` pure-ASCII (`C:\ProgramData\InjezlyCafe\pgdata`) with `Users: full` ACLs.
- Probe safe ports starting at `15432` via `TcpListener::bind` (avoid Hyper-V/WinNAT `49152–65535`).
- Never pass inherited PowerShell pipes (`*>>`) to `pg_ctl.exe` inside Inno Setup.
- Serialize DB-resetting integration tests with PostgreSQL advisory lock `SELECT pg_advisory_lock(9001001)`.
