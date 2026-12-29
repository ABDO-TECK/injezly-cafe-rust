---
name: rust-axum-sqlx-stack
description: >-
  Apply idiomatic, safe, fast Rust, Axum 0.8, Tokio 1, and SQLx 0.8 rules
  aligned with the Injezly Cafe Rust constitution. Use when writing, reviewing,
  or refactoring .rs files, Cargo.toml, Axum handlers, async tasks, or SQLx
  repository functions.
---

# Rust + Axum + SQLx Stack (`Injezly Cafe Rust`)

Adapted from [`leonardomso/rust-skills`](https://github.com/leonardomso/rust-skills),
strictly reconciled with this repository's non-negotiable rules.

## Non-Negotiable Overrides

- **Runtime SQLx ONLY:** Always use `sqlx::query`, `sqlx::query_as`, and `sqlx::query_scalar`.
  **NEVER** use `sqlx::query!` or `sqlx::query_as!` compile-time macros (even if generic Rust guides recommend them). Builds and tests must work without a compile-time `DATABASE_URL`.
- **Money Math:** Use `rust_decimal::Decimal` for all prices, totals, taxes, discounts, service charges, cash tendered, and change. **NEVER** use `f32`/`f64`.

## Core Rules

1. **Error Handling (`ApiError`):**
   - Never call `.unwrap()`, `.expect()`, or `panic!()` in Axum handlers or DB repositories.
   - Return `Result<_, ApiError>` and propagate database/validation errors cleanly via `?`.
   - Preserve explicit HTTP status codes (`401` auth, `403` RBAC/scope/consumed approval, `404` missing, `409` conflict, `422` validation).

2. **Ownership, Borrowing & Allocations:**
   - Prefer `&str` / `&[T]` parameters over owned `String` / `Vec<T>` when ownership isn't needed.
   - Eliminate unnecessary `.clone()` calls in hot POS/catalog/printing loops.
   - Keep structs cohesive; pass `State<AppState>` and extractors cleanly in Axum `0.8`.

3. **Async & Tokio Concurrency:**
   - Never hold `std::sync::MutexGuard` or `RwLockReadGuard`/`RwLockWriteGuard` across `.await`.
   - Use `tokio::task::spawn_blocking` for heavy CPU or blocking I/O (large archive/zip, binary delta patching, Excel generation if heavy, synchronous file I/O).
   - Use bounded concurrency and timeouts on outbound `reqwest` calls (GitHub updater, NTP clock checks).

4. **Axum `0.8` Route & Extractor Syntax:**
   - Use Axum `0.8` path parameter syntax (`{id}`, not legacy `:id`).
   - Enforce `DefaultBodyLimit` on upload/settings routes that accept base64 sounds or logos.
   - Enforce role and `resolve_branch_scope` checks at the top of every handler before querying or mutating records.

5. **Workspace Boundaries & Quality Gates:**
   - Respect crate flow: `cafe-domain` -> `cafe-db` -> `cafe-api` -> `cafe-server` / `cafe-desktop`.
   - Keep code compliant with `cargo fmt --all -- --check` (line length <= 100 chars, clean imports).
   - Keep code zero-warning under `cargo clippy --workspace --exclude cafe-desktop --all-targets -- -D warnings`.
