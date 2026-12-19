# infra-native

Native binaries for the ThinkPad pilot; no library crate.

- `infra-agent`: one bounded, unprivileged telemetry observation (sample schema 2 with overload signals; Linux and macOS arm64). No daemon, shell, listener or Docker access. On the Mac it runs from a per-user LaunchAgent (`deploy/mac/`). Parser fixtures: `tests/fixtures/` (see its README).
- `infra-updater`: Linux pilot updater; one serialized tick per timer, verifies signed release manifests before installing.

Setup and operation: [runbooks/THINKPAD_PILOT.md](../../runbooks/THINKPAD_PILOT.md), [runbooks/MACHINE_TELEMETRY.md](../../runbooks/MACHINE_TELEMETRY.md).

The former journal-store library (`journal_store.rs`, `durable_journal.rs`) was removed on 2026-12-19; last revision containing it: `5975d01`.
