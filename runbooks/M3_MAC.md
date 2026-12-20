# M3 · One local infra-core test on Apple silicon

**This checkout has already completed its one reservation.** On 2026-12-20 ICT the [Rust CLI](../crates/infra-finops-json/src/bin/infra-mac/main.rs) at `28fe14f` verified six named tests on the source from [#35](https://github.com/kimdat546/infrastructure/pull/35). The compile and test stages took 661 ms together, including staging. A new CLI process read back the same receipt. A duplicate invocation returned `reserved` without changing the index, receipt or binary.

[GitHub M3](M3_JOBS.md) stays paused. This local experiment supplies no hosted runner, billing or private GitHub log evidence. It uses existing local compute and software with USD 0 incremental provider spend. Electricity was not metered.

## Inspect the result

Use the designated trusted checkout with its existing ignored `.local` directory. Keep the binary tied to the checkout it was built from. The shell commands below assume its existing local build and temporary directories.

```sh
export TMPDIR="$PWD/.local/tmp" CARGO_TARGET_DIR="$PWD/.local/target"
cargo build --locked --offline --release -p infra-finops-json --bin infra-mac
B="$CARGO_TARGET_DIR/release/infra-mac"
"$B" status
"$B" check
```

- `status` reads the reservation and terminal evidence using local files only. Keep IDs and evidence private. Blocked or missing state must be investigated in place.
- `check` verifies the pinned toolchain, runs two sandbox checks with synthetic files and verifies local Git objects. It creates only private probe fixtures if missing. A successful check with `reserved=true` grants no further run. A later main pin or a different Rust installation can block this check while `status` still works.
- `run` is the single foreground entry point for the approved experiment. It repeats the checks before reserving. There are no command, environment, ref, input, retry, duration or directory options. Never use a fresh clone or remove files to repeat the run.
- During an active job, `cancel <id>` requests cancellation for the ID from `status`. Only the live parent can signal its current child group. Wait for a terminal receipt. A request alone gives no proof of termination.

## Trust and isolation

The trusted parent is the reviewed CLI running under the ordinary local account. The host OS, Xcode installation, owner and private checkout must be trusted. The [source check](../crates/infra-finops-json/src/bin/infra-mac/source.rs) requires the local `origin/main` tracking ref to equal `9e24fcef89df0bb914ebfe2f2ea0f137faa256e6` before and after reading four fixed Git blobs. That merge and [green main push CI](https://github.com/kimdat546/infrastructure/actions/runs/50589975783) were checked independently. The CLI makes no remote freshness claim. Git replacement objects, protocols and lazy fetches are disabled. Only SHA-256 verified bytes of `lib.rs`, `discovery.rs`, `finops.rs` and `finops_report.rs` enter the isolated build. The working tree, Cargo build scripts and PR inputs supply no job source.

The [launcher](../crates/infra-finops-json/src/bin/infra-mac/sandbox.rs) fingerprints the installed native Rust 1.99.1 compiler, driver, LLVM and target libraries. It checks fixed system tool paths and uses the existing Xcode SDK, Clang and linker. There is no install or fallback. Review any pin or platform change separately.

- Both [profiles](../crates/infra-finops-json/src/bin/infra-mac/base.sb) deny by default and deny network access. Each preflight substitutes the CLI itself for the main executable. It requires denied access to a sibling file, denied loopback TCP and denied execution of an unrelated binary, then checks expected workspace access, environment and descriptors. Any failure stops before the payload.
- The [compiler](../crates/infra-finops-json/src/bin/infra-mac/build.sb) can read staged source, use the pinned Rust files and system tools, and write only inside the work directory and to the null device. Only workspace TMPDIR and the SDK path are supplied. The test profile provides an empty environment and no file writes or child forks. Both use null stdin, discarded stderr and bounded stdout. Extra inherited descriptors close on exec.
- The job uses `rustc --edition=2024 --test` and one test thread. A zero exit requires all [six exact names and the complete summary](../crates/infra-finops-json/src/bin/infra-mac/evidence.rs). No remote job intake, daemon, scheduler or runner registration exists.

## Bounds and recovery

- The foreground wall deadline covers staging, compilation and testing together for 60 seconds. Each launched child has a 45-second CPU limit, a 32 MiB per-file limit, disabled core dumps and a 60-second alarm. The parent monitors the [child process group](../crates/infra-finops-json/src/bin/infra-mac/process.rs) it created and waits for the direct child on cancellation or timeout. No PID is recovered from disk.
- Each stage allows up to 8 KiB of stdout in memory. Raw output is discarded. The private log consists of a checksummed intent and one final receipt, each capped at 1 KiB with mode 0600. The reservation index `.local/m3-mac-reservation` binds an ID, source, toolchain and directory identity. The 0700 directory `.local/m3-mac` retains the four source copies, work products and receipt. Neither path shares state with GitHub v2 or v3. There is no automatic deletion.
- Either surviving path blocks replay after completion, failure or interruption. If the writer exits without a receipt, `status` reports interruption or refuses incomplete evidence. Preserve every file. A lost supervisor cannot confirm descendant termination. Never send signals based on historical PIDs. Independent checkouts, same-account tampering and loss of both paths are outside this protection.
- A verified pass exits 0. A recorded failure exits 1, refusal 2, active, requested or interrupted state 3, and recorded timeout or cancellation 4. The Mac test passed live. Timeout and cancellation were exercised with disposable local sleep processes. Owner loss, damaged state and changed source were tested with isolated fixtures. No live failure or cancellation was induced on the accepted test.
