# Offline JSON boundary (staged)

Separate from dependency-free infra-core. Parses bounded provider response bodies with serde_json =1.0.157 (fixes RUSTSEC-2026-0649, 0650, 0659); no raw_value feature, no transport. Outputs versioned projection, not the full JS report. Link presence conservatively marks partial even if it only has previous links. Unknowns stay null; no authorization. First isolated CI resolves lock; review and retain lock before rollout. Full transitive advisory/license review pending. No live data or secrets in tests.
