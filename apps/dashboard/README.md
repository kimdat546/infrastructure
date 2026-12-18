# Infrastructure Dashboard — SvelteKit + TypeScript

The private Workers build uses dated inventory and the [signed API](../../runbooks/PRIVATE_DASHBOARD.md). The default demo is a synthetic SvelteKit app following [DESIGN.md](../../DESIGN.md). All eight routes implemented: Overview, FinOps, Compute, Machines, Projects, Network, Activity, Policies. The six additional routes are read-only evidence views with unknown/not-connected fields, disabled actions and no loaded real records. [CI 50141230562](https://github.com/kimdat546/infrastructure/actions/runs/50141230562): all gates pass, including 4 Chromium tests. Rust CLI produces contract v1, strict TS decoder validates it. No live credentials, authorization or provider calls; generated demo ignored by Git.

## Local validation
From repository root with trusted Rust and cached locked dependencies:
```sh
bash apps/dashboard/prepare-demo.sh
cd apps/dashboard
npm ci --ignore-scripts --no-audit --no-fund
npm run check
npm run build
./node_modules/.bin/playwright install chromium
npm test
npm run dev
```
Use approved registry/browser downloads only. Static build output is local; no deployment. Full dependency and accessibility review pending.

## Rendered preview
Actual Chromium screenshots from [green CI 50130079564](https://github.com/kimdat546/infrastructure/actions/runs/50130079564): [Overview light](docs/preview/overview-light.jpg), [FinOps dark](docs/preview/finops-dark.jpg), [FinOps mobile](docs/preview/finops-mobile.jpg). Three browser tests pass; tested contrast minima 5.49:1 and 7.08:1. Mobile tables scroll horizontally; a narrow-screen scroll hint is now added. Screenshots reflect the older two-route build. Not a full WCAG audit.

## Earlier static prototypes
`bash apps/dashboard/validate-gallery.sh /tmp/infrastructure-gallery.html` validates Rust-to-TS synthetic contract and gallery, no live data.
`bash apps/dashboard/validate-preview.sh /tmp/infrastructure-preview.html` validates the dated inventory preview; keep generated output private. Requires installed Node/TypeScript; no network. Unknowns stay null and historic amounts never imply live quota. Both legacy CJS test files have been replaced with strict TypeScript .cts tests under src; shell scripts compile to temporary CJS outputs and run the native Node test runner. CI 50134168350 passed 7 tests. Generated JS remains build output.
Post-retirement [CI 50134635458](https://github.com/kimdat546/infrastructure/actions/runs/50134635458) passed; old CJS source files are absent from the active branch.

Private build: `VITE_INFRA_PRIVATE=1 npm run build` (after normal demo preparation); `./node_modules/.bin/playwright test --config playwright.private.config.ts` tests mocked same-origin API. Default build remains synthetic demo. Private mode refuses malformed/denied responses and does not substitute demo data. CI 50209325931 passed both builds, 4 demo and 2 private browser tests. Private serving and Access are deployed. The owner confirmed sign-in on the original release. The current private suite has three tests, including inconsistent provider data. See the [snapshot and deployment guide](../../runbooks/PRIVATE_DASHBOARD.md).
