# Injezly Cafe — Rust Edition (`injezly-cafe-rust`)

نظام إدارة المقاهي والفروع المتعددة بنواة **Rust** وقاعدة بيانات **PostgreSQL**، وتطبيق سطح مكتب **Tauri v2** (يعمل كـ Master Node على الشبكة المحلية)، وواجهة **React 19 + TypeScript** موحدة مبنية على نظام التصميم المعتمد **Injezly Industrial Design System (IIDS v1.0)**.

## Architecture

- **`crates/cafe-domain`**: Domain enums (10 canonical enums), order state machine, and exact `rust_decimal` financial calculations.
- **`crates/cafe-db`**: SQLx PostgreSQL connection pool, health checks, migrations, and branch-scoped repositories.
- **`crates/cafe-api`**: Axum REST & WebSocket router, security headers, auth/RBAC middleware, and static SPA hosting.
- **`crates/cafe-server`**: Standalone headless HTTP + LAN server binary (`0.0.0.0:8080`).
- **`crates/cafe-desktop`**: Tauri v2 Windows desktop Master Node embedding `cafe-api` for LAN tablets (Waiter, Kitchen Display, Branch Manager, Owner).
- **`web/`**: Unified React 19 + TypeScript SPA implementing IIDS v1.0 (`#101113` / `#181A1E` / `#FF783E`).
- **`design-reference/Injezly-Industrial-Pro/`**: Preserved untouched visual baseline and design tokens.

## Version Lifecycle & GitHub Sync

- **`v0.1.0-alpha.*` (Stages 0–7)**: Incremental full-feature migration from Laravel (`injezly_cafe_laravel`) to Rust + PostgreSQL + IIDS.
- **`v0.2.0-beta.*` (Stages 8–9)**: Comprehensive integration testing, parity checks, and new features.
- **`v1.0.0` (Stage 10)**: Production-ready Stable release with signed installers on GitHub Releases.
- Local and GitHub (`ABDO-TECK/injezly-cafe-rust`, private) remain synchronized at the end of every stage.

## Quick Local Commands

```bash
# Frontend check & build
cd web
npm install
npm run typecheck
npm run build

# Rust workspace (when rustc/cargo are installed, or via GitHub Actions CI)
cargo test --workspace --exclude cafe-desktop
```
