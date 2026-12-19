CREATE TABLE IF NOT EXISTS telemetry_meta (
  key TEXT PRIMARY KEY CHECK(key IN ('last_prune')),
  value INTEGER NOT NULL
) STRICT;
