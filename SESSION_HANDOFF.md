# Active session handoff — Infrastructure

**As of 2026-12-17 (ICT). Read this before the historical documents.** This file is the short current-state checkpoint, not a transcript, credential store, or authorization bypass. Always verify actual PR head and provider configuration before changing resources.

## Resume target
- Repository: kimdat546/infrastructure (private)
- Active branch: phase-2/cloudflare-billing; draft PR #1 https://github.com/kimdat546/infrastructure/pull/1
- Latest tested implementation commit: bffad4db1fe156f2e5ef655baebec3282d69abfd; documentation commits may follow it.
- Immediate goal: Cloudflare Worker MCP that lets the owner use Docker Agentic Platform cloud sandboxes for development without repetitive manual steps. Preserve Rust-first business logic; temporary Worker-native JS/TS transport is acceptable. Do not restart Phase 1, redo completed research, or prematurely replace architecture.

## Standing decisions (owner)
- Routine development decisions, offline implementation/tests, reviewable commits, isolated development integration and scoped cleanup within verified gates are delegated. Do not re-ask small steps.
- USD 0 incremental cash target; Workers Free owner-reported, owner monitors spend. No paid upgrades, account rotation, production changes, or mutation of existing sandboxes.
- Large builder default (8 vCPU/16 GiB), one concurrent, max 3600 s, provider timeout delete, reserve $0.57; warn at $50/$25, block below $10. Estimates are not billing guarantees. Fresh eligible credit, account identity, complete inventory, verified TTL, durable fenced reservation and receipt-bound cleanup still required; no execution until those gates pass. XL separate review.
- User-mediated OTP/login, provider secret entry, new paid scope and production changes remain separate. Never request PAT/OTP in chat or put secret values in repository.

## Evidence now
- Worker infra-mcp-dev exists; MCP_READ_ENABLED=true, cloudflare_access/remote JWKS configured. Endpoint https://infra-mcp-dev.hypercoding-finance.workers.dev/mcp. Prior deployed version cc443296-6260-4df6-8005-7465edde6b83; rollback version 6d3b1c4a-0b25-412e-b0b6-b9b53935e49f (prior deployment report). Current Worker settings read through Cloudflare API show no Docker secrets or Docker flags. Owner subsequently reports completing setup; ChatGPT plugin permission lookup confirms Infrastructure MCP Primary connection exists (no recorded scopes; inherits default low-risk permission). Cloudflare Access auth log for exact app a9220b27-bcdc-4260-a70b-a28914ca724d records allowed login at 2026-12-17T15:55:58Z (22:55:58 ICT). Cloudflare deployment readback confirms version cc443296-6260-4df6-8005-7465edde6b83 at 100%. MCP end-to-end tool invocation remains UNVERIFIED: custom app tools not exposed to current chat tool set. Prior local POST probe failed DNS (curl 6, no HTTP response).
- Previous Docker metadata-only probe through GitHub Actions 50052500739: auth/list HTTP 200, 3 rows; account identity, inventory completeness, live credit and TTL not verified. Historical available credit $185.35 at 19:30 ICT, expiry displayed 2027-05-01; refresh before any compute. GitHub quota evidence historical, no new workflow.
- New Worker-native Docker discovery adapter packages/control-plane/mcp/docker-read.mjs; fixed auth exchange + three GETs, bounded responses, Web Crypto SHA-256, no raw token/IDs. MCP dispatch requires authenticated owner and DOCKER_DISCOVERY_ENABLED=true + DOCKER_READ_ENABLED=true + server-side secrets. All mutation tools remain absent.
- All 67/67 local MCP tests pass on Node 22.16.0, including 7 new tests; 13 source/test blob hashes match GitHub. Mock Docker calls only. See reports/compute/2026-12-17-mcp-docker-discovery-worker.json. No deploy, Docker live call, workflow, sandbox creation, credit consumption or main merge this checkpoint.
- Rust migration remains staged: 33 authored Rust tests, none compiled in prior checkpoint; compiler/DNS blocker. Read runbooks/RUST_MIGRATION.md and reports/compute/2026-12-17-rust-native-store.json for that workstream.

## MCP discovery diagnostic — 2026-12-17 23:13 ICT
- Owner selected existing Infrastructure MCP explicitly; Primary connection remains confirmed, custom tool unavailable in chat. No get_system_status result. Current direct unauthenticated POST fails local DNS (curl 6).
- Live Access app GET: Managed OAuth and DCR enabled, exact app audience matches Worker, one owner policy; 5m access/24h grant, no loopback or localhost. Access logs since 15:45Z return one allowed login at 15:55:58Z for this app. Worker observability unset, logpush false; dry telemetry query scoped to infra-mcp-dev 15:45–16:15Z returned no aggregates. Not evidence of no requests.
- Source review: fixed 2025-11-25 protocol header, tools/list rejects any nonempty params, authentication required for initialize/list; compatibility hypotheses only. OpenAI custom MCP docs distinguish mandatory OAuth from mixed (anonymous discovery). Keep owner authentication; confirm existing app auth mode and refresh tool metadata in ChatGPT plugin details. Do not switch to no auth. Next isolate actual discovery response, then address confirmed compatibility issue with tests; no deploy or Docker calls.
- Candidate 13 blob SHAs matched prior test report in preceding resume; 67 tests historical. Rust 34 authored per latest runbook, zero compiled. Earlier GitHub writes returned internal errors.

## Exact next actions (priority order)
1. Owner connection and successful Access login confirmed; do not ask to repeat setup. Select Infrastructure MCP in a chat that exposes its tools (new chat if needed) and invoke get_system_status. Verify actual result, assertion/JWKS behavior and denied access; tighten callback allowlist to actual redirect if appropriate. Do not claim end-to-end tool invocation based on login alone. No need to re-request already delegated scope.
2. Once authentication is proven, verify live settings/deployment, stage/deploy tested six-module read-only candidate with Docker flags disabled, test rollback and status. No production or existing services changed.
3. Only after verified auth, owner enters scoped DOCKER_SANDBOX_USERNAME and DOCKER_SANDBOX_PAT in Worker Secrets UI (not chat). Enable both read flags only for bounded metadata-only discovery after relevant read gates. Confirm sanitized MCP output, inspect current contract and account/TTL evidence. Do not infer capabilities from HTTP 200 or spend from stale credit.
4. Continue Rust-first durable shared reservation/lease/journal and verified schema/lifecycle implementation; add scoped sandbox create/build/status/cleanup tools only after account/TTL/credit and execution gates pass. No arbitrary remote shell or unowned resource mutation.
5. After every working session: update this short checkpoint, append dated evidence to CHANGELOG/PROJECT_STATE, update MEMORY only for stable decisions, and link tests/reports. Keep current state distinct from historical evidence. Do not claim work continues after a chat response unless a real authorized automation exists.

## Start-up reading order
SESSION_HANDOFF.md -> AGENTS.md -> active PR/branch -> relevant report and source -> PROJECT_STATE.md/MEMORY.md/ROADMAP.md only for deeper history. Do not rely on the main branch alone: it is an older foundation snapshot. This file lives on the active branch until review/merge.
