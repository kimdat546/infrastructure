# M3 · Sequential infra-core requests on Apple silicon

The [Rust CLI](../crates/infra-finops-json/src/bin/infra-mac/main.rs) accepts one foreground build at a time in the designated checkout. Each new request has its own ID. Reusing an ID cannot start a second build. The sole new-request recipe builds the real infra-core Rust library, links its FinOps integration suite against that library, and verifies both named cases. One covers a checked-in reference table with GitHub, Cloudflare and machine examples; the other covers metric units and subscription currency. It does not run arbitrary projects or Cargo packages.

[GitHub M3](M3_JOBS.md) stays paused. This local experiment supplies no hosted runner, billing or private GitHub log evidence. It uses existing local compute and software with USD 0 incremental provider spend. Electricity was not metered.

## Check before using the CLI

Use the trusted checkout that already holds the verified #36 reservation and receipt. Keep the executable tied to its original checkout and the IDs private. These commands assume its existing ignored build and temporary directories.

```sh
export TMPDIR="$PWD/.local/tmp" CARGO_TARGET_DIR="$PWD/.local/target"
cargo build --locked --offline --release -p infra-finops-json --bin infra-mac
B="$CARGO_TARGET_DIR/release/infra-mac"
"$B" status legacy
"$B" status
"$B" check
```

`check` verifies the history and available slot, toolchain, both sandbox profiles and local Git objects. It can create private synthetic probe files. It never reserves a build. Compare `observed_main` with the independently confirmed main SHA and its push CI before submitting. The CLI only sees the local tracking ref and cannot establish remote freshness. The `source` field names the approved build snapshot. A failed check leaves historical results readable when the ledger is intact.

### Compare a coordinator's main and push CI offline

Use `"$B" check --ci-stdin < "$PWD/.local/main-ci.json"` in place of the
manual comparison. It repeats the same local check and compares **its own**
`observed_main`, not a pasted check report or the pinned build `source`.
A match adds `ci_comparison`, keeps `reserved:false`, and returns
`execution_authorized:false`. Bad or missing evidence refuses (exit 2).
No GitHub request, token discovery, job, reservation or state write is added.
The separate `run` gates and the GitHub pause are unchanged.

Supply a UTF-8 JSON object (at most 128 KiB). Object keys must be unique
after decoding. Keys starting with `$serde_json::private::` are reserved
and refused at every depth, even inside an unused response field. Positional
arrays cannot stand in for the packet, a read record, or its response object:
`{"schema":"infra.mac-main-ci.v1","main_sha":"<full SHA>","started_unix":T,"reads":[...]}`.
Each of the five records is `{"path":"<exact path>","status":200,"at_unix":T,"body":{...}}`;
`body` is the JSON response object, not an allow flag or summary.
Use observations already made by the trusted coordinator from the public repo.
Prefix each path below with `/repos/kimdat546/infrastructure`. In capture order:

1. `/git/ref/heads/main`
2. `/contents/.github/workflows/ci.yml?ref=<SHA>`
3. `/actions/workflows/ci.yml/runs?head_sha=<SHA>&event=push&branch=main&per_page=2`
4. `/actions/runs/<id>/attempts/<attempt>/jobs?per_page=5`
5. `/git/ref/heads/main` again

Both refs must be commits equal to the supplied SHA and the local observation.
The GitHub preflight and offline comparison use the same workflow digest,
unique completed green main push, and exact four successful job/runner pairs
for that run, attempt and commit. Missing, extra, moved or conflicting evidence
holds. Times are integer UTC Unix seconds: start before the first read, then
nondecreasing capture times through the last read, none after the Mac's check.
The entire capture must be no more than 60 seconds old at evaluation. This
dates the **observation**, not when CI finished: an older push may still be
the verified run for an unchanged current main. Discard stale or partial
captures; do not copy old bodies and give them new timestamps.

The Mac cannot authenticate a supplied capture, prove clock synchronization
or see later remote changes. If the coordinator, capture provenance, clock
or main is uncertain, stop. The comparison neither grants authority nor makes
a decision for a subsequent execution. Offline regression:
`cargo test --locked --offline -p infra-finops-json --lib mac_ci_` and
`cargo test --locked --offline -p infra-finops-json --lib infra39_qa_`.

## Submit and recover

1. For a genuinely new request, use `infra-mac new-id` once. Save the returned 32 lowercase hexadecimal characters privately **before** calling `infra-mac run <id>`. The ID is the only job argument. The CLI repeats admission checks while holding the writer lock.
2. On a lost response, use `infra-mac status <id>`. Without an ID, `status` reads the latest entry. Use `status legacy` to check #36 independently of newer records. Never generate a fresh ID to retry uncertain work.
3. A concurrent submission can return `busy`. A consumed ID returns `reserved`, including after failure, timeout or cancellation. Only an independently requested ID may follow a confirmed terminal result.
4. During an active job, `infra-mac cancel <id>` records a request for that job only. Wait for the receipt. Earlier IDs cannot target a later run. A lost owner produces no signal or automatic restart. Treat `interrupted`, `unconfirmed`, missing or damaged state as a stop. Preserve all files for investigation.
5. A verified pass exits 0. A recorded failure exits 1, refusal 2, active, requested or interrupted state 3, and recorded timeout or cancellation 4.

## Trust and isolation

The trusted parent is the reviewed CLI running under the ordinary local account. The host OS, Xcode installation, owner and private checkout must be trusted. The [source check](../crates/infra-finops-json/src/bin/infra-mac/source.rs) reads job bytes only from `1f8d2a31c041dda4485206cd114a1bee893ea35c` (merge of #38). SHA-256 pins cover the four library source files under `crates/infra-core/src`, `crates/infra-core/tests/finops_parity.rs` and `fixtures/migration/finops-parity.tsv`. The fixture is embedded at compile time; the test process does not see the staged source. The working tree, Cargo build scripts and PR inputs supply no job source.

The local `origin/main` must name that commit or a descendant and resolve to the same commit before and after the reads. Both trees must agree on the six exact paths, modes, types and blob IDs. A merge changing only other files needs no pin update. Missing objects, different inputs, unverifiable ancestry or a moving ref block admission. Git replacement objects, grafts, protocols and lazy fetches are disabled. Stop on a mismatch and review the source before any pin change.

The [launcher](../crates/infra-finops-json/src/bin/infra-mac/sandbox.rs) fingerprints the installed native Rust 1.99.1 compiler, driver, LLVM and target libraries. It checks fixed system tool paths and uses the existing Xcode SDK, Clang and linker. There is no install or fallback. Review any pin or platform change separately.

Before INFRA-24 the exact source/toolchain pair selected a request version. New builds also require the reviewed project/recipe binding below; appending a pair alone cannot authorize a recipe change. Keep earlier pairs immutable. History validates each recorded pair together, with `9e24fce` restricted to the original #36 record. All versions share one ledger, ID namespace and capacity. Before using the new binary, test mixed versions and replay in fixtures. Then read every existing result with `status` and run `check` in the trusted checkout. Never rewrite records to accommodate a new pin.

- Both [profiles](../crates/infra-finops-json/src/bin/infra-mac/base.sb) deny by default and deny network access. Each preflight substitutes the CLI itself for the main executable. It requires denied access to a sibling file, denied loopback TCP and denied execution of an unrelated binary, then checks expected workspace access, environment and descriptors. Any failure stops before the payload.
- The [compiler](../crates/infra-finops-json/src/bin/infra-mac/build.sb) can read staged source, use the pinned Rust files and system tools, and write only inside the work directory and to the null device. Only workspace TMPDIR and the SDK path are supplied. The test profile provides an empty environment and no file writes or child forks. Both use null stdin, discarded stderr and bounded stdout. Extra inherited descriptors close on exec.
- Both fixed rustc calls use edition 2024: first build `libinfra_core.rlib`, then link the reviewed integration test with `--extern infra_core=libinfra_core.rlib`. The separately sandboxed binary runs on one test thread. A zero exit requires [both exact names and the complete summary](../crates/infra-finops-json/src/bin/infra-mac/evidence.rs). No remote job intake, daemon, scheduler or runner registration exists.

## Bounds and recovery

- The foreground wall deadline covers staging, compilation and testing together for 60 seconds. Each launched child has a 45-second CPU limit, a 32 MiB per-file limit, disabled core dumps and a 60-second alarm. The parent monitors the [child process group](../crates/infra-finops-json/src/bin/infra-mac/process.rs) it created and waits for the direct child on cancellation or timeout. No PID is recovered from disk.
- The parent tests whether the current process group has emptied after waiting for its leader. A group whose termination cannot be confirmed blocks later work. After a supervisor crash a child may outlive it. Preserve the slot and investigate manually.
- Each stage allows 8 KiB of stdout in memory. The CLI discards raw output. The [store](../crates/infra-finops-json/src/bin/infra-mac/store.rs) keeps a private checksummed intent and final receipt, each capped at 1 KiB with mode 0600. Each 0700 request directory retains staged source and work products. The limit is 64 new requests plus the original record, with an 8 KiB ledger. Capacity exhaustion stops submissions. No automatic pruning.
- The original `.local/m3-mac-reservation` and `.local/m3-mac` remain in place. The first new admission creates `.local/m3-mac-requests` and the independent append-only `.local/m3-mac-ledger`. Each digest binds an intent to directory identity, the prior history and the preceding receipt. The CLI synchronizes both records before compiling. It checks the chain and live ownership again before publishing a result, then reads the receipt back.
- The store validates file type, owner, permissions, checksums, IDs and directory inventory. A partial append, missing directory, incomplete receipt or abandoned intent cannot free the slot. A completed history can be read by ID while a later request is interrupted. Corrupt history blocks the normal reader. The separate legacy reader remains available.
- The trust boundary is one checkout on one host. Checksums do not authenticate against a malicious local owner. Losing both new paths together can look like first use. A coherent rollback or another checkout also defeats local replay detection. Stop after suspected loss. Never reset, replace or delete state to resume. GitHub v2 and v3 are separate.

## Acceptance of the new recipe on the designated Mac (not yet verified)

1. In a disposable checkout first: run `cargo test --locked --offline -p infra-finops-json --bin infra-mac`. Use only synthetic state. Confirm old/new receipts, denial, cancel, duplicate ID and timeout checks pass. Do not initialize or replace the operator’s history.
2. In the trusted checkout: rebuild as above; read `status legacy` and each existing ID. Old passes must still report six. Run `check`: expect both isolation canaries, six pinned blobs, source `1f8d2a31…`, recipe `infra-core-finops-parity`, and no reservation.
3. Only when one new request is authorized locally, use the ID/recovery sequence above. Expect a library build, integration link and two verified test cases under the same deadline. Reopen its status and confirm the same ID cannot be submitted twice. No production or GitHub runner is involved.

## INFRA-24: project-bound receipts

The CLI arguments are unchanged. The ID is **not** a project or recipe selector. Only
`kimdat546/infrastructure`, `infra-core-finops-parity` v1 may use the existing
`mac-foreground-1` foreground slot in this checkout. No new slot, placement
approval, request-file input, host lookup or automatic execution was added.

- `check` returns the compiled `binding` and full `manifest`. The SHA-256 is over
  compact UTF-8 JSON with sorted object keys. The CLI constructs (does not
  execute) the **same** three commands at symbolic `$REQUEST` and `$TOOLCHAIN`
  roots. Inspect the six pinned paths/digests, source and native toolchain
  fingerprint, fixed argv, cwd, environment, sandbox parameters/profile hashes,
  resource bounds, products and both expected test names. No raw output or
  private host path belongs in this contract. A manifest pin mismatch refuses
  admission before the slot is reserved. The deadline is for the whole job;
  per-child/per-file bounds are not machine-wide resource guarantees.
- The private intent stores the binding, source, toolchain, stable local
  `observed_main`, request ID, directory identity and start time. Its ledger
  line has a `v2` tag. Both the verified bytes and their observed ref travel
  with the reservation. On completion its receipt binds the same ID/recipe to
  the SHA-256 of the **entire checksummed intent file**, including its newline.
  Success requires both expected names from the strict stdout verifier; all
  other outcomes carry no test evidence. Raw child output is still discarded.
- `status <id>` shows the recorded binding, reconstructed public manifest and
  proof for a terminal bound request; there is no proof while active. Check
  `binding_state == "project_recipe_v1"`, exact binding, ID, proof and result.
  Pre-INFRA-24 records (including #39 on **the same source/toolchain**) stay
  `historical_unbound`, with null binding/manifest/proof and their original
  count. A historical pass and a fixture are not evidence of a new request.
  This is a local consistency check under the trusted-owner assumption, not a
  signature, current remote CI evidence or proof against coherent state rollback.
- Old wire bytes and ledger prefix stay untouched. Once a bound entry exists an
  old binary cannot read the new ledger. Do **not** roll back a binary to append
  jobs, drop a marker, edit a pin in place or truncate the ledger. Stop on drift
  or corruption. A future recipe needs a separately reviewed version and a
  preserved verifier for every prior binding, with mixed-version fixtures.

Offline integration check in a disposable checkout (synthetic state only):

```sh
cargo fmt --all --check
cargo test --locked --offline -p infra-finops-json --bin infra-mac -- \
  --skip native_library_and_integration_recipe_matches_the_receipt
```

This check does not use the operator's enrollment/history or run the FinOps
payload. It does not confirm Apple Seatbelt behavior or any actual job result.

## Historical evidence on 2026-12-20 ICT (original six-test recipe)

- [#36](https://github.com/kimdat546/infrastructure/pull/36) merged at `a33c7d4`. [Main CI](https://github.com/kimdat546/infrastructure/actions/runs/50594357870) passed Rust, Dashboard and Edge on attempt one. All four blobs matched the pins and original staged copies from `9e24fce`. All 63 Rust toolchain files matched the reviewed fingerprint. Both isolation checks passed with a synthetic environment variable and extra inherited descriptor.
- **Real builds.** The preserved #36 result was 6/6 in 661 ms. Two new requests at CLI `3ad3467` passed 6/6 each in 552 and 420 ms. Two more at `7c37aa4` passed 6/6 each in 392 and 451 ms. Times include staging, compilation and testing. Two concurrent callers for the same ID produced one admission and one `busy` on each code revision. Independent CLI processes recovered all four receipts and refused all four IDs plus the legacy ID. The original files and earlier outputs were unchanged.
- **Isolated failure tests.** Local test processes exercised nonzero exit, output overflow, timeout, targeted cancellation and forced supervisor termination during a disposable sleep. The interrupted slot remained blocked. Synthetic records covered missing or damaged files, ledger truncation, swapped receipts and loss of the ledger during execution. No fault was injected into the four real requests or the legacy state.
- **After [#37](https://github.com/kimdat546/infrastructure/pull/37).** [Push CI](https://github.com/kimdat546/infrastructure/actions/runs/50598949850) passed on `ae45116d45c46636de146e374f6259aca7725e19`. The original CLI refused that tracking ref with `source`. Replacing its pin in isolation made the previous synthetic receipt fail with `identity`. The revised CLI verified both sandbox profiles and the four pinned files with `observed_main=ae45116d…`, `source=a33c7d4…`, `requests=4` and `reserved=false`. All five existing results still reported 6/6. No new request was made.
- **Isolated upgrade tests.** A separate local Git fixture accepted the pin and an unrelated file edit on a descendant. It refused a disconnected commit and changes, removal and symlink substitution at each input. A fixture build with an appended version read the previous receipt, recorded a synthetic result and rejected reuse of the earlier ID.
