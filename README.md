# Injezly Cafe — Rust Edition (`injezly-cafe-rust`)

نظام إدارة المقاهي والفروع المتعددة بنواة **Rust** وقاعدة بيانات **PostgreSQL**، وتطبيق سطح مكتب **Tauri v2** (يعمل كـ Master Node على الشبكة المحلية)، وواجهة **React 19 + TypeScript** موحدة مبنية على نظام التصميم المعتمد **Injezly Industrial Design System (IIDS v1.0)**.

## Architecture

- **`crates/cafe-domain`**: Domain enums (10 canonical enums), order state machine, and exact `rust_decimal` financial calculations.
- **`crates/cafe-db`**: SQLx PostgreSQL connection pool, health checks, migrations, and branch-scoped repositories.
- **`crates/cafe-api`**: Axum REST & WebSocket router, security headers, auth/RBAC middleware, and static SPA hosting.
- **`crates/cafe-updater`**: Differential Binary Auto-Updater (`qbsdiff` `.injzpatch`, SHA-256 `AppFileDiff`, dual `beta`/`stable` SemVer channels, and `cafe-patchgen`).
- **`crates/cafe-server`**: Standalone headless HTTP + LAN server binary (`0.0.0.0:8080`) with embedded PostgreSQL 16 bootstrap.
- **`crates/cafe-desktop`**: Tauri v2 Windows desktop Master Node embedding `cafe-api` for LAN tablets (Waiter, Kitchen Display, Branch Manager, Owner).
- **`installer/`**: Inno Setup 6 all-in-one installer script, PostgreSQL 16 bundle staging + smoke test, and rollback-safe updater script.
- **`web/`**: Unified React 19 + TypeScript SPA implementing IIDS v1.0 (`#101113` / `#181A1E` / `#FF783E`).
- **`design-reference/Injezly-Industrial-Pro/`**: Preserved untouched visual baseline and design tokens.

## Project Constitution & AI / Developer Guidelines

Every developer and AI model working on this repository **MUST** follow the project constitution before writing code:

- **[`AGENTS.md`](AGENTS.md)** — Mandatory engineering constitution & 8-step lifecycle (read first by AI models).
- **[`CLAUDE.md`](CLAUDE.md)** & **[`.github/copilot-instructions.md`](.github/copilot-instructions.md)** — Tool-specific bridges pointing to `AGENTS.md`.
- **[`docs/ENGINEERING_CONSTITUTION.md`](docs/ENGINEERING_CONSTITUTION.md)** — Full Arabic + English engineering guide, quality gates, and lessons learned.
- **[`docs/UPDATES_AND_RELEASES.md`](docs/UPDATES_AND_RELEASES.md)** — Differential updater (`qbsdiff` `.injzpatch` + `app-files.zip` + `Setup.exe`), mandatory **`Beta-First Always`** release sequence (even when `Stable` already exists), and the 18-file version-bump checklist.
- **[`docs/PROGRESS.md`](docs/PROGRESS.md)** & **[`docs/ROADMAP.md`](docs/ROADMAP.md)** — Shipped releases log and roadmap.

## Version Lifecycle & GitHub Sync

- **`v0.1.0-alpha.*` (Stages 0–7)**: Incremental full-feature migration from Laravel (`injezly_cafe_laravel`) to Rust + PostgreSQL + IIDS.
- **`v0.2.0-beta.*` (Stages 8–9)**: Embedded PostgreSQL all-in-one Windows installer, differential binary updater, parity fixes, and new features.
- **`v1.0.0` (Stage 10+)**: Production-ready Stable releases; every post-stable fix or feature starts on a new **`beta`** cycle (`v1.0.1-beta.1` / `v1.1.0-beta.1`) first (with full `Setup.exe` + `.injzpatch` delta) before promotion to `stable`.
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
