-- infra-mcp-dev agent inbox (D1). NOT APPLIED by this repository: applying it to
-- the live database is an owner step (runbooks/MCP_MULTI_CLIENT.md, "Agent inbox").
-- Size limits mirror crates/infra-finops-json/src/mcp_inbox.rs and are enforced
-- twice (Rust validation and these CHECK constraints). length() counts characters.
CREATE TABLE IF NOT EXISTS tasks (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  title TEXT NOT NULL CHECK(length(title) BETWEEN 1 AND 200),
  body TEXT NOT NULL DEFAULT '' CHECK(length(body) <= 4000),
  status TEXT NOT NULL DEFAULT 'open' CHECK(status IN ('open','claimed','done','cancelled')),
  assignee TEXT CHECK(assignee IS NULL OR length(assignee) BETWEEN 1 AND 32),
  created_by TEXT NOT NULL CHECK(length(created_by) BETWEEN 1 AND 32),
  claimed_by TEXT CHECK(claimed_by IS NULL OR length(claimed_by) BETWEEN 1 AND 32),
  claim_expires_at INTEGER CHECK(claim_expires_at IS NULL OR claim_expires_at >= 0),
  result TEXT CHECK(result IS NULL OR length(result) <= 4000),
  links TEXT NOT NULL DEFAULT '[]'
    CHECK(length(links) <= 4500 AND json_valid(links) AND json_type(links) = 'array'
          AND json_array_length(links) <= 8),
  created_at INTEGER NOT NULL CHECK(created_at >= 0),
  updated_at INTEGER NOT NULL CHECK(updated_at >= created_at),
  CHECK(status <> 'claimed' OR (claimed_by IS NOT NULL AND claim_expires_at IS NOT NULL))
) STRICT;

CREATE TABLE IF NOT EXISTS messages (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  task_id INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
  author TEXT NOT NULL CHECK(length(author) BETWEEN 1 AND 32),
  body TEXT NOT NULL CHECK(length(body) BETWEEN 1 AND 4000),
  created_at INTEGER NOT NULL CHECK(created_at >= 0)
) STRICT;

CREATE INDEX IF NOT EXISTS tasks_queue ON tasks(status, assignee, id);
CREATE INDEX IF NOT EXISTS tasks_retention ON tasks(status, updated_at, id);
CREATE INDEX IF NOT EXISTS messages_by_task ON messages(task_id, id);
