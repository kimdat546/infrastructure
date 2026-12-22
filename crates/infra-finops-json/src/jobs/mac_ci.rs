//! Compare an untrusted coordinator transcript; no transport, journal or authority.
use super::preflight::{CiReads, FRESH_SECONDS};
use serde::Deserialize;
use serde_json::{Value, json};

pub const MAX_CI_PACKET: usize = 128 * 1024;
const PROJECT: &str = "kimdat546/infrastructure";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Packet {
    schema: String,
    main_sha: String,
    started_unix: u64,
    reads: [Read; 5],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Read {
    path: String,
    status: u16,
    at_unix: u64,
    body: Value,
}

struct Transcript(std::array::IntoIter<Read, 5>);

impl CiReads for Transcript {
    fn read_ci(&mut self, path: &str) -> Result<Value, String> {
        self.0
            .next()
            .filter(|r| r.path == path && r.status == 200)
            .map(|r| r.body)
            .ok_or_else(|| "missing exact response".into())
    }
}

/// The Mac supplies its just-verified local tracking ref and clock, not packet fields.
pub fn compare_mac_ci(observed: &str, input: &[u8], now: u64) -> Option<Value> {
    if input.len() > MAX_CI_PACKET {
        return None;
    }
    let doc = crate::unique_keys::parse(input)?;
    // A derived struct can also deserialize from a positional sequence.
    // Enforce JSON object shapes before letting Serde decode the fields.
    let rows = doc.as_object()?.get("reads")?.as_array()?;
    for row in rows {
        row.as_object()?.get("body")?.as_object()?;
    }
    let p: Packet = serde_json::from_value(doc).ok()?;
    if p.schema != "infra.mac-main-ci.v1"
        || p.main_sha != observed
        || p.started_unix == 0
        || now.checked_sub(p.started_unix)? > FRESH_SECONDS
    {
        return None;
    }
    let mut last = p.started_unix;
    for r in &p.reads {
        if r.at_unix < last || r.at_unix > now {
            return None;
        }
        last = r.at_unix;
    }
    let mut capture = Transcript(p.reads.into_iter());
    if capture.main_head(PROJECT).ok()? != observed {
        return None;
    }
    let (id, attempt) = capture.ci_receipt(PROJECT, observed).ok()?;
    if capture.main_head(PROJECT).ok()? != observed || capture.0.next().is_some() {
        return None;
    }
    Some(json!({
        "status":"matched","source":"coordinator_supplied","main_sha":observed,
        "ci_run_id":id,"ci_run_attempt":attempt,"capture_started_unix":p.started_unix,
        "capture_ended_unix":last,"evaluated_unix":now,"execution_authorized":false
    }))
}
