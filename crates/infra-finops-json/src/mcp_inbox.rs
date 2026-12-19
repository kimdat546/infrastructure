//! Agent inbox: validation, fixed SQL plans and result rendering for the six
//! inbox MCP tools. Pure and platform independent: the adapter executes the
//! returned statements as one D1 batch (a transaction) and hands the rows back
//! to [`render`]. Every statement touches only the `tasks` and `messages`
//! tables (see `apps/mcp/migrations/0001_agent_inbox.sql`); SQL text is fixed
//! here and every caller value is a bound parameter. The acting agent name is
//! derived from the verified client id through the trusted `INBOX_AGENTS`
//! mapping, never from tool arguments.
use crate::mcp_auth;
use serde_json::{Map, Value, json};

pub const TITLE_MAX: usize = 200;
pub const TEXT_MAX: usize = 4000;
pub const LINK_MAX: usize = 512;
pub const LINKS_MAX: usize = 8;
pub const AGENT_NAME_MAX: usize = 32;
pub const AGENTS_MAX: usize = 32;
pub const MESSAGES_PER_TASK: u32 = 100;
pub const ACTIVE_TASKS_MAX: u32 = 500;
pub const LIST_DEFAULT: u64 = 20;
pub const LIST_MAX: u64 = 50;
/// Messages returned per `task_get`; page with `after_message_id`.
pub const MESSAGES_PAGE: usize = 50;
pub const LEASE_DEFAULT: u64 = 1800;
pub const LEASE_MIN: u64 = 300;
pub const LEASE_MAX: u64 = 7200;
pub const RETENTION_SECS: u64 = 90 * 86_400;
pub const PRUNE_INTERVAL_SECS: u64 = 3600;
pub const PRUNE_BATCH: u32 = 20;
const MAX_ID: u64 = 9_007_199_254_740_991;

/// Canonical tool names. Underscores keep them valid for clients whose function
/// names must match `^[a-zA-Z0-9_-]+$`; dotted aliases are accepted on call.
pub const TOOLS: [&str; 6] = [
    "tasks_list",
    "task_get",
    "task_create",
    "task_claim",
    "task_comment",
    "task_complete",
];

/// Map a requested tool name (canonical or dotted alias) to its canonical name.
pub fn canonical(name: &str) -> Option<&'static str> {
    let dotted = [
        "tasks.list",
        "task.get",
        "task.create",
        "task.claim",
        "task.comment",
        "task.complete",
    ];
    TOOLS
        .iter()
        .zip(dotted)
        .find(|(c, d)| **c == name || *d == name)
        .map(|(c, _)| *c)
}

/// One fixed statement with bound parameters (JSON null, integer or string).
#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    pub sql: &'static str,
    pub params: Vec<Value>,
}
impl Stmt {
    pub fn to_json(&self) -> Value {
        json!({"sql":self.sql,"params":self.params})
    }
}

/// Agent name: lowercase, digits and `-`, 1..=32 characters.
pub fn agent_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= AGENT_NAME_MAX
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Parse trusted `name=client_id,...` configuration. Any malformed, duplicate or
/// oversized entry rejects the whole mapping (fail closed).
pub fn parse_agents(list: &str) -> Option<Vec<(&str, &str)>> {
    if list.len() > 4096 {
        return None;
    }
    let mut out: Vec<(&str, &str)> = Vec::new();
    for pair in list.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (name, id) = pair.split_once('=')?;
        let (name, id) = (name.trim(), id.trim());
        if !agent_name(name)
            || !mcp_auth::client_identifier(id)
            || out.iter().any(|(n, c)| *n == name || *c == id)
        {
            return None;
        }
        out.push((name, id));
    }
    (out.len() <= AGENTS_MAX).then_some(out)
}

pub fn agents_valid(agents: &[(&str, &str)]) -> bool {
    agents.len() <= AGENTS_MAX
        && agents.iter().enumerate().all(|(i, (n, c))| {
            agent_name(n)
                && mcp_auth::client_identifier(c)
                && agents[..i].iter().all(|(n2, c2)| n2 != n && c2 != c)
        })
}

/// The agent name for a verified client id; `None` means the client may not use
/// the inbox. Only the signed client id is consulted.
pub fn actor<'a>(agents: &[(&'a str, &str)], client_id: &str) -> Option<&'a str> {
    agents
        .iter()
        .find(|(_, c)| *c == client_id)
        .map(|(n, _)| *n)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invalid(pub &'static str);

fn text(
    v: &Value,
    field: &'static str,
    max: usize,
    required: bool,
) -> Result<Option<String>, Invalid> {
    match v {
        Value::Null if !required => Ok(None),
        Value::String(s) => {
            let ok = s.chars().count() <= max
                && !s.trim().is_empty()
                && !s
                    .chars()
                    .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'));
            ok.then(|| Some(s.clone())).ok_or(Invalid(field))
        }
        _ => Err(Invalid(field)),
    }
}
fn id(v: &Value, field: &'static str) -> Result<u64, Invalid> {
    v.as_u64()
        .filter(|n| (1..=MAX_ID).contains(n))
        .ok_or(Invalid(field))
}
fn agent<'a>(
    v: &Value,
    field: &'static str,
    agents: &[(&'a str, &str)],
) -> Result<Option<&'a str>, Invalid> {
    match v {
        Value::Null => Ok(None),
        Value::String(s) => agents
            .iter()
            .find(|(n, _)| n == s)
            .map(|(n, _)| Some(*n))
            .ok_or(Invalid(field)),
        _ => Err(Invalid(field)),
    }
}
fn link(s: &str) -> bool {
    s.len() <= LINK_MAX && mcp_auth::https(s)
}
/// `https://github.com/<owner>/<repo>/pull/<n>` only.
pub fn pr_url(s: &str) -> bool {
    let Some(rest) = s.strip_prefix("https://github.com/") else {
        return false;
    };
    let parts: Vec<_> = rest.split('/').collect();
    let name = |p: &str| {
        !p.is_empty()
            && p.len() <= 100
            && p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
            && p != "."
            && p != ".."
    };
    s.len() <= LINK_MAX
        && parts.len() == 4
        && name(parts[0])
        && name(parts[1])
        && parts[2] == "pull"
        && !parts[3].is_empty()
        && parts[3].len() <= 9
        && parts[3].bytes().all(|b| b.is_ascii_digit())
        && !parts[3].starts_with('0')
}

#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    List {
        status: Option<&'static str>,
        assignee: Option<String>,
        claimed_by: Option<String>,
        limit: u64,
    },
    Get {
        id: u64,
        after_message_id: u64,
    },
    Create {
        title: String,
        body: String,
        assignee: Option<String>,
        links: Vec<String>,
    },
    Claim {
        id: u64,
        lease: u64,
    },
    Comment {
        id: u64,
        body: String,
    },
    Complete {
        id: u64,
        result: String,
        pr_url: Option<String>,
        status: &'static str,
    },
}

fn only(args: &Map<String, Value>, allowed: &[&str]) -> Result<(), Invalid> {
    match args.keys().find(|k| !allowed.contains(&k.as_str())) {
        // Includes attempts to pass created_by / author / claimed_by identity.
        Some(_) => Err(Invalid("unknown_argument")),
        None => Ok(()),
    }
}

/// Validate tool arguments. `tool` must be canonical.
pub fn parse(tool: &str, args: Option<&Value>, agents: &[(&str, &str)]) -> Result<Op, Invalid> {
    let empty = Map::new();
    let a = match args {
        None => &empty,
        Some(Value::Object(m)) => m,
        Some(_) => return Err(Invalid("arguments")),
    };
    let g = |k: &str| a.get(k).unwrap_or(&Value::Null);
    match tool {
        "tasks_list" => {
            only(a, &["status", "assignee", "claimed_by", "limit"])?;
            let status = match g("status") {
                Value::Null => None,
                Value::String(s) => Some(
                    ["open", "claimed", "done", "cancelled"]
                        .into_iter()
                        .find(|x| x == s)
                        .ok_or(Invalid("status"))?,
                ),
                _ => return Err(Invalid("status")),
            };
            let limit = match g("limit") {
                Value::Null => LIST_DEFAULT,
                v => v
                    .as_u64()
                    .filter(|n| (1..=LIST_MAX).contains(n))
                    .ok_or(Invalid("limit"))?,
            };
            Ok(Op::List {
                status,
                assignee: agent(g("assignee"), "assignee", agents)?.map(str::to_owned),
                claimed_by: agent(g("claimed_by"), "claimed_by", agents)?.map(str::to_owned),
                limit,
            })
        }
        "task_get" => {
            only(a, &["id", "after_message_id"])?;
            let after_message_id = match g("after_message_id") {
                Value::Null => 0,
                v => v
                    .as_u64()
                    .filter(|n| *n <= MAX_ID)
                    .ok_or(Invalid("after_message_id"))?,
            };
            Ok(Op::Get {
                id: id(g("id"), "id")?,
                after_message_id,
            })
        }
        "task_create" => {
            only(a, &["title", "body", "assignee", "links"])?;
            let links = match g("links") {
                Value::Null => Vec::new(),
                Value::Array(items) if items.len() <= LINKS_MAX => items
                    .iter()
                    .map(|v| {
                        v.as_str()
                            .filter(|s| link(s))
                            .map(str::to_owned)
                            .ok_or(Invalid("links"))
                    })
                    .collect::<Result<_, _>>()?,
                _ => return Err(Invalid("links")),
            };
            Ok(Op::Create {
                title: text(g("title"), "title", TITLE_MAX, true)?.unwrap_or_default(),
                body: text(g("body"), "body", TEXT_MAX, false)?.unwrap_or_default(),
                assignee: agent(g("assignee"), "assignee", agents)?.map(str::to_owned),
                links,
            })
        }
        "task_claim" => {
            only(a, &["id", "lease_seconds"])?;
            let lease = match g("lease_seconds") {
                Value::Null => LEASE_DEFAULT,
                v => v
                    .as_u64()
                    .filter(|n| (LEASE_MIN..=LEASE_MAX).contains(n))
                    .ok_or(Invalid("lease_seconds"))?,
            };
            Ok(Op::Claim {
                id: id(g("id"), "id")?,
                lease,
            })
        }
        "task_comment" => {
            only(a, &["id", "body"])?;
            Ok(Op::Comment {
                id: id(g("id"), "id")?,
                body: text(g("body"), "body", TEXT_MAX, true)?.unwrap_or_default(),
            })
        }
        "task_complete" => {
            only(a, &["id", "result", "pr_url", "status"])?;
            let pr = match g("pr_url") {
                Value::Null => None,
                Value::String(s) if pr_url(s) => Some(s.clone()),
                _ => return Err(Invalid("pr_url")),
            };
            let status = match g("status") {
                Value::Null => "done",
                Value::String(s) if s == "done" => "done",
                Value::String(s) if s == "cancelled" => "cancelled",
                _ => return Err(Invalid("status")),
            };
            Ok(Op::Complete {
                id: id(g("id"), "id")?,
                result: text(g("result"), "result", TEXT_MAX, true)?.unwrap_or_default(),
                pr_url: pr,
                status,
            })
        }
        _ => Err(Invalid("tool")),
    }
}

// Effective status: an expired claim reads as open so another agent can take it.
const LIST_SQL: &str = "SELECT t.id,t.title,t.assignee,t.created_by,t.claimed_by,t.claim_expires_at,\
t.links,t.created_at,t.updated_at,\
CASE WHEN t.status='claimed' AND t.claim_expires_at<=?1 THEN 'open' ELSE t.status END AS status,\
(SELECT count(*) FROM messages m WHERE m.task_id=t.id) AS message_count,\
(SELECT max(m.id) FROM messages m WHERE m.task_id=t.id) AS last_message_id \
FROM tasks t WHERE (?2 IS NULL OR (CASE WHEN t.status='claimed' AND t.claim_expires_at<=?1 THEN 'open' ELSE t.status END)=?2) \
AND (?3 IS NULL OR t.assignee=?3) AND (?4 IS NULL OR t.claimed_by=?4) ORDER BY t.id LIMIT ?5";
const GET_TASK_SQL: &str = "SELECT id,title,body,assignee,created_by,claimed_by,claim_expires_at,result,links,\
created_at,updated_at,CASE WHEN status='claimed' AND claim_expires_at<=?2 THEN 'open' ELSE status END AS status \
FROM tasks WHERE id=?1";
const GET_MESSAGES_SQL: &str = "SELECT id,author,body,created_at FROM messages WHERE task_id=?1 AND id>?2 ORDER BY id LIMIT 50";
const CREATE_SQL: &str = "INSERT INTO tasks(title,body,status,assignee,created_by,links,created_at,updated_at) \
SELECT ?1,?2,'open',?3,?4,?5,?6,?6 WHERE (SELECT count(*) FROM tasks WHERE status IN ('open','claimed'))<?7 RETURNING id";
// Atomic: a single UPDATE decides the winner; a live claim by someone else never matches.
const CLAIM_SQL: &str = "UPDATE tasks SET status='claimed',claimed_by=?1,claim_expires_at=?2,updated_at=?3 \
WHERE id=?4 AND (assignee IS NULL OR assignee=?1) AND (status='open' OR (status='claimed' AND \
(claim_expires_at<=?3 OR claimed_by=?1))) RETURNING id,claimed_by,claim_expires_at";
const STATE_SQL: &str =
    "SELECT status,assignee,created_by,claimed_by,claim_expires_at FROM tasks WHERE id=?1";
const COMMENT_SQL: &str = "INSERT INTO messages(task_id,author,body,created_at) SELECT ?1,?2,?3,?4 \
WHERE EXISTS(SELECT 1 FROM tasks WHERE id=?1) AND (SELECT count(*) FROM messages WHERE task_id=?1)<?5 RETURNING id";
const COMMENT_STATE_SQL: &str = "SELECT (SELECT count(*) FROM tasks WHERE id=?1) AS task_exists,\
(SELECT count(*) FROM messages WHERE task_id=?1) AS message_count";
// The claimer finishes (done or cancelled); the creator may cancel an unclaimed task.
const COMPLETE_SQL: &str = "UPDATE tasks SET status=?2,result=?3,links=CASE WHEN ?4 IS NULL OR \
json_array_length(links)>=8 THEN links ELSE json_insert(links,'$[#]',?4) END,claim_expires_at=NULL,updated_at=?5 \
WHERE id=?1 AND ((status='claimed' AND claimed_by=?6) OR (?2='cancelled' AND created_by=?6 AND \
(status='open' OR (status='claimed' AND claim_expires_at<=?5)))) RETURNING id,status,links";
const PRUNE_MESSAGES_SQL: &str = "DELETE FROM messages WHERE task_id IN (SELECT id FROM tasks WHERE \
status IN ('done','cancelled') AND updated_at<?1 ORDER BY updated_at,id LIMIT ?2)";
const PRUNE_TASKS_SQL: &str = "DELETE FROM tasks WHERE id IN (SELECT id FROM tasks WHERE \
status IN ('done','cancelled') AND updated_at<?1 ORDER BY updated_at,id LIMIT ?2) \
AND NOT EXISTS (SELECT 1 FROM messages m WHERE m.task_id=tasks.id)";

fn opt(v: &Option<String>) -> Value {
    v.as_ref().map_or(Value::Null, |s| json!(s))
}

/// Statements for one validated call. `actor` is the verified agent name.
pub fn plan(op: &Op, actor: &str, now: u64) -> Vec<Stmt> {
    let s = |sql, params| Stmt { sql, params };
    match op {
        Op::List {
            status,
            assignee,
            claimed_by,
            limit,
        } => vec![s(
            LIST_SQL,
            vec![
                json!(now),
                json!(status),
                opt(assignee),
                opt(claimed_by),
                json!(limit),
            ],
        )],
        Op::Get {
            id,
            after_message_id,
        } => vec![
            s(GET_TASK_SQL, vec![json!(id), json!(now)]),
            s(GET_MESSAGES_SQL, vec![json!(id), json!(after_message_id)]),
        ],
        Op::Create {
            title,
            body,
            assignee,
            links,
        } => vec![s(
            CREATE_SQL,
            vec![
                json!(title),
                json!(body),
                opt(assignee),
                json!(actor),
                json!(Value::from(links.clone()).to_string()),
                json!(now),
                json!(ACTIVE_TASKS_MAX),
            ],
        )],
        Op::Claim { id, lease } => vec![
            s(
                CLAIM_SQL,
                vec![json!(actor), json!(now + lease), json!(now), json!(id)],
            ),
            s(STATE_SQL, vec![json!(id)]),
        ],
        Op::Comment { id, body } => vec![
            s(
                COMMENT_SQL,
                vec![
                    json!(id),
                    json!(actor),
                    json!(body),
                    json!(now),
                    json!(MESSAGES_PER_TASK),
                ],
            ),
            s(COMMENT_STATE_SQL, vec![json!(id)]),
        ],
        Op::Complete {
            id,
            result,
            pr_url,
            status,
        } => vec![
            s(
                COMPLETE_SQL,
                vec![
                    json!(id),
                    json!(status),
                    json!(result),
                    opt(pr_url),
                    json!(now),
                    json!(actor),
                ],
            ),
            s(STATE_SQL, vec![json!(id)]),
        ],
    }
}

/// Opportunistic retention: done/cancelled tasks untouched for 90 days, with
/// their messages, at most [`PRUNE_BATCH`] tasks per run.
pub fn prune(now: u64) -> Vec<Stmt> {
    let cutoff = json!(now.saturating_sub(RETENTION_SECS));
    vec![
        Stmt {
            sql: PRUNE_MESSAGES_SQL,
            params: vec![cutoff.clone(), json!(PRUNE_BATCH)],
        },
        Stmt {
            sql: PRUNE_TASKS_SQL,
            params: vec![cutoff, json!(PRUNE_BATCH)],
        },
    ]
}

fn rows(results: &[Value], i: usize) -> &[Value] {
    results
        .get(i)
        .and_then(|r| r["rows"].as_array())
        .map_or(&[], Vec::as_slice)
}
fn links_of(v: &Value) -> Value {
    v.as_str()
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .filter(Value::is_array)
        .unwrap_or_else(|| json!([]))
}
fn task_view(r: &Value, full: bool) -> Value {
    let mut t = json!({"id":r["id"],"title":r["title"],"status":r["status"],"assignee":r["assignee"],
        "created_by":r["created_by"],"claimed_by":r["claimed_by"],"claim_expires_at":r["claim_expires_at"],
        "links":links_of(&r["links"]),"created_at":r["created_at"],"updated_at":r["updated_at"]});
    if full {
        t["body"] = r["body"].clone();
        t["result"] = r["result"].clone();
    } else {
        t["message_count"] = r["message_count"].clone();
        t["last_message_id"] = r["last_message_id"].clone();
    }
    t
}
fn state_reason(state: &[Value], actor: &str, now: u64) -> Value {
    let Some(st) = state.first() else {
        return json!({"error":"not_found"});
    };
    let live_other = st["status"] == "claimed"
        && st["claimed_by"] != actor
        && st["claim_expires_at"].as_u64().is_some_and(|e| e > now);
    if live_other {
        json!({"error":"claimed_by_other","claimed_by":st["claimed_by"],"claim_expires_at":st["claim_expires_at"]})
    } else if st["assignee"].is_string() && st["assignee"] != actor && st["status"] != "done" {
        json!({"error":"assigned_to_other","assignee":st["assignee"],"status":st["status"]})
    } else {
        json!({"error":"invalid_state","status":st["status"]})
    }
}

/// Tool payload for the executed statements' rows (`[{"rows":[...]}, ...]`).
/// A payload with an `error` key is reported as an MCP tool error.
pub fn render(tool: &str, actor: &str, now: u64, results: &[Value]) -> Value {
    match tool {
        "tasks_list" => {
            let tasks: Vec<_> = rows(results, 0)
                .iter()
                .map(|r| task_view(r, false))
                .collect();
            json!({"tasks":tasks,"now":now})
        }
        "task_get" => match rows(results, 0).first() {
            None => json!({"error":"not_found"}),
            Some(t) => {
                let messages: Vec<_> = rows(results, 1)
                    .iter()
                    .map(|m| json!({"id":m["id"],"author":m["author"],"body":m["body"],"created_at":m["created_at"]}))
                    .collect();
                let more = messages.len() >= MESSAGES_PAGE;
                json!({"task":task_view(t, true),"messages":messages,"more_messages":more,"now":now})
            }
        },
        "task_create" => match rows(results, 0).first() {
            Some(r) => json!({"id":r["id"],"status":"open","created_by":actor}),
            None => json!({"error":"inbox_full","max_active_tasks":ACTIVE_TASKS_MAX}),
        },
        "task_claim" => match rows(results, 0).first() {
            Some(r) => json!({"id":r["id"],"status":"claimed","claimed_by":r["claimed_by"],
                "claim_expires_at":r["claim_expires_at"]}),
            None => state_reason(rows(results, 1), actor, now),
        },
        "task_comment" => match rows(results, 0).first() {
            Some(r) => json!({"message_id":r["id"],"author":actor}),
            None => match rows(results, 1).first() {
                Some(s) if s["task_exists"] == 1 => {
                    json!({"error":"message_limit","max_messages":MESSAGES_PER_TASK})
                }
                _ => json!({"error":"not_found"}),
            },
        },
        "task_complete" => match rows(results, 0).first() {
            Some(r) => json!({"id":r["id"],"status":r["status"],"links":links_of(&r["links"])}),
            None => match rows(results, 1).first() {
                None => json!({"error":"not_found"}),
                Some(st) => {
                    json!({"error":"not_claimer","status":st["status"],"claimed_by":st["claimed_by"]})
                }
            },
        },
        _ => json!({"error":"tool"}),
    }
}

/// MCP tool descriptors for `tools/list`.
pub fn descriptors() -> Vec<Value> {
    let id = json!({"type":"integer","minimum":1});
    let agent = json!({"type":"string","maxLength":AGENT_NAME_MAX,"pattern":"^[a-z0-9-]+$"});
    let schema = |props: Value, required: &[&str]| json!({"type":"object","properties":props,"required":required,"additionalProperties":false});
    let write = |read: bool| json!({"readOnlyHint":read,"destructiveHint":false,"idempotentHint":false,"openWorldHint":false});
    let entry = |name: &str, description: &str, input: Value, read: bool| {
        json!({"name":name,"description":description,"inputSchema":input,"annotations":write(read),
            "securitySchemes":[{"type":"oauth2","scopes":[]}]})
    };
    vec![
        entry(
            "tasks_list",
            "List inbox tasks (oldest first). Filter by status (an expired claim counts as open), assignee or claimed_by.",
            schema(
                json!({"status":{"type":"string","enum":["open","claimed","done","cancelled"]},
                    "assignee":agent,"claimed_by":agent,"limit":{"type":"integer","minimum":1,"maximum":LIST_MAX}}),
                &[],
            ),
            true,
        ),
        entry(
            "task_get",
            "Get one task with its messages; pass after_message_id to read only newer messages.",
            schema(
                json!({"id":id,"after_message_id":{"type":"integer","minimum":0}}),
                &["id"],
            ),
            true,
        ),
        entry(
            "task_create",
            "Create an open task. The creator is the authenticated agent.",
            schema(
                json!({"title":{"type":"string","maxLength":TITLE_MAX},"body":{"type":"string","maxLength":TEXT_MAX},
                    "assignee":agent,"links":{"type":"array","maxItems":LINKS_MAX,"items":{"type":"string","format":"uri","maxLength":LINK_MAX}}}),
                &["title"],
            ),
            false,
        ),
        entry(
            "task_claim",
            "Atomically claim an open task (or renew your own claim) for lease_seconds; an expired claim can be taken over.",
            schema(
                json!({"id":id,"lease_seconds":{"type":"integer","minimum":LEASE_MIN,"maximum":LEASE_MAX}}),
                &["id"],
            ),
            false,
        ),
        entry(
            "task_comment",
            "Add a message to a task. The author is the authenticated agent.",
            schema(
                json!({"id":id,"body":{"type":"string","maxLength":TEXT_MAX}}),
                &["id", "body"],
            ),
            false,
        ),
        entry(
            "task_complete",
            "Finish a task you claimed with a result and optional GitHub PR link; status cancelled is also allowed for the creator of an unclaimed task.",
            schema(
                json!({"id":id,"result":{"type":"string","maxLength":TEXT_MAX},
                    "pr_url":{"type":"string","maxLength":LINK_MAX,"pattern":"^https://github\\.com/[^/]+/[^/]+/pull/[1-9][0-9]*$"},
                    "status":{"type":"string","enum":["done","cancelled"]}}),
                &["id", "result"],
            ),
            false,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    const AGENTS: [(&str, &str); 2] = [("dot", "dot-client"), ("claude", "svc.access")];

    #[test]
    fn agent_mapping_is_strict() {
        assert_eq!(
            parse_agents("dot=dot-client, claude=svc.access").unwrap(),
            AGENTS.to_vec()
        );
        assert_eq!(parse_agents("").unwrap(), vec![]);
        for bad in [
            "Dot=x",
            "dot=",
            "dot",
            "dot=a,dot=b",
            "a=x,b=x",
            "dot=a b",
            "toolongtoolongtoolongtoolongtoolong=x",
        ] {
            assert!(parse_agents(bad).is_none(), "{bad}");
        }
        assert!(agents_valid(&AGENTS));
        assert!(!agents_valid(&[("a", "x"), ("b", "x")]));
        assert_eq!(actor(&AGENTS, "svc.access"), Some("claude"));
        // A caller whose raw id equals an agent name is not that agent.
        assert_eq!(actor(&AGENTS, "dot"), None);
    }

    #[test]
    fn identity_comes_only_from_actor() {
        for (tool, args) in [
            ("task_create", json!({"title":"t","created_by":"claude"})),
            ("task_comment", json!({"id":1,"body":"b","author":"claude"})),
            ("task_claim", json!({"id":1,"claimed_by":"claude"})),
            (
                "task_complete",
                json!({"id":1,"result":"r","actor":"claude"}),
            ),
        ] {
            assert_eq!(
                parse(tool, Some(&args), &AGENTS),
                Err(Invalid("unknown_argument")),
                "{tool}"
            );
        }
        let op = parse("task_comment", Some(&json!({"id":3,"body":"hi"})), &AGENTS).unwrap();
        let p = plan(&op, "dot", 1000);
        assert_eq!(p[0].params[1], "dot");
        let op = parse(
            "task_create",
            Some(&json!({"title":"t","assignee":"claude"})),
            &AGENTS,
        )
        .unwrap();
        let p = plan(&op, "dot", 1000);
        assert_eq!(p[0].params[3], "dot");
        assert_eq!(p[0].params[2], "claude");
        let op = parse("task_claim", Some(&json!({"id":7})), &AGENTS).unwrap();
        let p = plan(&op, "claude", 1000);
        assert_eq!(
            p[0].params,
            vec![json!("claude"), json!(2800), json!(1000), json!(7)]
        );
    }

    #[test]
    fn size_and_shape_limits() {
        let long = |n: usize| "x".repeat(n);
        let ok = |tool: &str, a: Value| parse(tool, Some(&a), &AGENTS).is_ok();
        let field = |tool: &str, a: Value| parse(tool, Some(&a), &AGENTS).unwrap_err().0;
        assert!(ok(
            "task_create",
            json!({"title":long(TITLE_MAX),"body":long(TEXT_MAX)})
        ));
        assert_eq!(
            field("task_create", json!({"title":long(TITLE_MAX + 1)})),
            "title"
        );
        assert_eq!(
            field(
                "task_create",
                json!({"title":"t","body":long(TEXT_MAX + 1)})
            ),
            "body"
        );
        assert_eq!(field("task_create", json!({"title":"   "})), "title");
        assert_eq!(field("task_create", json!({"title":"a\u{0}b"})), "title");
        assert_eq!(field("task_create", json!({})), "title");
        assert_eq!(
            field("task_create", json!({"title":"t","assignee":"nobody"})),
            "assignee"
        );
        assert_eq!(
            field(
                "task_create",
                json!({"title":"t","links":["http://x.example"]})
            ),
            "links"
        );
        let nine: Vec<_> = (0..9).map(|i| format!("https://x.example/{i}")).collect();
        assert_eq!(
            field("task_create", json!({"title":"t","links":nine})),
            "links"
        );
        assert!(ok(
            "task_create",
            json!({"title":"multi\nline\tok","links":["https://x.example/a"]})
        ));
        assert_eq!(
            field("task_comment", json!({"id":1,"body":long(TEXT_MAX + 1)})),
            "body"
        );
        assert_eq!(field("task_comment", json!({"id":0,"body":"b"})), "id");
        assert_eq!(field("task_comment", json!({"id":"1","body":"b"})), "id");
        assert_eq!(
            field("task_claim", json!({"id":1,"lease_seconds":10})),
            "lease_seconds"
        );
        assert_eq!(
            field("task_claim", json!({"id":1,"lease_seconds":LEASE_MAX + 1})),
            "lease_seconds"
        );
        assert_eq!(field("tasks_list", json!({"limit":LIST_MAX + 1})), "limit");
        assert_eq!(field("tasks_list", json!({"status":"pending"})), "status");
        assert_eq!(
            field("task_complete", json!({"id":1,"result":long(TEXT_MAX + 1)})),
            "result"
        );
        assert_eq!(
            field(
                "task_complete",
                json!({"id":1,"result":"r","status":"open"})
            ),
            "status"
        );
        for bad in [
            "https://github.com/o/r/pull/0",
            "https://github.com/o/r/issues/1",
            "https://github.com/o/r/pull/1?x",
            "https://gitlab.com/o/r/pull/1",
            "https://github.com/o/../pull/1",
        ] {
            assert_eq!(
                field("task_complete", json!({"id":1,"result":"r","pr_url":bad})),
                "pr_url",
                "{bad}"
            );
        }
        assert!(ok(
            "task_complete",
            json!({"id":1,"result":"r","pr_url":"https://github.com/kimdat546/infrastructure/pull/8"})
        ));
        assert_eq!(
            parse("task_get", Some(&json!([1])), &AGENTS),
            Err(Invalid("arguments"))
        );
        assert!(parse("tasks_list", None, &AGENTS).is_ok());
    }

    #[test]
    fn statements_touch_only_inbox_tables() {
        let ops = [
            parse("tasks_list", None, &AGENTS).unwrap(),
            parse("task_get", Some(&json!({"id":1})), &AGENTS).unwrap(),
            parse("task_create", Some(&json!({"title":"t"})), &AGENTS).unwrap(),
            parse("task_claim", Some(&json!({"id":1})), &AGENTS).unwrap(),
            parse("task_comment", Some(&json!({"id":1,"body":"b"})), &AGENTS).unwrap(),
            parse(
                "task_complete",
                Some(&json!({"id":1,"result":"r"})),
                &AGENTS,
            )
            .unwrap(),
        ];
        let mut all: Vec<Stmt> = ops.iter().flat_map(|o| plan(o, "dot", 5)).collect();
        all.extend(prune(RETENTION_SECS + 10));
        for st in &all {
            let lower = st.sql.to_ascii_lowercase();
            for word in [
                "drop ", "alter ", "pragma", "attach", "create ", "replace", ";",
            ] {
                assert!(!lower.contains(word), "{word} in {}", st.sql);
            }
            for target in ["insert into ", "update ", "delete from ", "from "] {
                for (i, _) in lower.match_indices(target) {
                    let table: String = lower[i + target.len()..]
                        .chars()
                        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                        .collect();
                    assert!(
                        table == "tasks" || table == "messages",
                        "{table} in {}",
                        st.sql
                    );
                }
            }
            assert!(
                st.params
                    .iter()
                    .all(|p| p.is_null() || p.is_u64() || p.is_string())
            );
        }
        assert_eq!(
            prune(RETENTION_SECS + 10)[0].params,
            vec![json!(10), json!(PRUNE_BATCH)]
        );
        assert_eq!(prune(5)[0].params[0], 0);
    }

    #[test]
    fn render_reasons() {
        let claim = |state: Value| {
            render(
                "task_claim",
                "dot",
                100,
                &[json!({"rows":[]}), json!({"rows":state})],
            )
        };
        assert_eq!(claim(json!([]))["error"], "not_found");
        assert_eq!(
            claim(
                json!([{"status":"claimed","assignee":null,"claimed_by":"claude","claim_expires_at":200}])
            )["error"],
            "claimed_by_other"
        );
        assert_eq!(
            claim(
                json!([{"status":"open","assignee":"claude","claimed_by":null,"claim_expires_at":null}])
            )["error"],
            "assigned_to_other"
        );
        assert_eq!(
            claim(
                json!([{"status":"done","assignee":null,"claimed_by":"dot","claim_expires_at":null}])
            )["error"],
            "invalid_state"
        );
        let ok = render(
            "task_claim",
            "dot",
            100,
            &[json!({"rows":[{"id":1,"claimed_by":"dot","claim_expires_at":1900}]})],
        );
        assert_eq!(ok["status"], "claimed");
        let full = render(
            "task_comment",
            "dot",
            1,
            &[
                json!({"rows":[]}),
                json!({"rows":[{"task_exists":1,"message_count":100}]}),
            ],
        );
        assert_eq!(full["error"], "message_limit");
        let list = render(
            "tasks_list",
            "dot",
            1,
            &[json!({"rows":[{"id":1,"links":"[\"https://x.example\"]","status":"open"}]})],
        );
        assert_eq!(list["tasks"][0]["links"][0], "https://x.example");
        assert_eq!(
            render("task_create", "dot", 1, &[json!({"rows":[]})])["error"],
            "inbox_full"
        );
        assert_eq!(descriptors().len(), TOOLS.len());
        assert_eq!(canonical("task.claim"), Some("task_claim"));
        assert_eq!(canonical("task.delete"), None);
    }
}
