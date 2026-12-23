# Infrastructure Dashboard — SvelteKit + TypeScript

The private Workers build uses dated inventory and the [signed API](../../runbooks/PRIVATE_DASHBOARD.md). The default demo is a synthetic SvelteKit app following [DESIGN.md](../../DESIGN.md). The demo navigation retains its eight routes: Overview, FinOps, Compute, Machines, Projects, Network, Activity, Policies. The six additional routes are read-only evidence views with unknown/not-connected fields, disabled actions and no loaded real records. [CI 50141230562](https://github.com/kimdat546/infrastructure/actions/runs/50141230562): all gates pass, including 4 Chromium tests. Rust CLI produces contract v1, strict TS decoder validates it. No live credentials, authorization or provider calls; generated demo ignored by Git.

## Private dashboard navigation (v15)

Five read-only pages: Overview (current machine status and attention), Machines (latest signed samples and hourly history), Resources (inventory), FinOps (traffic, storage and billing), and Activity (updater audit). After Access, old bookmarks for Compute, Projects and Network navigate to Resources; Policies navigates to Overview. The native v1 disconnected response stays supported without probing unsupported machine/audit endpoints. No chart library or new backend endpoint is used.

Only Machines reads `/api/v1/machine-history`: once on entry or Refresh, independent of current samples. 24h/7d change the displayed window without fetching. The seven-day SQL can return 169 hour buckets including the left boundary; the chart shows 24/168 consecutive hour labels ending in the current partial hour. RAM and disk show the ratio of hourly mean used bytes to mean total bytes (not peaks). Temperature is the hourly maximum when a sensor reports degrees; an OS thermal category is not a temperature. Lines join only consecutive observed hours. An isolated hour stays visible as a dot. Missing readings leave a gap and a dash in the accessible table; each metric labels its latest available value and hour. Individual readings show ICT; daily Cloudflare windows retain their UTC boundaries.

Overview warnings describe the latest evidence, not scheduling decisions: silence >15 min; RAM or disk used ≥85%; the pressure/thermal rules in [Machine telemetry](../../runbooks/MACHINE_TELEMETRY.md#local-observation). Overview and Machines share these warning tests. An absent VPS temperature sensor is expected, not incomplete coverage. The Workers reference is the current UTC day only. Missing evidence stays unknown; a stale machine's resource readings are its last sample, not confirmation of current pressure. Signed inventory and its Access checks stay unchanged.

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

### GitHub monthly usage on the private dashboard

The FinOps panel belongs to the **private** workspace. It uses an optional response
from the already authenticated `GET /api/v1/dashboard`, not a browser call to GitHub.
Since v14 the Worker has read the personal account’s current UTC month with its
existing read token. [MonoInfra's v15 check](../../runbooks/PRIVATE_DASHBOARD.md#current-deployment)
confirmed the signed-in panel displays figures.
This is on-demand usage evidence, not an invoice or a scheduled collector.

When the private client sends `X-Infra-View: finops-v1`
with its normal v6 Accept header, the server may return JSON of shape
`{inventory, github_billing_view: {expected_account, expected_period, expires_at_unix, verified_monthly_summary}}`.
A provider failure supplies a fixed `reason` instead of amounts. Ignore this optional view on other pages. Leave older clients' responses unchanged.
`inventory` is the current strict v1–v6 inventory document; the summary is
the Rust adapter's **aggregate** projection, never the raw provider response.
`null` means there is no verified summary, not zero usage.

**The header is not authorization.** Before returning any private bytes, the bridge
must authenticate the owner, resolve the expected GitHub login from the private
owner-account binding and month from the current UTC date, and
compare those to the Rust projection. Never copy expected values from that
projection or accept a requested account identity as proof. Reject wrong-owner
records server-side (client-side rejection is defense in depth). Derive the lease
from the verified Access session expiry, capped at 15 minutes. Require same-origin,
read-only, no-store behavior and a bounded, allowlisted response. Keep fixtures,
real observations and owner-account configuration out of static builds. No report
values in URLs, browser storage, analytics, logs or public artifacts.

The UI checks source/scope, exact fields, grouping and totals, collection time,
bound account/month and lease. A browser without JSON numeric source-text support
can still load legacy inventory but withholds monthly amounts rather than accept
a lossy value (for example, a nonzero quantity parsed as zero). It shows gross, discounts and the **reported** net
separately. When the Rust per-row `amounts_reconcile` flag is false, it flags the discrepancy
without recalculating any amount. The panel keeps per-SKU units and sub-cent values, and does not assign currency
or infer quota, repository costs, invoice amounts or permission to execute jobs.
“Stale” means at least 24 hours old **at refresh**. Refresh, denied access, lost
binding, expiry and restored pages clear or recheck displayed evidence.

From the repository root, zero dashboard dependencies needed for the boundary tests:

```sh
node --test apps/dashboard/tests/github-billing.test.ts
```

With **already cached** locked dashboard dependencies and a generated synthetic demo,
also run `npm run check`, `VITE_INFRA_PRIVATE=1 npm run build` and the private
Playwright suite as above (390px, keyboard scroll, zero vs unknown, wrong owner,
expiry and denied refresh). These are local checks; they are not a deployment.
