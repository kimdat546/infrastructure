# Dashboard — static TypeScript preview

A dependency-free, presentation-only prototype of the dated inventory and FinOps snapshot. SvelteKit remains the target, not installed yet. No API, live telemetry, authorization or mutation controls. Uses warm tactile design tokens, system fonts and light/dark color scheme; visual and accessibility audits pending.

From repository root with Node 22 and installed TypeScript (validated 5.8.3):

```sh
bash apps/dashboard/validate-preview.sh
bash apps/dashboard/validate-preview.sh /tmp/infrastructure-preview.html
```

Open the generated local HTML; keep it private because it contains inventory and billing observations. The validator compiles to a temporary directory, tests synthetic and repository snapshots, and removes intermediate files. Missing/malformed required fields reject; null amounts remain Unknown; historical credits are not current balances. No network or package installation required. The prototype targets the specific 2026-12-18 report shape; versioned Rust API contracts and SvelteKit integration remain pending. Rust owns policies and authorization. Never use this view as a quota or execution gate.
