---
name: tech-currency-and-docs
description: >-
  Verify up-to-date, version-specific documentation and breaking changes for
  every library and framework used in Injezly Cafe Rust before coding or
  upgrading dependencies. Use when integrating new APIs, fixing version-specific
  compiler or runtime behavior, or upgrading Cargo.toml / web/package.json.
---

# Tech Currency & Version-Accurate Docs (`Injezly Cafe Rust`)

Powered by **Context7** ([`upstash/context7`](https://github.com/upstash/context7))
via MCP server `context7_context7` (`resolve-library-id` -> `query-docs`),
with official upstream docs/changelogs as fallback.

## Pinned Stack Baseline (`v1.0.0` — Verify in `Cargo.toml` & `web/package.json`)

- **Backend:** `axum 0.8`, `sqlx 0.8` (runtime queries only), `tokio 1`, `tower 0.5`, `tower-http 0.6`, `rust_decimal 1`, `thiserror 2`, `ed25519-dalek 2`, `reqwest 0.12`, `qbsdiff 1.4`, `zip`
- **Database:** `PostgreSQL 16` (`16.16` Windows embedded runtime)
- **Desktop:** `Tauri 2.4` (`@tauri-apps/cli ^2.4.0`, Rust `cafe-desktop`, WebView2)
- **Frontend:** `React 19`, `TypeScript 5.8`, `Vite 6.2`
- **Edge / AI Proxy:** `Cloudflare Workers` (`injezly-ai-proxy`)
- **Installer / Testing / CI:** `Inno Setup 6`, `GitHub Actions`, `k6`, `cargo-audit`, `Playwright` (E2E patterns)

## Mandatory Workflow

1. **Read Actual Pinned Version First:**
   - Before searching docs or writing code against a library API, inspect `Cargo.toml` / `web/package.json` to confirm the exact major.minor version in this workspace.
2. **Fetch Current Docs via Context7 (Not Stale Memory):**
   - Call `resolve-library-id` (e.g., `axum`, `sqlx`, `tauri`, `react`, `vite`, `postgresql`, `cloudflare-workers`).
   - Call `query-docs` targeting the pinned version and exact symbol/API (e.g., Axum `0.8` `{id}` routing, Tauri `2` capabilities, React `19` hooks, SQLx `0.8` pool options).
   - If Context7 is unavailable or disconnected, check official documentation/release notes via web search.
3. **Cross-Check Against Project Red Lines:**
   - Even if upstream docs show `sqlx::query!` or Tauri v1 examples, **Injezly Cafe Rust constitution rules win** (e.g., Runtime SQLx only, `rust_decimal` money math).
4. **Before Any Dependency Upgrade:**
   - Read breaking changes/migration notes between current and target versions.
   - Check security advisories (`cargo audit` / `npm audit`).
   - Apply one logical upgrade group at a time and pass full non-regression verification (`non-regression-verification` skill) + all 4 GitHub `CI` jobs.
5. **Supply-Chain & External Skill Hygiene:**
   - Before adopting any external Rust crate, npm package, or agent skill from GitHub/registries, verify maintainer reputation, recent maintenance, and security advisories (`cargo audit` / `npm audit`).
   - Inspect raw source directly before integration — **never** blindly run untrusted third-party installer scripts (e.g., unvetted `npx skills add` post-install hooks).
