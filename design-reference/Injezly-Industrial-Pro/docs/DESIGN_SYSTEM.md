# Injezly Industrial Design System (IIDS)
**Version 1.0.0 · Industrial Pro · Design handoff**

## 1. Authority and scope
The user approved direction 03, Industrial Pro. `reference/03-original-cashier.html` is the exact approved prototype, and `previews/03-original-cashier.png` is its original preview. Preserve them as visual baselines. The other four role pages and component gallery are proposed extensions of this identity; their workflows and sample data are illustrative, not final business rules. The new pages use shared `assets/industrial.css`; the original remains standalone. This package is a local HTML reference, not production application code. No source repository was inspected.

## 2. Brand character
Graphite surfaces, precise grid, restrained orange accents, clear typography, crisp one-pixel borders. Prioritize operation speed and legibility over decoration. No gradients, glassmorphism, excessive rounding, heavy shadows, neon, large decorative hero sections or gratuitous animation. Accent orange identifies the main action, selected navigation and focus; do not paint every card orange. Reserve green, amber, red and blue for semantic state with text labels. The orange coffee/lightning mark and `injezly. cafe` wordmark are the existing prototype concept, not a separately approved final logo. Retain it for reference; do not invent replacement marks during implementation.

## 3. Color system
Use `tokens/design-tokens.json` for exact hex values and `tokens/tokens.css` as the semantic mapping. Canvas #101113; rail #151619; surface #181A1E; raised #1E2025; hover #26292E; border #2B2E34; foreground #F1F2F4; muted #8E939E; accent #FF783E; on-accent #171211. Accent hover #FF905E; accent subtle #2C211D. Use #41444C for stronger separation when needed. Semantic colors added for the extended roles: success #68C99B, warning #EFBD69, danger #FF8585, info #88B7CA. See component gallery for pairings.

Computed WCAG contrast ratios for selected solid-color pairs (not a full accessibility audit):

| Pair | Ratio |
|---|---:|
| text on canvas | 16.86:1 |
| text on panel | 15.55:1 |
| muted on panel | 5.66:1 |
| onAccent on accent | 7.08:1 |
| accent on panel | 6.64:1 |
| success on successBg | 6.67:1 |
| warning on warningBg | 8.06:1 |
| danger on dangerBg | 6.32:1 |
| info on infoBg | 6.66:1 |

Target WCAG 2.2 AA for production. Do not use the low-contrast decorative border as the sole indicator of input boundaries or focus; use stronger border and focus ring where required. Audit all original tiny labels, muted controls, hover/disabled states and icons before release. White text on orange is not the intended primary button combination; use dark on-accent text.

## 4. Typography and iconography
Latin: Inter; fallback Segoe UI, Arial, sans-serif. Arabic: IBM Plex Sans Arabic; fallback Segoe UI, Tahoma. Mono for product codes only. Font binaries are not included; bundle properly licensed local fonts in production. Body 13px/1.45, secondary 11–12px, button 13–15px semibold, section title 15px, page heading 29–30px bold, financial total 31px/750, KDS timer 24px and item 17px minimum in these specimens. Use tabular numerals and stable formatting for totals, quantities, timers and IDs. Heading tracking -0.055em, technical eyebrows uppercase with 0.12em tracking (do not apply Latin tracking to Arabic). Existing SVG line icons are included locally for reference; choose one consistent Lucide-style icon family in the React implementation. Do not substitute emoji for operational icons.

## 5. Layout and spacing
4px grid for new work; the approved prototype contains specific optical exceptions documented in JSON, which must not be silently normalized if it changes the appearance. Desktop rail 76px, top bar 72px, content padding roughly 26–28px, 10–14px gaps, 365px POS ticket panel (330px narrow / 400px wide). Cards 8px radius, controls 6px, inputs 7px, dialog 12px. Avoid rounded-pill primary buttons. Compact management density for tables; standard density for general forms; touch mode for POS/waiter/KDS. 48px recommended minimum touch target, 52–54px primary actions. Original small quantity controls are 25px visually: expand interactive hit area or use larger controls for production touch hardware without altering the general visual language.

## 6. Role layouts
| Role | Reference | Design pattern |
|---|---|---|
| owner `/admin` | 01-owner.html | KPI row, sales/branch comparison, scoped orders table; management density |
| branch_manager `/branch-manager` | 02-manager.html | branch metrics, inventory alerts, product availability switches, staff table |
| cashier `/cashier` | 03-original-cashier.html | category bar, search, product grid, persistent ticket/cart, totals, payment dialog |
| waiter `/waiter` | 04-waiter.html | floor filter, large table cards, selected-table detail, ticket actions |
| employee `/employee` | 05-kitchen.html | oldest-first tickets, category grouping, elapsed-time labels, state actions |
| shared | 06-components.html | palettes, typography, buttons, states, switches, RTL specimen |

These screens are not a complete sitemap. Add the other pages from the verified business requirements, reusing the same shell and primitives. Navigation in the new HTML references switches between design specimens, not real authorized roles. Production navigation must be role-specific and cannot grant permissions.

## 7. Components and state contracts
- AppShell: role-scoped rail and topbar; branch context visible; keyboard navigation; avoid mixing global and branch scopes.
- Button: primary orange / dark text; secondary raised / subtle border; destructive red semantic with confirmation; loading preserves size and prevents duplicate submits; keyboard focus visible. Avoid more than one dominant CTA per local action group.
- Input and Select: label, placeholder, focused, error/help text, disabled, autocomplete as appropriate. Validation must not rely on color alone.
- DataTable: compact header, aligned numbers, row separators, filters, pagination, loading/empty/error/retry. Sort controls explicit. No cross-branch data leakage.
- ProductCard: icon, name, variant/code, price, quantity marker; selected accent outline. Out-of-stock cannot be added; distinguish disabled vs unavailable and give reason.
- OrderPanel: order type, table/customer as needed, line items and variants, quantities, subtotal, configured taxes/discount, total, primary action. Prevent double submits; keep totals visible. Confirm clearing a nonempty ticket.
- PaymentDialog: explicit method, amount, remaining/change, failure/retry, receipt action; no silent success. Print failure must not duplicate payment. Use server-calculated authoritative amounts.
- TableCard: table ID, seats, area, text state; selection distinct from state; don't infer reservation/occupancy solely by color.
- KitchenTicket: order ID, type/table, elapsed timer, item category, quantity, modifiers and state; prioritize oldest; status line and text, not color alone. Separate preparing, ready and handoff. Escalation threshold comes from configuration, not demo ages.
- Feedback: status toast for confirmed noncritical success, persistent inline errors for failures, confirm destructive operations, skeletons with fixed dimensions, explicit no results and reset action.

## 8. RTL, desktop, and offline
Use one component tree with document `dir`/`lang`, CSS logical properties, mirrored nav and ticket placement where useful, and bidi isolation (`bdi`/`dir=ltr`) around amounts, IDs and timestamps. Keep translated labels natural and audit wrapping. The included RTL specimen is a localized component example, not a full Arabic app. Use 1440×1000 reference viewport, test 1920×1080, 1366×768 and 1024×768 touch targets; responsive fallback at smaller widths. No network-loaded fonts, images, icons or CDN dependencies in reference package. The original POS contains its own breakpoint rules; adapt production layouts to hardware and preserve readable content without horizontal scroll outside data tables. Use reduced motion; 150ms transitions, 200ms feedback. Clearly differentiate online/offline, stale data, reconnecting and queued actions; never fake synchronization. Native window title bar, printing and Tauri integration are not represented by browser mockups.

## 9. Engineering integration
Recommended: unified React/TypeScript, semantic CSS variables, optional shadcn/ui primitives with chosen accessible primitive library, local assets. Map CSS variables via `tokens/tokens.css`; avoid the default shadcn appearance. Use reusable components, not copied role-specific stylesheets; separate domain data and visual state. Rust/Tauri/Axum/SQLx design is outside this UI package. Enforce branch/role authorization server-side, use private authorized realtime subscriptions, idempotent payment/order commands, precise decimal financial math, configured tax/discount rules and reliable print handling. Do not derive production business logic from sample JavaScript or the original demo 14% tax.

## 10. Acceptance checklist
- Visually compare role pages against the approved screenshot at reference viewport; retain graphite hierarchy and exact orange accent.
- Compare desktop compact and touch densities; verify usable keyboard focus, accessible names, contrast, reduced motion and real RTL.
- Verify all role boundaries, branch scope, state transitions, stale/offline states, errors, printing and transactional idempotency with authoritative backend tests.
- Use fixed seeded fixtures for screenshot regression, without real customer data.
- All production changes should be reviewed; do not treat this visual approval as approval to replace the database/backend or publish a release.

## 11. Package references
Open `index.html` from the extracted folder. Screenshots in `previews/` are rendered visual references; open HTML to inspect interactions. See `CODEX_HANDOFF.md` for implementation instructions. Design tokens are machine-readable. All new role data is fictional and local to the individual page; there is no cross-page persistence, kitchen sync, actual payment, or backend connection.
