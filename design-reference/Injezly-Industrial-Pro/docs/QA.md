# Browser QA

Chromium (headless) · HTML loaded with local CSS, JS and image assets inlined for browser checks (direct file and localhost navigation blocked by sandbox policy) · 1440×1000 screenshots for new pages · original preview preserved.

- 01-owner.html: rendered, heading visible
- Owner branch order filter: pass
- 02-manager.html: rendered, heading visible
- Manager availability toggle: pass
- 03-original-cashier.html: rendered, heading visible
- Original POS search and add-item interaction: pass
- 04-waiter.html: rendered, heading visible
- Waiter floor filter, table selection and transition: pass
- 05-kitchen.html: rendered, heading visible
- Kitchen status filter and ticket transition: pass
- 06-components.html: rendered, heading visible
- Component switch: pass
- Reference hub: six loaded preview images and links
- Reference hub link targets verified on disk (direct navigation blocked by sandbox)
- 01-owner.html: 1366×768 no page-level horizontal overflow
- 02-manager.html: 1366×768 no page-level horizontal overflow
- 03-original-cashier.html: 1366×768 no page-level horizontal overflow
- 04-waiter.html: 1366×768 no page-level horizontal overflow
- 05-kitchen.html: 1366×768 no page-level horizontal overflow
- 06-components.html: 1366×768 no page-level horizontal overflow
- No uncaught page errors in these checks.

Limitations: smoke tests only; no real backend, printing, payment, realtime, cross-page persistence, full RTL, full contrast audit or hardware verification. Original reference untouched; screen height may require vertical scrolling.

Original HTML and original PNG verified byte-for-byte against the files supplied in this conversation.
