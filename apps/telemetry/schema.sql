CREATE TABLE IF NOT EXISTS latest_samples (
  node TEXT PRIMARY KEY CHECK(node IN ('vps','thinkpad-e480','mac')),
  observed INTEGER NOT NULL CHECK(observed>=1700000000),
  payload TEXT NOT NULL CHECK(length(payload)<=1024 AND json_extract(payload,'$.node') IS node AND json_extract(payload,'$.observed') IS observed)
) STRICT;
