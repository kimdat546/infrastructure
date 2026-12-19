CREATE TABLE IF NOT EXISTS agent_audit (
  id INTEGER PRIMARY KEY,
  node TEXT NOT NULL CHECK(node IN ('thinkpad-e480','vps','mac')),
  trace TEXT NOT NULL CHECK(length(trace)=32),
  received INTEGER NOT NULL,
  payload TEXT NOT NULL CHECK(length(payload)<=512 AND json_extract(payload,'$.node') IS node AND json_extract(payload,'$.trace') IS trace),
  UNIQUE(node,trace)
) STRICT;
