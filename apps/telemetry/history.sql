CREATE TABLE IF NOT EXISTS sample_history (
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
  PRIMARY KEY(observed,node)
) STRICT, WITHOUT ROWID;
