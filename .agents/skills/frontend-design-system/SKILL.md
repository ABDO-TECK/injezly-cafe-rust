---
name: frontend-design-system
description: >-
  Craft polished, high-contrast, bilingual RTL/LTR UI/UX grounded in IIDS v1.0
  tokens across Dark and Light themes, with POS touch ergonomics, complete
  loading/empty/error states, and WCAG AA accessibility. Use whenever creating
  or redesigning pages, modals, dashboards, POS screens, reports, or print
  previews under web/src/.
---

# Frontend Design System & UI Craft (`Injezly Cafe Rust`)

Inspired by [`anthropics/skills`](https://github.com/anthropics/skills)
(`frontend-design`), [`vercel-labs/agent-skills`](https://github.com/vercel-labs/agent-skills)
(`web-design-guidelines`), and `podo/design-agent-skills`.

## When to Activate

Activate whenever you:
- Create a new page, workspace view, modal, drawer, dashboard, or report under `web/src/`.
- Redesign POS checkout, KDS/kitchen, waiter table management, owner analytics, or settings views.
- Refine print/receipt previews, visual hierarchy, spacing, typography, or accessibility.

## 1. IIDS v1.0 Visual Identity & Anti-Slop Standard

- Respect the visual token baseline in `design-reference/Injezly-Industrial-Pro/` (read-only) and implement via semantic custom properties in `web/src/styles/tokens.css`:
  - Industrial Dark canvas (`#101113`), elevated surface (`#181A1E`), crisp industrial orange accent (`#FF783E`).
  - Matching semantic tokens in **Light theme** so both themes feel intentionally crafted — never inverted or washed out.
- **Avoid generic unstyled output:** Never ship raw browser buttons/inputs, low-contrast grey-on-grey labels, inconsistent corner radii, cluttered borders, or hardcoded dark hex colors inside components, modals, `ErrorBoundary`, or inline styles.
- Reuse shared primitives under `web/src/components/iids/` (`AppShell`, `DataTable`, `MultiSelect`, buttons, badges, dialogs, stat cards) before inventing ad-hoc CSS.

## 2. Visual Hierarchy, Typography & Tabular Data

- Establish unmistakable hierarchy: one clear page title, concise contextual subtitle/toolbar, focused primary action (orange accent), subdued secondary actions, and destructive actions clearly differentiated.
- Keep consistent spacing rhythm (card padding, grid gaps, form field spacing) and sharp scannable alignment.
- Always render monetary amounts, quantities, invoice numbers, and timestamps with `tabular-nums`:
  - **Table invariant:** NEVER place `.ids-num` (`display: inline-block`) directly on `<td>` or `<th>`. Keep cells `display: table-cell` and wrap the value in `<span className="ids-num">`.
- Keep copy tight and operational — cafe staff scan screens under peak-hour pressure.

## 3. POS & Cafe Ergonomics

- Primary touch/mouse targets (POS product tiles, pay buttons, table tiles, quick filters, KDS action buttons) must be comfortably sized (`>= 40px–44px` height/hit area) with clear visual separation to avoid mis-taps.
- Support fast keyboard/shortcut flows on cashier and search screens with visible `:focus-visible` outlines.
- Use `viewportFit` on desktop POS so totals and checkout controls stay visible without vertical page scroll even when alert/trial banners appear.
- Every interactive control must show distinct **default, hover, active, focus-visible, loading, and disabled** states.

## 4. True Bilingual `RTL` (Arabic) & `LTR` (English) Parity

- Wrap every user-visible string (labels, placeholders, tooltips, empty states, errors, confirmation dialogs, aria-labels) in `t(ar, en)`.
- Prefer logical CSS properties (`margin-inline`, `padding-inline`, `inset-inline`, `border-inline-start`, `text-align: start`) instead of hardcoded `left`/`right`.
- Mirror directional icons (chevrons, back/next arrows) appropriately in `RTL`, while keeping brand marks, numbers, and timestamps properly oriented.
- Ensure Arabic labels with longer wording never clip, overlap, or collapse toggles/badges/table headers; wrap modal footer button groups cleanly (`flex-wrap: wrap`).
- Pass active `lang` (`ar`/`en`) to print/preview endpoints so printed output matches the operator's locale.

## 5. Complete UI State Coverage & Accessibility (WCAG AA)

Every async screen or panel MUST handle all 4 states cleanly:
1. **Loading:** Structured skeleton or inline spinner with preserved layout stability (avoid jarring jumps).
2. **Empty:** Friendly icon/message explaining why it is empty + clear primary action (when permitted by role).
3. **Error:** Recoverable error banner/card with actionable message and **Retry** button (never blank screens or raw stack traces).
4. **Offline / Reconnecting:** Non-destructive status notice for LAN/WebSocket drops without losing in-progress cart state.

Accessibility minimums:
- Text contrast `>= 4.5:1` (`>= 3:1` for large text and UI boundaries) in **both** Dark and Light themes.
- Semantic HTML (`<button>`, `<label htmlFor>`, `<dialog>`/`role="dialog"`, `<table>` headers, `aria-label` on icon-only buttons).
- Keyboard navigation (`Escape` closes modals, focus returns to trigger, tab order stays logical).

## Verification Checklist

- Inspect modified views in **Dark + Light** themes and **Arabic (`RTL`) + English (`LTR`)**.
- Check desktop POS viewport (`viewportFit`) and narrow/tablet widths for clipping, overflow, or wrapped button overlap.
- Check printed/exported layout if the change touches receipts, KDS slips, or reports.
- Run `npm run typecheck` and `npm run build` in `web/` — both must exit `0`.
