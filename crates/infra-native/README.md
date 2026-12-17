# Native typed journal storage (offline)

Unix-only single-host journal for trusted pre-created private local directories; no adversarial same-UID, NFS or distributed runner guarantees. Exclusive create lock, no automatic stale-lock takeover. Validates owner/mode, regular single-link files, size and lock token; fsync before atomic rename and fsync directory afterward. A failed storage check poisons the handle and blocks automatic recovery.

`DurableJournal` connects the pure Rust lifecycle to a version-2 canonical JSON snapshot with SHA-256 integrity checksum (sha2 0.10.9 pinned; Cargo.lock retained). Validates typed state, ownership and TTL on restore. Persist transitions before returning; no sender and no execution authority. Checksum detects corruption, not malicious modification or authentic provider evidence. An old journal.json or interrupted legacy temporary file blocks acquisition; do not delete or automatically convert existing records. Caller must supply unique request keys and lock tokens; production nonce generation, abrupt-kill/power-loss and legacy migration review, durable credit-ledger settlement and coordinator integration remain pending. Release only removes the local lock, not a sandbox or credit reservation.

Green CI 50143563814 on b4bb51e passed 60 Rust tests, native/Wasm/fmt/Clippy. New tests cover checksum vector and malformed snapshots, reopen/transition, uncertain receipt, verified absence, corrupt records and old format refusal. No live provider request, deployment or compute activation. Full new dependency advisory/license review is still required.

CI 50147133634 additionally verifies independent child-process lock contention and an abandoned lock after process exit. These are not power-loss or distributed-storage tests.
