# Dashboard — static TypeScript preview

A dependency-free, presentation-only prototype of the dated inventory and FinOps snapshot. SvelteKit remains the target, not installed yet. No API, live telemetry, authorization or mutation controls. Uses warm tactile design tokens, system fonts and light/dark color scheme; visual and accessibility audits pending.

From repository root with Node 22 and installed TypeScript (validated 5.8.3):

```sh
bash apps/dashboard/validate-preview.sh
bash apps/dashboard/validate-preview.sh /tmp/infrastructure-preview.html
```

Open the generated local HTML; keep it private because it contains inventory and billing observations. The validator compiles to a temporary directory, tests synthetic and repository snapshots, and removes intermediate files. Missing/malformed required fields reject; null amounts remain Unknown; historical credits are not current balances. No network or package installation required. The prototype targets the specific 2026-12-18 report shape; versioned Rust API contracts and SvelteKit integration remain pending. Rust owns policies and authorization. Never use this view as a quota or execution gate.

## Synthetic Rust-driven component gallery

`bash apps/dashboard/validate-gallery.sh /tmp/infrastructure-gallery.html` generates a local preview from `cargo run --locked --offline -p infra-finops-json --bin infra -- demo`. Requires Rust, cached locked dependencies, Node and TypeScript. Demo only; no live command, credentials or private snapshot. Contract schema in `contracts/dashboard-demo-v1.schema.json`; TypeScript decoder adds cross-field checks. Gallery follows DESIGN.md, system/light/dark theme, semantic compact tables, keyboard focus, responsive sidebar, tactile links, disabled compute and expandable evidence. This is pre-SvelteKit component validation, not deployed UI; browser/contrast/a11y review pending.

Validated on GitHub Actions 50126011836: 46 Rust tests and 3 TypeScript gallery integration tests, generated HTML from CLI output. Browser/visual accessibility audit and SvelteKit still pending.

## SvelteKit dashboard (synthetic-only)

From root, fetch locked Rust dependencies, then `bash apps/dashboard/prepare-demo.sh`. In apps/dashboard use `npm ci`, `npm run check`, `npm run dev` or `npm run build`. Local static output only; no deployment or provider requests. Browser tests use Playwright Chromium. Overview and FinOps are implemented; remaining navigation marked planned. JSON generated solely by Rust demo and ignored by Git. npm lock retained and npm ci verified with scripts disabled. Full dependency audit required before rollout.

Green CI 50127750398: Svelte typecheck, static build and two Chromium smoke tests passed. To reproduce, use `npm ci --ignore-scripts --no-audit --no-fund`, generate demo, run `npm run check`, `npm run build`, `./node_modules/.bin/playwright install chromium`, `npm test`. No full visual/a11y audit or deployment yet.

## Rendered preview

Actual synthetic Chromium screenshots from green run 50130079564: [Overview light](docs/preview/overview-light.jpg), [FinOps dark](docs/preview/finops-dark.jpg), [FinOps mobile](docs/preview/finops-mobile.jpg). Three browser tests pass; tested contrast minima 5.49:1 and 7.08:1. Mobile tables scroll horizontally. No live telemetry or deployment; full accessibility and security audits remain.
