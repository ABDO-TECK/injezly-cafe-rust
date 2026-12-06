# GitHub Copilot Repository Instructions

Follow **[`AGENTS.md`](../AGENTS.md)** as the single source of truth for all work in `injezly-cafe-rust`:

- Read `AGENTS.md`, `docs/ENGINEERING_CONSTITUTION.md`, `docs/UPDATES_AND_RELEASES.md`, and `docs/PROGRESS.md` before proposing changes.
- Only edit inside `injezly-cafe-rust`; never modify `injezly_cafe_laravel` or `design-reference/Injezly-Industrial-Pro/`.
- Rust DB queries must use runtime `sqlx::query` / `query_as` / `query_scalar` (never `sqlx::query!` macros), and all money calculations must use `rust_decimal::Decimal`.
- UI changes must follow IIDS v1.0 (`#101113` / `#181A1E` / `#FF783E`), support both Arabic RTL and English LTR, and keep `<td>`/`<th>` as `display: table-cell` (wrap numbers in `<span className="ids-num">`).
- Every fix or feature must be tracked as a GitHub Issue, pass 100% GitHub `CI` on `main`, and ship to a `beta` tag (`vX.Y.Z-beta.N`) **first** (even after `stable` exists) with full `Setup.exe` + `.injzpatch` binary delta.
