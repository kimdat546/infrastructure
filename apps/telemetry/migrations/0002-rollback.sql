-- Rollback of 0002-telemetry-v2.sql. NOT APPLIED. Use only together with redeploying the previous
-- receiver and dashboard versions (runbooks/MACHINE_TELEMETRY.md#telemetry-v2-migration).
-- Data effect: agent_audit rows with node='mac' cannot exist under the old CHECK and are NOT copied
-- (data deletion: owner approval required if any exist; check first with
-- SELECT count(*) FROM agent_audit WHERE node='mac'). machine_metrics and telemetry_meta are kept:
-- the previous receiver ignores them and dropping them would delete history.
ALTER TABLE machine_status RENAME TO latest_samples;
CREATE TABLE agent_audit_v1 (
  id INTEGER PRIMARY KEY,
  node TEXT NOT NULL CHECK(node IN ('thinkpad-e480','vps')),
  trace TEXT NOT NULL CHECK(length(trace)=32),
  received INTEGER NOT NULL,
  payload TEXT NOT NULL CHECK(length(payload)<=512 AND json_extract(payload,'$.node') IS node AND json_extract(payload,'$.trace') IS trace),
  UNIQUE(node,trace)
) STRICT;
INSERT INTO agent_audit_v1(id,node,trace,received,payload) SELECT id,node,trace,received,payload FROM agent_audit WHERE node IN ('thinkpad-e480','vps') ORDER BY id;
DROP TABLE agent_audit;
ALTER TABLE agent_audit_v1 RENAME TO agent_audit;
CREATE INDEX audit_by_node_time ON agent_audit(node,received);
