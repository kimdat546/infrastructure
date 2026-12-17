# Phase 3C — locked adapter preparation

## Evidence, 2026-12-17
Console https://agentic-platform.docker.com/ and previously verified v0 list/auth remain unchanged. Official references:
- https://docs.docker.com/reference/api/sandboxes/latest/
- https://docs.docker.com/reference/api/sandboxes/latest/operations/getOpenAPIDocument/
- https://docs.docker.com/reference/api/sandboxes/latest/schemas/SandboxCreateRequest/
- https://docs.docker.com/reference/api/sandboxes/latest/operations/execProcess/
- https://docs.docker.com/ai/sandboxes-api/errors/
- https://docs.docker.com/agentic-platform/sandboxes
- https://docs.docker.com/agentic-platform/signup/
- https://docs.docker.com/subscription-billing/plans/docker-agentic-platform/

Search extracts confirm GET /v0/openapi, create collection POST, individual GET/DELETE, exec POST. Create schema excerpt: display_name, timeout_seconds, on_timeout; host must advertise the latter. Exec body references ProcessExecRequest, may resume if auto-resume enabled, rejects idempotency key. No full OpenAPI document obtained; docs opening returned errors. Do not conflate v1 header semantics with v0; verify exact create/delete/exec request schemas, response IDs, feature inputs, network policy, TTL/auto-resume, authorization and async behavior against pinned v0 contract before implementing actual wire payloads. inspectContract is structural inspection only, not a validator or permission.

## Durability and recovery
Use one trusted private local directory outside the repository; no secret values in journal. Atomic temp-file write + fsync + rename + directory fsync; SHA256 detects accidental corruption, not hostile tampering. Exclusive wx lock across processes sharing that directory; never auto-steal after a crash. A stale lock, temp write or corrupt journal blocks work until operator verifies the old process is dead and reconciles provider state. No automatic deletion or retry; even a matching display name is insufficient. Journal stores current job state, not append-only history. Do not use on ephemeral independent GitHub runners; shared durable store and distributed lease/fencing are still required for such topology. No live API sender: sendLive unconditionally throws; prepareRequest returns null wire body and headers. No credential injection, scheduler or workflow. Mock receipt binding and ownership checks must be fed authenticated provider evidence by a future adapter; flags alone cannot authorize mutations. Re-read ownership/status/TTL immediately before any future operation; bind exact job reservation and idempotency semantics. Retain pre-existing IDs and names; never touch mono-reset-log, mono-settings-parity, web-box or any unowned resource. After ambiguous create, do not retry or adopt by name; require manual reconciliation. After exec interruption, do not repeat command. Close only after fresh complete authorized inventory confirms absence; pending delete not closure.

## Cost gate
Docker Agentic Platform is pay-as-you-go; documented usage reporting may lag 48 hours. No documented account-specific hard stop at zero credit was verified. Agent time/model budgets and client timeout are not provider billing caps. Request support confirmation or account UI evidence of enforced zero paid overage before live compute; do not alter card or subscription, do not assume quota protects cash. Preserve $0 cash policy. Prior $185.35 snapshot and May 1 2027 expiry are historical evidence; check fresh balance, eligibility, identity, tariff, concurrent activity, hard-stop and TTL Delete. Micro 5-minute estimated $0.005832, 60-minute reserve $0.069984; estimates only, no guarantee. No model keys or additional charges permitted.

## Offline test
`cargo test --workspace --locked --offline` (current Rust suite). Historical Node tests: immutable pre-retirement revision linked below.
Tested Node 22.16.0, seven tests, including independent-process lock and stale lock after process exit. No cloud requests. Before any separate read-only probe, recheck GitHub quota and approval. No workflow enabled. No live mutation or compute authorized.


## 2026-12-18 — Rust source migration
All maintained Docker JS modules and tests retired from the active tree following [independent legacy and Rust parity CI](https://github.com/kimdat546/infrastructure/actions/runs/50147133634). Historical source and old test commands remain reproducible at [immutable pre-retirement revision](https://github.com/kimdat546/infrastructure/tree/e71be2e9a8f73261a21b09f1068608e41ba551e8). Use `cargo test --workspace --locked --offline` now. Rust core owns rate, credit, preflight, lifecycle, orphan detection and fencing; JSON boundary owns report views, fixed metadata transport and semantic plans; native crate owns versioned checksummed journal and cross-process lock tests. 33 independent planning/cleanup/preflight report cases plus one create-intent case, 27 full credit reports, 27 wire projections, 62 rate/credit vectors retained. The Rust implementation intentionally rejects ambiguous identity and stale/invalid evidence more conservatively. No live mutation transport, authenticated receipt proof, distributed store, production nonce source or actual HTTPS validation. Runtime remains paused; no job execution or permission implied.
