# Planned modules

Future modules: orchestrator, Docker Sandbox lifecycle, Cloudflare inventory and billing, Coolify read client, telemetry and FinOps. Phase 1 had no provider adapters. Phase 2 adds read-only GitHub and Cloudflare FinOps adapters; live tests remain disabled pending approval. Each adapter needs a least-privilege credential, mock tests, explicit timeout and redaction. Fail closed when a budget or target identity is unknown.

- [FinOps collectors](finops/README.md)
