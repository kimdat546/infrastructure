# Infrastructure design system

The dashboard projects the shared [platform contracts](runbooks/SHARED_PLATFORM.md). It is not a chat application. A future project selector must scope evidence, freshness, authorization and recovery target together; hiding a button in the browser is not isolation.

Status: owner-approved direction, 2026-12-17. Base tokens are approved; actual SvelteKit Overview/FinOps use contrast-adjusted variants. Inspired by the tactile buttons, warm surfaces and dense live-event tables in PostHog reference screenshots; independent identity, no copied logo, illustrations or source.

## Experience
Developer Control Center: desktop-tool feel, data-dense but legible, keyboard-friendly, predictable, fast. Retro Tactile / soft neo-brutalism: solid colors, thin visible borders, modest radii, crisp lower-edge shadows, no gradients or decorative glass. Avoid generic SaaS grids of oversized cards, oversized headings, excessive badges, ornamental animation and identical panels. Prioritize table/list/detail workflows and meaningful information hierarchy.

## Tokens
| Role | Light | Dark |
|---|---|---|
| Canvas | #E2E4D8 | #1D201D |
| Surface | #F7F6EE | #292C27 |
| Border | #B8B9AB | #494D43 |
| Text | #242720 | #EAEADE |
| Primary | #EBA332 | #EBA332 |
| Accent | #4878C9 | #82A9ED |
| Success | #48855D | #79B58B |
| Danger | #C65348 | #DD786C |

Use these as base hues; adjust semantic text, border and focus variants for contrast. Do not assume all token combinations meet WCAG 2.2 AA. Primary button text dark on amber in either theme. Default to system sans for UI and system mono for logs, IDs and tabular metrics; no external font requirement. Spacing 4px base (4/8/12/16/24/32); radius 6–8px; 1px border; shadows only where depth conveys interaction.

## Tactile controls
Primary button amber with thin darker border and 3–4px solid bottom edge, secondary warm off-white with matching edge, danger restrained red. Press translates down 2–3px while reducing hard shadow. Hover changes surface subtly; focus-visible outline must be distinguishable; disabled removes depth, explains why, never mimics enabled. Loading retains layout, prevents repeated submission. Respect prefers-reduced-motion. Transitions 80–150ms, no layout jitter. Use native button semantics and accessible names. Never hide destructive confirmation or authorization behind animation.

## Layout and navigation
Desktop sidebar: Overview, Compute, Machines, Projects, Network, FinOps, Activity, Policies. Collapsible, command palette Cmd/Ctrl+K, toolbar filters, tabs with keyboard navigation, optional right-side inspector. Main overview emphasizes quota/credit freshness, lock state, resource connection list and activity feed. Use compact tables with column alignment, readable timestamps, status text plus icon (not color alone), sorting/filtering/pagination, monospace identifiers. Live events inspired by the supplied event table: event, source/resource, time, result; stable rows, pause live updates, no surprising reordering. Mobile: collapse sidebar, allow table scrolling and accessible detail drawer. Show empty/loading/error/stale states. No real-time claim when data is snapshot.

## Security and cost UX
Read-only initially. Every metric labels source, observed time, units, actual vs estimated vs unknown. Unknown never appears as zero or green. No secrets or raw credentials/logs in UI. Show blocked reason and explicit reviewed job details; server-side authorization, ownership, approval and budget checks remain authoritative. Dangerous actions disabled until implemented and authorized; no action by name alone, no misleading success or optimistic deletion. Show confirmation and verified completion separately.

## Implementation direction
SvelteKit + TypeScript presentation only; CSS custom properties and custom tactile components, Tailwind for utility layout where useful, Bits UI or other accessible headless primitives after review, Lucide, ECharts and TanStack Table candidates only when needed. Do not install all libraries upfront. Avoid default shadcn look. Build a small component gallery and static sample screens before dashboard implementation; validate light/dark, keyboard, responsive layouts, contrast and reduced motion. Current implementation: eight synthetic read-only routes, shared evidence tables and blocked actions; prior Overview/FinOps light/dark, keyboard, desktop/mobile tested. Full accessibility/visual audit of expanded UI pending. See [rendered previews](apps/dashboard/README.md#rendered-preview). The private dashboard is deployed behind Cloudflare Access at infra.hypercoding.dev (see runbooks/PRIVATE_DASHBOARD.md). No hand-authored legacy JS in final frontend or tests; generated browser JS is normal.
