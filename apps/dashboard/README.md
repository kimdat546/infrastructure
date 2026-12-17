# Dashboard — planned

Not implemented or deployed. Start with read-only JSON reports and unknown/stale indicators; proposed modules: inventory, connection status, costs/credits, provider quotas, host telemetry, deployment and backup health. Consider a dedicated Cloudflare Worker + D1 after budget and provisioning approval. No public administrative endpoint; use existing tailnet or approved Access configuration. No live controls until permission and approval gates exist.

Owner-approved direction: SvelteKit + TypeScript presentation, custom Retro Tactile design per [DESIGN.md](../../DESIGN.md). No framework installed yet. Rust backend owns all policies and authorization. Static fixture-driven component gallery first.
