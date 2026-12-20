# Durable technical decisions — Infrastructure
**2026-12-19 ICT.** Not an automatic ChatGPT memory or live inventory. Historical technical context remains [here](https://github.com/kimdat546/infrastructure/blob/b458f2b61a0e6c3c4bf62c3572b3726b04ab2854/MEMORY.md).

- Owner's objective: reliable AI-assisted coding, testing, deployment and cost visibility from existing resources, USD 0 incremental cash target. Use existing connectors/execution before building more infrastructure.
- Architecture: GitHub source/CI, Cloudflare-first for compatible web workloads, Vercel optional, private VPS for persistent services, ThinkPad private AI/services, Mac/OrbStack/Coolify management, Headscale/Tailscale private network. Owner-reported plans and dated inventory are not fresh evidence.
- Rust-first control plane/domain/provider adapters/CLI/agents/tooling; TypeScript/SvelteKit presentation. Owner requires full migration and removal of old JS after parity, not blanket source deletion. Preserve independent test oracles, immutable history and rollback. No unnecessary dependencies or migration-only runtime rollout.
- UI: [DESIGN.md](DESIGN.md), independent PostHog-inspired Retro Tactile; warm surfaces, amber tactile controls, dense tables, light/dark/mobile, keyboard palette, eight screens. No generic SaaS UI; label evidence/unknowns.
- Routine development/testing delegated; no small-step reapproval. Cost, production, access, deletion and resource gates remain. No secret values or transcript dumps. No blanket tailnet access; protect existing Dify/AdGuard and avoid heavy builds on private host without measured capacity.
- MCP and Docker orchestration paused unless a concrete blocker makes them necessary. Offline migration may proceed. Existing approved Large profile's special rules stay in AGENTS.md/policies; do not assume current credit or execution permission.
- Use active draft PR, not main; read SESSION_HANDOFF.md first, update evidence after each session. Prior Git and billing observations remain historical. Temporary public repo was owner choice for standard CI; return private when appropriate, but public history may already have been copied. No private data in public previews.
- Vietnamese communication, compact concrete results and links; no asynchronous work claims.
- Owner requests faster independent workstreams and sub-agents where available. Use existing execution tools and scoped parallel batches; no new agent framework solely for development. Do not claim actual delegation unless a callable agent tool is available and used.
- Source migration accepted offline on 2026-12-18: 44/44 JS retired, zero tracked legacy JS/Python. Keep guard enabled; generated frontend/dependencies excluded. Private MVP is in progress. MCP runtime remains paused and unchanged.
- 2026-12-18 owner direction favors running both frontend and Rust backend on Cloudflare. Dedicated infra.hypercoding.dev uses Workers, Rust Wasm, TypeScript and owner-only OTP Access. Tunnel is reserved for potential private integrations. Preserve apex, wildcard and unrelated services. See runbooks/PRIVATE_DASHBOARD.md.

- 2026-12-18 owner direction: prioritize Audit Log and signed automatic Agent updates with rollback before permanent ThinkPad installation. Keep broader multi-AI features deferred. Keep VPS separate pending pilot evidence.

- 2026-12-19 owner decision: M2 alone does not require a separate private
  staging release. Direct release to the existing private dashboard requires
  an immutable reviewed candidate and separate approval, immediate owner-only
  acceptance checks and rollback to a verified inventory-only Worker version.
  Neither a real Billing read/source activation nor deployment is authorized
  by this choice. No change to other staging policies or the seven-day trial.

- 2026-12-19 owner automation policy (AGENTS.md › Chính sách tự động): agent tự làm code/test/push/PR/CI/deploy có rollback tự động/job trong hạn mức miễn phí rồi báo sau; chỉ hỏi trước khi tiêu tiền thật/nâng gói/vượt free tier, xóa dữ liệu, mở ra internet, nhập bí mật/kết nối tài khoản mới, merge vào main. Thay thế các 'Separate approval gates'.
- 2026-12-19 owner cleanup decision: M3–M6 offline fixtures, the Docker R3–R5 simulation (compute/credit/lifecycle, docker_plan/credit, `inventory/docker-sandbox.json`) and the infra_native journal library are removed; Git history (`5975d01`) is the archive. M3–M6 are to be built for real, not revived from fixtures.
- 2026-12-19 owner decision "option A": dashboard Worker `infra-dashboard` reads Cloudflare/GitHub itself with read-only secrets `CF_READ_TOKEN`/`GH_READ_TOKEN` and caches 1 h in the Cache API; the owner-run operator → D1 `observations` path is retired. D1 `infra-dashboard-history` is dropped only after export and explicit owner confirmation.
- 2026-12-19 owner telemetry decisions: tables are `machine_status` (was `latest_samples`), `machine_metrics` (was `sample_history`, never live) and `agent_audit` (now allows node `mac`); machine names stay in CHECK lists until the owner adds machines; overload signals (load, swap, PSI, CPU temperature, macOS memory pressure/thermal state) are in sample schema 2; Telegram alerts are on hold (design note only).
- 2026-12-19 owner M3 request: GitHub Actions jobs are dispatched only through `infra job` against the `policies/jobs.json` allowlist (workflow digest pinned there and in `inventory validate`); ambiguous dispatches stay `unresolved` and are never retried automatically; journal lives in git-ignored `.local/m3-journal`.
- 2026-12-20 M3 design · Bind ownership only to the authenticated dispatch receipt. Preserve the journal and `.local/m3-reservations` together. A title match, a missing file or a restart cannot authorize another POST. Public Actions logs block launch under ROADMAP. REST capacity and per-run timing never establish monthly Billing.
- 2026-12-20 M3 review · Keep the probe and core test paused before runner allocation until private bounded logs and an exclusive reservation can be verified. No input can attest either condition. A skipped job cannot establish success. Persist a verified active run's timeout before further API reads and preserve it through reconciliation.

## Agent release signing · 2026-12-18 ICT
Owner selected GitHub Actions. ThinkPad one-shot sample and archive checks passed per owner. See [signing setup](runbooks/THINKPAD_PILOT.md#github-actions-signing--supersedes-offline-release-instructions). Manual main-only workflow prepared, local signature interop and rejection tests only. No hosted run, key provisioning, main merge, release, installation or promotion. Next use trusted owner CLI for initial setup. No private keys in chat.

- 2026-12-20 owner decision · Keep the Dashboard application's **1 month** read session and OTP-only login. Preserve 300-second sensitive-action freshness, the 900-second billing lease and independent service limits. The [release checklist](runbooks/PRIVATE_DASHBOARD.md#access-configuration-checklist) requires a verified application duration. A source change does not authorize Access changes or production rollout.
