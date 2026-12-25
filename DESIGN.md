# Infrastructure design system

The dashboard projects the shared [platform contracts](runbooks/SHARED_PLATFORM.md). It is not a chat application. A future project selector must scope evidence, freshness, authorization and recovery target together; hiding a button in the browser is not isolation.

Status: owner-approved direction, 2026-12-17. The approved Retro Tactile tokens below are used by the SvelteKit Overview and machine details. Inspired by the tactile buttons, warm surfaces and dense live-event tables in PostHog reference screenshots; independent identity, no copied logo, illustrations or source.

## Experience
Developer Control Center: desktop-tool feel, data-dense but legible, keyboard-friendly, predictable, fast. Retro Tactile / soft neo-brutalism: solid colors, thin visible borders, modest radii, crisp lower-edge shadows, no gradients or decorative glass. Avoid generic SaaS grids of oversized cards, oversized headings, excessive badges, ornamental animation and identical panels. Prioritize table/list/detail workflows and meaningful information hierarchy.

## Tokens
| Role | Light | Dark |
|---|---|---|
| Canvas | #ECE6D8 | #25211F |
| Surface | #FBF7EE | #302B27 |
| Border | #B9AB96 | #655950 |
| Text | #2C2722 | #F1E8D9 |
| Muted | #60564B | #C9BCAC |
| Primary | #EBA332 | #EBA332 |
| Focus | #235BA7 | #82A9ED |
| Edge | #826F59 | #9E8870 |
| Meter | #776956 | #BAA992 |
| Good | #28623E | #91C99E |
| Warn | #79501A | #EEB66B |
| Danger | #A12824 | #FFAAA4 |

Keep the approved tokens. Check foreground/background pairs for WCAG 2.2 AA. Good is reserved for positive status (online dot or check mark); normal overview uses neutral surface. Normal meters are warm gray; links and idle controls use ink. Focus blue is reserved for focus rings and chart traces; amber marks only the logo and selected controls. Static sections have light borders, no shadow. Warning and danger have their own semantic colors with a text label, never the primary color alone. Primary button text dark on amber in either theme. Default to system sans for UI and system mono for logs, IDs and tabular metrics; no external font requirement. Spacing 4px base (4/8/12/16/24/32); radius 6–8px; 1px border; shadows only where depth conveys interaction.

## Tactile controls
Primary button amber with thin darker border and 3–4px solid bottom edge, secondary warm off-white with matching edge, danger restrained red. Press translates down 2–3px while reducing hard shadow. Hover changes surface subtly; focus-visible outline must be distinguishable; disabled removes depth, explains why, never mimics enabled. Loading retains layout, prevents repeated submission. Respect prefers-reduced-motion. Transitions 80–150ms, no layout jitter. Use native button semantics and accessible names. Never hide destructive confirmation or authorization behind animation.

## Layout and navigation
One Overview (/) with three machine detail pages at /machines/mac/, /machines/thinkpad-e480/ and /machines/vps/. No sidebar, navigation menu, breadcrumb or command palette. Compact header with product name, last update and theme switch. A healthy Overview opens with a compact single check line; otherwise group actionable items by severity and collapse missing evidence. From 1000 px, stack machine cards on the left and services on the right; otherwise stack those sections in reading order. Machine pages show history, technical detail and relevant update events. Vietnamese UI uses familiar technical terms (CPU, RAM, Disk, online, requests, Actions, build, backup) and ICT timestamps with UTC explicitly identified where used. Status text plus symbol (not color alone), concise dates, keyboard and touch support. Mobile retains the overview hierarchy and a single-column history without horizontal overflow. Show empty/loading/error/stale states; no real-time claim when data is snapshot.

## Security and cost UX
Read-only initially. Every metric labels source, observed time, units, actual vs estimated vs unknown. Unknown never appears as zero or green. No secrets or raw credentials/logs in UI. Show blocked reason and explicit reviewed job details; server-side authorization, ownership, approval and budget checks remain authoritative. Dangerous actions disabled until implemented and authorized; no action by name alone, no misleading success or optimistic deletion. Show confirmation and verified completion separately.

## Implementation direction
SvelteKit + TypeScript presentation only; CSS custom properties and custom tactile components, Tailwind for utility layout where useful, Bits UI or other accessible headless primitives after review, Lucide, ECharts and TanStack Table candidates only when needed. Do not install all libraries upfront. Avoid default shadcn look. Build a small component gallery and static sample screens before dashboard implementation; validate light/dark, keyboard, responsive layouts, contrast and reduced motion. Current implementation: one Overview and three machine detail routes, read-only with fixture and private builds; light/dark, keyboard, desktop/mobile testing and synthetic previews. Full accessibility/visual audit pending. See [rendered previews](apps/dashboard/README.md#rendered-preview). The private dashboard is deployed behind Cloudflare Access at infra.hypercoding.dev (see runbooks/PRIVATE_DASHBOARD.md). No hand-authored legacy JS in final frontend or tests; generated browser JS is normal.
