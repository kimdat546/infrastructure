# Machine telemetry

See the [ThinkPad pilot](THINKPAD_PILOT.md) for the separate updater, signed audit intake, installer and acceptance gates.

## What is available

[Machines](https://infra.hypercoding.dev/machines/) accepts a local JSON sample in a signed-in browser session. Import runs in memory. A local file takes precedence over the remote reading for that device until removed. Reload or navigate away to discard it. Local input has no authenticated provenance. After 15 minutes a sample is labeled stale. Missing measurements remain unknown.

The Rust CLI runs once and exits. No agent is running on the owner's machines. The dedicated receiver is live with a separate MACHINES database. No device keys, ACL changes or timer are active. Do not point an agent at an unverified hostname. Existing wildcard routes are unrelated.

## Local observation

Use a normal user account. A native build requires the locked Rust dependencies and the host toolchain. The Linux x86-64 static build uses the existing ring version and can be verified independently. From the repository root run

```sh
cargo build --release --locked --offline -p infra-native --bin infra-agent
target/release/infra-agent sample lab
```

On a verified Debian host choose its intended label and write a private temporary file. Use a fresh filename. Do not commit samples.

```sh
umask 077
target/release/infra-agent sample vps > vps.json
```

The other labels are `thinkpad-e480` on Debian and `mac` on macOS. The provided Linux executable is unsuitable for macOS or ARM. macOS parsers have fixture coverage only. Validate on target hardware before rollout.

| Field | Definition |
|---|---|
| schema, node, observed | Schema 1, fixed node label, observed Unix seconds |
| cpu_bp | Basis points of busy CPU between samples. Linux excludes idle and I/O wait, avoids double-counting guest time. macOS uses the last aggregate top reading. |
| memory_bytes | Total and available bytes. Linux MemAvailable, macOS free plus inactive pages as an approximation. |
| root_bytes | Root filesystem total and available bytes from df using 1024-byte blocks. Reserved space can affect the unavailable share. |
| network_bps | Received and transmitted **bytes** per second over the sample interval. Linux excludes loopback and may include virtual interfaces. Mac uses en link rows. Resets or missing counters can produce null. |
| uptime_s | Seconds since boot |

These are host-level readings. Container namespaces may limit visibility. The agent uses fixed paths and arguments. It never reads Docker sockets, application logs, process arguments, environment dumps or Dify data. No remote commands are accepted. There is no service health check for Docker or Coolify yet.

## Isolated intake verification

Run `bash scripts/validate_edge.sh` with the [dashboard prerequisites](PRIVATE_DASHBOARD.md). The tests generate disposable Ed25519 identities and use an isolated Miniflare D1 instance. Linux verifies a real Rust-signed VPS observation and requires readable `/proc`. macOS runs the receiver, denial and replay checks with a signed synthetic VPS observation. The native agent rejects the VPS label on Mac by design. The test prints the native Linux sampling/signing gate as **NOT RUN** on Mac; that run is not Linux sampling evidence. The test process has no production telemetry binding. Launching the dashboard alone does not launch the receiver.

The proposed device identity is a random private seed of 32 bytes represented as 64 hex characters, supplied on stdin. Keep private material on its device. Only `public-key` output may be provisioned at the receiver. Device keys must be distinct. The signature covers the UTF-8 bytes of the literal infra-agent-v1, a newline and the exact serialized body. The receiver validates schema and time, rejects lab, requires the matching public key and accepts only a newer timestamp at least 60 seconds after the previous one. It rejects future drift over 60 seconds and samples older than five minutes. One latest row per node is retained. There is no delete operation. Signing prevents forged updates, but a captured valid sample might be delivered first during its acceptance window.

## Remaining authorization and engineering gates

1. Confirm owner-authorized target access, supported architecture and acceptable sampling frequency. Verify CPU, RAM and filesystem counters against native tools. Keep privileges minimal.
2. Review the separate intake design, hostname ownership, isolation from wildcard DNS, abuse protection, request limits and key rotation. Provision only after approval. The receiver offers only a public stable manifest and no private data reads. Keep the dashboard under its existing owner-only Access policy.
3. The [isolated schema](../apps/telemetry/schema.sql) and audit tables are already bound separately as MACHINES. The dashboard issues only SELECT. D1 bindings can write, so review every deployment. Never share the provider history database or application databases.
4. The outbound push mode requires explicit INFRA_TELEMETRY_URL matching the fixed HTTPS endpoint in the source. It uses curl with no user config, no redirects and a timeout. Check a single signed delivery with a test identity before authorizing any service. A 204 is the only successful response. The actual network path, service restrictions, restart behavior and device clock drift remain unverified.
5. For rollback stop only the dedicated sender, revoke its registered public key, detach the optional dashboard binding and retain the evidence for review. Do not alter Access, existing applications or DNS as a shortcut.
