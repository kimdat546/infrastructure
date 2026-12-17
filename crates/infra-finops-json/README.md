# Offline JSON boundary (validated offline)

Separate from dependency-free infra-core. Parses bounded provider response bodies with serde_json =1.0.157 (fixes RUSTSEC-2026-0649, 0650, 0659); no raw_value feature. Fixed provider adapter routes and native Unix curl transport are now implemented. Outputs versioned projection, not the full JS report. Link presence conservatively marks partial even if it only has previous links. Unknowns stay null; no authorization. Cargo.lock generated and retained; green CI 50122814078 validates locked build, native tests and Wasm. Review all transitive dependencies before rollout. Full transitive advisory/license review pending. No live data or secrets in tests.

Native transport requires trusted patched /usr/bin/curl with header_json support (8.5.0 available in CI). No live HTTPS transfer tested. Mock tests cover request construction, error mapping, account validation and supplemental data; parser unit test checks bounded output. Green CI 50124554532. No credentials or production collection authorized. Full dependency/security and report contract review remains.

Full wire reports and native explicit FinOps CLI now implemented and checked against 28 independent full report cases. Legacy FinOps source removed from active tree. Native HTTPS transfer and dependency/security review remain pending. No live collection in CI or public logs.
