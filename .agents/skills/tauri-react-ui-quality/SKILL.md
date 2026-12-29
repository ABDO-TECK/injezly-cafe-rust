---
name: tauri-react-ui-quality
description: >-
  Apply modern Tauri v2, React 19, TypeScript 5.8, and IIDS v1.0 UI quality,
  performance, RTL/LTR, and Dark/Light theme rules. Use when editing web/src
  components, hooks, CSS tokens, or crates/cafe-desktop Tauri v2 configuration.
---

# Tauri v2 + React 19 + IIDS UI Quality (`Injezly Cafe Rust`)

Adapted from [`full-stack-skills/tauri-skills`](https://github.com/full-stack-skills/tauri-skills)
and [`vercel-labs/agent-skills`](https://github.com/vercel-labs/agent-skills)
(`react-best-practices`, `web-design-guidelines`).

## Tauri v2 Desktop Rules

- Use modern **Tauri v2** APIs and `capabilities/` ACL JSON permissions; **never** copy legacy Tauri v1 `allowlist` patterns.
- Keep IPC commands minimal, typed, and validated on the Rust side.
- Ensure closing the desktop window (`X`) cleanly stops Axum, `pg_ctl -m fast`, and child processes.
- Keep `force_production = !cfg!(debug_assertions)` intact in release desktop builds (`APP_ENV=production`).

## React 19 & TypeScript Performance Rules

1. **Eliminate Request Waterfalls:**
   - Start independent fetches in parallel with `Promise.all` instead of chaining sequential `await` calls.
   - Guard async effects with cancellation/mounted flags so stale branch switches cannot overwrite fresh state.
2. **Prevent Unnecessary POS Re-Renders:**
   - Memoize heavy filtered catalog/order lists (`useMemo`) and stabilize callbacks passed into large product grids or tables.
   - Clean up WebSocket listeners, timers, and `AbortController` instances on unmount.
3. **Strict Type Safety:**
   - Keep `web/src/lib/api.ts` types aligned with Rust response structs (`rust_decimal` serialized as string where applicable).
   - Never leave unused imports/variables — `npm run typecheck` (`tsc --noEmit`) must exit `0`.

## IIDS v1.0 Design, Accessibility & Theme Rules

1. **Dark & Light Themes (Both First-Class):**
   - Always use semantic CSS custom properties from `web/src/styles/tokens.css`.
   - Never hardcode dark hex backgrounds/borders in components, modals, `ErrorBoundary`, or inline styles.
2. **Bilingual `RTL` (Arabic) & `LTR` (English):**
   - Wrap every user-visible string in `t(ar, en)`.
   - Pass `lang` (`ar`/`en`) from `injezly_lang` to print/preview endpoints.
   - Use logical CSS properties (`margin-inline`, `padding-inline`, `text-align: start`) where possible and verify switch controls don't compress when Arabic labels wrap.
3. **Table & Layout Invariants:**
   - **NEVER** put `.ids-num` (`display: inline-block`) directly on `<td>` or `<th>`; keep table cells `display: table-cell` and wrap the value in `<span className="ids-num">`.
   - Use `AppShell` `viewportFit` on desktop POS so checkout controls stay visible without vertical page scroll even with top trial/alert banners.
   - Wrap dialog footer actions cleanly (`flex-wrap: wrap`) so no button is clipped on smaller screens.
   - Use `<MultiSelect>` instead of raw checkbox lists when selecting products, modifiers, raw materials, or merged tables.
