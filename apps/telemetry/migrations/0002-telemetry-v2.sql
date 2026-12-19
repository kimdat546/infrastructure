-- Telemetry v2 migration for the live infra-machines D1. NOT APPLIED. Owner step, see
-- runbooks/MACHINE_TELEMETRY.md#telemetry-v2-migration. Expected live state before: tables
-- latest_samples and agent_audit (+ index audit_by_node_time if audit-index.sql was applied).
-- Apply as ONE file so D1 runs it as one unit; every statement is plain DDL/DML (no BEGIN/COMMIT:
-- D1 rejects SQL transaction statements). Verified offline as a single batch on Miniflare D1 and
-- inside BEGIN/COMMIT on node:sqlite by apps/telemetry/migrate-qa.ts. Rollback: 0002-rollback.sql.
--
-- 1. Rename the latest-row table. Column CHECKs refer to columns, not the table name.
ALTER TABLE latest_samples RENAME TO machine_status;
-- 2. Per-sample history with schema 2 overload columns (same text as history.sql).
CREATE TABLE machine_metrics (
  node TEXT NOT NULL CHECK(node IN ('vps','thinkpad-e480','mac')),
  observed INTEGER NOT NULL CHECK(observed>=1700000000),
  cpu_bp INTEGER CHECK(cpu_bp BETWEEN 0 AND 10000),
  memory_total INTEGER CHECK(memory_total>0),
  memory_available INTEGER CHECK(memory_available BETWEEN 0 AND memory_total),
  root_total INTEGER CHECK(root_total>0),
  root_available INTEGER CHECK(root_available BETWEEN 0 AND root_total),
  rx_bps INTEGER CHECK(rx_bps>=0),
  tx_bps INTEGER CHECK(tx_bps>=0),
  uptime_s INTEGER CHECK(uptime_s>=0),
  load1_x100 INTEGER CHECK(load1_x100>=0),
  load5_x100 INTEGER CHECK(load5_x100>=0),
  load15_x100 INTEGER CHECK(load15_x100>=0),
  swap_used INTEGER CHECK(swap_used BETWEEN 0 AND swap_total),
  swap_total INTEGER CHECK(swap_total>=0),
  psi_cpu_bp INTEGER CHECK(psi_cpu_bp BETWEEN 0 AND 10000),
  psi_memory_bp INTEGER CHECK(psi_memory_bp BETWEEN 0 AND 10000),
  psi_memory_full_bp INTEGER CHECK(psi_memory_full_bp BETWEEN 0 AND 10000),
  psi_io_bp INTEGER CHECK(psi_io_bp BETWEEN 0 AND 10000),
  temp_dc INTEGER CHECK(temp_dc BETWEEN -400 AND 1500),
  mem_pressure INTEGER CHECK(mem_pressure BETWEEN 0 AND 2),
  thermal INTEGER CHECK(thermal BETWEEN 0 AND 3),
  cpu_limit_pct INTEGER CHECK(cpu_limit_pct BETWEEN 0 AND 100),
  PRIMARY KEY(observed,node)
) STRICT, WITHOUT ROWID;
-- 3. Retention guard (same text as retention-meta.sql).
CREATE TABLE telemetry_meta (
  key TEXT PRIMARY KEY CHECK(key IN ('last_prune')),
  value INTEGER NOT NULL
) STRICT;
-- 4. Rebuild agent_audit so the node CHECK allows 'mac'. SQLite cannot alter a CHECK in place.
--    Ids, traces and payloads are copied unchanged; dropping the old table drops its index.
CREATE TABLE agent_audit_v2 (
  id INTEGER PRIMARY KEY,
  node TEXT NOT NULL CHECK(node IN ('thinkpad-e480','vps','mac')),
  trace TEXT NOT NULL CHECK(length(trace)=32),
  received INTEGER NOT NULL,
  payload TEXT NOT NULL CHECK(length(payload)<=512 AND json_extract(payload,'$.node') IS node AND json_extract(payload,'$.trace') IS trace),
  UNIQUE(node,trace)
) STRICT;
INSERT INTO agent_audit_v2(id,node,trace,received,payload) SELECT id,node,trace,received,payload FROM agent_audit ORDER BY id;
DROP TABLE agent_audit;
ALTER TABLE agent_audit_v2 RENAME TO agent_audit;
CREATE INDEX audit_by_node_time ON agent_audit(node,received);
