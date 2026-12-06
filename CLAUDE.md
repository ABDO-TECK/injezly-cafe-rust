# CLAUDE.md — Project Instructions for Claude Code

This repository uses **[`AGENTS.md`](AGENTS.md)** as its single authoritative engineering constitution. Read [`AGENTS.md`](AGENTS.md), [`docs/ENGINEERING_CONSTITUTION.md`](docs/ENGINEERING_CONSTITUTION.md), and [`docs/UPDATES_AND_RELEASES.md`](docs/UPDATES_AND_RELEASES.md) before starting any task, and inspect [`docs/PROGRESS.md`](docs/PROGRESS.md) first to see the latest release and workspace state.

## Critical Summary (Always Obey)

1. **Workspace boundary:** Only modify `c:\xampp\htdocs\injezly_cafe_rust`. Never touch `c:\xampp\htdocs\injezly_cafe_laravel` or `design-reference/Injezly-Industrial-Pro/`.
2. **8-Step Lifecycle:** Reproduce & verify root cause → Create/update a GitHub Issue (`gh issue create`) → Implement cleanly + add tests → Run `npm run typecheck && npm run build` in `web/` → Bump version in the 18 release files → Push to `main` and wait for **100% green GitHub `CI`** → Tag `vX.Y.Z-beta.N` to release → Update `docs/PROGRESS.md`, close issue, verify `HEAD == origin/main`.
3. **Beta-First Always:** Every fix or feature ships to `beta` (`vX.Y.Z-beta.N`) **first**, even if a `stable` version (`v1.0.0+`) is already live. Every release MUST include the full `Windows-x64-Setup.exe` alongside `.injzpatch` delta and `app-files.zip`. Promote to `stable` (`vX.Y.Z`) only after verification/approval.
4. **Runtime SQLx only:** Never use `sqlx::query!` macros; use `sqlx::query` / `query_as` / `query_scalar`.
5. **Protected customer paths:** Never touch `pgsql/`, `pgdata/`, `backups/`, `updates/`, `.env`, `unins000.*` in updater logic, and never commit secrets or PATs.
6. **PowerShell 5.1:** On Windows shells, chain commands with `;` and check `$LASTEXITCODE` (do not use `&&` or `||`).
