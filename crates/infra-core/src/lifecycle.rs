//! Pure journal transition and request-intent model, no filesystem or HTTP.
//! The caller must persist intent atomically before dispatch in a future adapter.
//! Evidence fields here are mock inputs, not independently authenticated proof.
use crate::compute::{Job, allowed_job, probe_name, protected_name, valid_id};
use std::collections::BTreeSet;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    CreatePending,
    Owned,
    ExecPending,
    CleanupPending,
    Reconcile,
    Closed,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reject {
    Baseline,
    Receipt,
    Ownership,
    Ttl,
    State,
    Absence,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Create,
    Inspect,
    Exec,
    Remove,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub account: String,
    pub running: bool,
    pub delete_on_timeout: bool,
    pub deadline_ms: Option<u64>,
}
pub struct Inventory<'a> {
    pub account: &'a str,
    pub complete: bool,
    pub rows: &'a [Row],
}
fn valid_inventory(i: &Inventory<'_>) -> bool {
    if !i.complete || !valid_id(i.account) || i.rows.len() > 1000 {
        return false;
    }
    let mut ids = BTreeSet::new();
    i.rows.iter().all(|r| {
        valid_id(&r.id)
            && r.account == i.account
            && r.name.len() <= 128
            && ids.insert(r.id.as_str())
    })
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Journal {
    phase: Phase,
    name: String,
    account: String,
    request_key: String,
    baseline_ids: BTreeSet<String>,
    baseline_names: BTreeSet<String>,
    resource_id: Option<String>,
    receipt_bound: bool,
    ttl: Option<(u64, u64)>,
}
/// Version-independent state for a reviewed persistence codec.
/// Restoring a snapshot is never evidence that a provider action is authorized.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub phase: Phase,
    pub name: String,
    pub account: String,
    pub request_key: String,
    pub baseline_ids: Vec<String>,
    pub baseline_names: Vec<String>,
    pub resource_id: Option<String>,
    pub receipt_bound: bool,
    pub ttl: Option<(u64, u64)>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Intent {
    pub method: &'static str,
    pub path: String,
}
impl Intent {
    pub const fn live_allowed(&self) -> bool {
        false
    }
    pub const fn wire_body(&self) -> Option<&'static str> {
        None
    }
}
#[derive(Debug, PartialEq, Eq)]
pub struct CreatePlan {
    pub name: String,
    pub kit: &'static str,
    pub size: &'static str,
    pub ttl_seconds: u64,
    pub on_timeout: &'static str,
    pub network: &'static str,
}
impl CreatePlan {
    pub const fn live_allowed(&self) -> bool {
        false
    }
    pub const fn wire_body(&self) -> Option<&'static str> {
        None
    }
}
pub fn create_plan(job: &Job<'_>) -> Result<CreatePlan, Reject> {
    if !allowed_job(job) {
        return Err(Reject::State);
    }
    Ok(CreatePlan {
        name: job.name.into(),
        kit: "shell",
        size: "micro",
        ttl_seconds: 3600,
        on_timeout: "delete",
        network: "deny_all",
    })
}
#[derive(Debug, PartialEq, Eq)]
pub struct ExecPlan {
    pub argv: [&'static str; 2],
    pub timeout_seconds: u64,
}
impl ExecPlan {
    pub const fn live_allowed(&self) -> bool {
        false
    }
    pub const fn wire_body(&self) -> Option<&'static str> {
        None
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrphanReason {
    OwnedIdStillVisible,
    UnresolvedJournal,
    UnownedPrefixManualReview,
}
#[derive(Debug, PartialEq, Eq)]
pub struct OrphanCandidate {
    pub name: String,
    pub reason: OrphanReason,
}
#[derive(Debug, PartialEq, Eq)]
pub struct OrphanReport {
    pub complete: bool,
    pub candidates: Vec<OrphanCandidate>,
}
impl OrphanReport {
    pub fn blocks_new_jobs(&self) -> bool {
        !self.complete || !self.candidates.is_empty()
    }
    pub const fn automatic_deletion(&self) -> bool {
        false
    }
}
pub fn detect_orphans(jobs: &[Journal], inventory: &Inventory<'_>) -> OrphanReport {
    if !valid_inventory(inventory) || jobs.len() > 1000 {
        return OrphanReport {
            complete: false,
            candidates: vec![],
        };
    }
    let mut candidates = Vec::new();
    for j in jobs
        .iter()
        .filter(|j| j.account == inventory.account && j.blocks_new_jobs())
    {
        let visible = inventory.rows.iter().any(|r| j.owns(r));
        candidates.push(OrphanCandidate {
            name: j.name.clone(),
            reason: if visible {
                OrphanReason::OwnedIdStillVisible
            } else {
                OrphanReason::UnresolvedJournal
            },
        });
    }
    for row in inventory.rows {
        if probe_name(&row.name) && !jobs.iter().any(|j| j.blocks_new_jobs() && j.owns(row)) {
            candidates.push(OrphanCandidate {
                name: row.name.clone(),
                reason: OrphanReason::UnownedPrefixManualReview,
            });
        }
    }
    OrphanReport {
        complete: true,
        candidates,
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recovery {
    Closed,
    InventoryUnverified,
    ManualNoRetry,
    VerifyAbsence,
    ReviewOwnedCleanup,
    IdentityMismatch,
}
impl Journal {
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            phase: self.phase,
            name: self.name.clone(),
            account: self.account.clone(),
            request_key: self.request_key.clone(),
            baseline_ids: self.baseline_ids.iter().cloned().collect(),
            baseline_names: self.baseline_names.iter().cloned().collect(),
            resource_id: self.resource_id.clone(),
            receipt_bound: self.receipt_bound,
            ttl: self.ttl,
        }
    }
    pub fn restore(s: Snapshot) -> Result<Self, Reject> {
        const MAX_SAFE: u64 = 9_007_199_254_740_991;
        if !probe_name(&s.name)
            || protected_name(&s.name)
            || !valid_id(&s.account)
            || !valid_id(&s.request_key)
            || s.baseline_ids.len() > 1000
            || s.baseline_names.len() > s.baseline_ids.len()
            || s.baseline_ids.iter().any(|id| !valid_id(id))
            || s.baseline_names
                .iter()
                .any(|n| n.len() > 128 || n == &s.name)
            || s.resource_id.as_ref().is_some_and(|id| !valid_id(id))
        {
            return Err(Reject::Baseline);
        }
        let ids: BTreeSet<_> = s.baseline_ids.iter().cloned().collect();
        let names: BTreeSet<_> = s.baseline_names.iter().cloned().collect();
        if ids.len() != s.baseline_ids.len() || names.len() != s.baseline_names.len() {
            return Err(Reject::Baseline);
        }
        if s.receipt_bound && s.resource_id.as_ref().is_none_or(|id| ids.contains(id)) {
            return Err(Reject::Ownership);
        }
        if let Some((observed, deadline)) = s.ttl {
            if !s.receipt_bound
                || deadline > MAX_SAFE
                || !deadline
                    .checked_sub(observed)
                    .is_some_and(|delta| (1..=3_600_000).contains(&delta))
            {
                return Err(Reject::Ttl);
            }
        }
        let valid_phase = match s.phase {
            Phase::CreatePending => s.resource_id.is_none() && !s.receipt_bound && s.ttl.is_none(),
            Phase::Owned | Phase::ExecPending => s.receipt_bound && s.ttl.is_some(),
            Phase::CleanupPending | Phase::Closed => s.receipt_bound,
            Phase::Reconcile => true,
        };
        if !valid_phase {
            return Err(Reject::State);
        }
        Ok(Self {
            phase: s.phase,
            name: s.name,
            account: s.account,
            request_key: s.request_key,
            baseline_ids: ids,
            baseline_names: names,
            resource_id: s.resource_id,
            receipt_bound: s.receipt_bound,
            ttl: s.ttl,
        })
    }
    pub fn start(name: &str, request_key: &str, i: &Inventory<'_>) -> Result<Self, Reject> {
        if !probe_name(name)
            || protected_name(name)
            || !valid_id(request_key)
            || !valid_inventory(i)
            || i.rows.iter().any(|r| r.name == name)
        {
            return Err(Reject::Baseline);
        }
        Ok(Self {
            phase: Phase::CreatePending,
            name: name.into(),
            account: i.account.into(),
            request_key: request_key.into(),
            baseline_ids: i.rows.iter().map(|r| r.id.clone()).collect(),
            baseline_names: i.rows.iter().map(|r| r.name.clone()).collect(),
            resource_id: None,
            receipt_bound: false,
            ttl: None,
        })
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn resource_id(&self) -> Option<&str> {
        self.resource_id.as_deref()
    }
    pub fn blocks_new_jobs(&self) -> bool {
        self.phase != Phase::Closed
    }
    pub fn receipt(
        &mut self,
        key: &str,
        row: &Row,
        ttl_verified: bool,
        observed_ms: u64,
    ) -> Result<(), Reject> {
        if self.phase != Phase::CreatePending
            || key != self.request_key
            || row.account != self.account
            || !valid_id(&row.id)
        {
            return Err(Reject::Receipt);
        }
        self.resource_id = Some(row.id.clone());
        self.receipt_bound = row.name == self.name
            && !protected_name(&row.name)
            && !self.baseline_ids.contains(&row.id)
            && !self.baseline_names.contains(&row.name);
        self.ttl = row
            .deadline_ms
            .filter(|deadline| {
                self.receipt_bound
                    && ttl_verified
                    && row.running
                    && row.delete_on_timeout
                    && deadline
                        .checked_sub(observed_ms)
                        .is_some_and(|delta| delta > 0 && delta <= 3_600_000)
            })
            .map(|deadline| (observed_ms, deadline));
        self.phase = if self.ttl.is_some() {
            Phase::Owned
        } else {
            Phase::Reconcile
        };
        Ok(())
    }
    pub fn owns(&self, row: &Row) -> bool {
        self.receipt_bound
            && self.resource_id.as_deref() == Some(row.id.as_str())
            && valid_id(&row.id)
            && row.account == self.account
            && row.name == self.name
            && !protected_name(&row.name)
            && !self.baseline_ids.contains(&row.id)
            && !self.baseline_names.contains(&row.name)
    }
    pub fn exec(&mut self, row: &Row, now_ms: u64) -> Result<(), Reject> {
        if self.phase != Phase::Owned || !self.owns(row) {
            return Err(Reject::Ownership);
        }
        let (observed, deadline) = self.ttl.ok_or(Reject::Ttl)?;
        if !row.running
            || !row.delete_on_timeout
            || row.deadline_ms != Some(deadline)
            || !now_ms
                .checked_sub(observed)
                .is_some_and(|age| age < 300_000)
            || !deadline
                .checked_sub(now_ms)
                .is_some_and(|remaining| remaining >= 300_000)
        {
            return Err(Reject::Ttl);
        }
        self.phase = Phase::ExecPending;
        Ok(())
    }
    /// Semantic preview after exec intent was persisted. Never a wire request.
    pub fn exec_plan(&self, row: &Row, now_ms: u64) -> Result<ExecPlan, Reject> {
        self.intent(Operation::Exec, Some(row))?;
        let (observed, deadline) = self.ttl.ok_or(Reject::Ttl)?;
        let work_end = observed
            .checked_add(300_000)
            .ok_or(Reject::Ttl)?
            .min(deadline);
        if now_ms < observed || deadline.checked_sub(now_ms).is_none_or(|n| n < 300_000) {
            return Err(Reject::Ttl);
        }
        let timeout_seconds = work_end.checked_sub(now_ms).ok_or(Reject::Ttl)? / 1000;
        if timeout_seconds == 0 {
            return Err(Reject::Ttl);
        }
        Ok(ExecPlan {
            argv: ["echo", "infra-smoke-ok"],
            timeout_seconds: timeout_seconds.min(300),
        })
    }
    pub fn cleanup(&mut self) -> Result<(), Reject> {
        if !self.receipt_bound
            || !matches!(
                self.phase,
                Phase::Owned | Phase::ExecPending | Phase::Reconcile
            )
        {
            return Err(Reject::Ownership);
        }
        self.phase = Phase::CleanupPending;
        Ok(())
    }
    pub fn uncertain(&mut self) -> Result<(), Reject> {
        if !matches!(
            self.phase,
            Phase::CreatePending | Phase::ExecPending | Phase::CleanupPending
        ) {
            return Err(Reject::State);
        }
        self.phase = Phase::Reconcile;
        Ok(())
    }
    pub fn close(&mut self, i: &Inventory<'_>) -> Result<(), Reject> {
        let id = self.resource_id.as_deref().ok_or(Reject::Absence)?;
        if !matches!(self.phase, Phase::CleanupPending | Phase::Reconcile)
            || !self.receipt_bound
            || i.account != self.account
            || !valid_inventory(i)
            || i.rows.iter().any(|r| r.id == id || r.name == self.name)
        {
            return Err(Reject::Absence);
        }
        self.phase = Phase::Closed;
        Ok(())
    }
    pub fn intent(&self, operation: Operation, row: Option<&Row>) -> Result<Intent, Reject> {
        if operation == Operation::Create {
            if self.phase != Phase::CreatePending {
                return Err(Reject::State);
            }
            return Ok(Intent {
                method: "POST",
                path: "/v0/sandboxes".into(),
            });
        }
        let row = row.filter(|r| self.owns(r)).ok_or(Reject::Ownership)?;
        let (method, suffix) = match operation {
            Operation::Inspect => ("GET", ""),
            Operation::Exec
                if self.phase == Phase::ExecPending
                    && row.running
                    && row.delete_on_timeout
                    && self
                        .ttl
                        .is_some_and(|(_, deadline)| row.deadline_ms == Some(deadline)) =>
            {
                ("POST", "/exec")
            }
            Operation::Remove if matches!(self.phase, Phase::CleanupPending | Phase::Reconcile) => {
                ("DELETE", "")
            }
            _ => return Err(Reject::State),
        };
        Ok(Intent {
            method,
            path: format!("/v0/sandboxes/{}{suffix}", row.id),
        })
    }
    pub fn recover(&self, i: &Inventory<'_>) -> Recovery {
        if self.phase == Phase::Closed {
            return Recovery::Closed;
        }
        if i.account != self.account || !valid_inventory(i) {
            return Recovery::InventoryUnverified;
        }
        if !self.receipt_bound {
            return Recovery::ManualNoRetry;
        }
        match i
            .rows
            .iter()
            .find(|r| Some(r.id.as_str()) == self.resource_id.as_deref())
        {
            None => Recovery::VerifyAbsence,
            Some(row) if self.owns(row) => Recovery::ReviewOwnedCleanup,
            Some(_) => Recovery::IdentityMismatch,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const NAME: &str = "infra-probe-0123456789abcdef";
    fn row(id: &str, name: &str) -> Row {
        Row {
            id: id.into(),
            name: name.into(),
            account: "account".into(),
            running: true,
            delete_on_timeout: true,
            deadline_ms: Some(3_600_001),
        }
    }
    fn inv(rows: &[Row]) -> Inventory<'_> {
        Inventory {
            account: "account",
            complete: true,
            rows,
        }
    }
    #[test]
    fn orphan_detection_and_fixed_exec_preview_never_authorize() {
        let old = row("old", "web-box");
        assert!(!detect_orphans(&[], &inv(std::slice::from_ref(&old))).blocks_new_jobs());
        let unknown = row("unknown", NAME);
        let report = detect_orphans(&[], &inv(std::slice::from_ref(&unknown)));
        assert_eq!(
            report.candidates[0].reason,
            OrphanReason::UnownedPrefixManualReview
        );
        assert!(report.blocks_new_jobs());
        assert!(!report.automatic_deletion());
        let mut j = Journal::start(NAME, "key1", &inv(&[old])).unwrap();
        let r = row("new", NAME);
        j.receipt("key1", &r, true, 1).unwrap();
        let report = detect_orphans(std::slice::from_ref(&j), &inv(std::slice::from_ref(&r)));
        assert_eq!(
            report.candidates[0].reason,
            OrphanReason::OwnedIdStillVisible
        );
        assert!(report.blocks_new_jobs());
        assert!(
            detect_orphans(
                &[],
                &Inventory {
                    account: "account",
                    complete: false,
                    rows: &[]
                }
            )
            .blocks_new_jobs()
        );
        assert!(j.exec_plan(&r, 1).is_err());
        j.exec(&r, 1).unwrap();
        let plan = j.exec_plan(&r, 1).unwrap();
        assert_eq!(plan.argv, ["echo", "infra-smoke-ok"]);
        assert_eq!(plan.timeout_seconds, 300);
        assert!(!plan.live_allowed());
        assert_eq!(plan.wire_body(), None);
        assert!(j.exec_plan(&r, 300_001).is_err());
    }
    #[test]
    fn restored_state_rejects_invalid_ownership_and_ttl() {
        let mut j = Journal::start(NAME, "key1", &inv(&[row("old", "web-box")])).unwrap();
        assert_eq!(Journal::restore(j.snapshot()), Ok(j.clone()));
        let r = row("new", NAME);
        j.receipt("key1", &r, true, 1).unwrap();
        assert_eq!(Journal::restore(j.snapshot()), Ok(j.clone()));
        for change in 0..5 {
            let mut s = j.snapshot();
            match change {
                0 => s.resource_id = Some("old".into()),
                1 => s.ttl = Some((1, 3_600_002)),
                2 => s.receipt_bound = false,
                3 => s.baseline_ids.push("old".into()),
                _ => s.phase = Phase::CreatePending,
            }
            assert!(Journal::restore(s).is_err());
        }
        j.cleanup().unwrap();
        j.close(&inv(&[])).unwrap();
        assert_eq!(Journal::restore(j.snapshot()), Ok(j));
    }
    #[test]
    fn fixed_intents_and_verified_absence() {
        let mut j = Journal::start(NAME, "key1", &inv(&[row("old", "web-box")])).unwrap();
        let create = j.intent(Operation::Create, None).unwrap();
        assert!(!create.live_allowed());
        assert_eq!(create.wire_body(), None);
        let r = row("new", NAME);
        j.receipt("key1", &r, true, 1).unwrap();
        j.exec(&r, 2).unwrap();
        assert_eq!(
            j.intent(Operation::Exec, Some(&r)).unwrap().path,
            "/v0/sandboxes/new/exec"
        );
        j.cleanup().unwrap();
        assert_eq!(
            j.intent(Operation::Remove, Some(&r)).unwrap().method,
            "DELETE"
        );
        assert!(j.close(&inv(&[r])).is_err());
        j.close(&inv(&[])).unwrap();
        assert!(!j.blocks_new_jobs());
    }
    #[test]
    fn uncertain_creation_never_retries_or_adopts() {
        let mut j = Journal::start(NAME, "key1", &inv(&[])).unwrap();
        j.uncertain().unwrap();
        assert!(j.intent(Operation::Create, None).is_err());
        assert!(j.cleanup().is_err());
        assert_eq!(
            j.recover(&inv(&[row("unknown", NAME)])),
            Recovery::ManualNoRetry
        );
    }
    #[test]
    fn bad_ttl_preserves_receipt_but_disallows_exec() {
        let mut j = Journal::start(NAME, "key1", &inv(&[])).unwrap();
        let mut r = row("new", NAME);
        r.delete_on_timeout = false;
        j.receipt("key1", &r, false, 1).unwrap();
        assert_eq!(j.resource_id(), Some("new"));
        assert_eq!(j.phase(), Phase::Reconcile);
        assert!(j.exec(&r, 2).is_err());
        assert!(j.cleanup().is_ok());
    }
    #[test]
    fn existing_id_and_protected_name_cannot_be_owned() {
        let mut j = Journal::start(NAME, "key1", &inv(&[row("old", "web-box")])).unwrap();
        let r = row("old", NAME);
        j.receipt("key1", &r, true, 1).unwrap();
        assert_eq!(j.resource_id(), Some("old"));
        assert!(!j.owns(&r));
        assert!(j.cleanup().is_err());
        assert!(Journal::start("web-box", "key1", &inv(&[])).is_err());
    }
    #[test]
    fn expiry_and_incomplete_inventory_fail_closed() {
        let mut j = Journal::start(NAME, "key1", &inv(&[])).unwrap();
        let r = row("new", NAME);
        j.receipt("key1", &r, true, 1).unwrap();
        assert!(j.exec(&r, 300_001).is_err());
        j.cleanup().unwrap();
        assert!(
            j.close(&Inventory {
                account: "account",
                complete: false,
                rows: &[]
            })
            .is_err()
        );
        assert_eq!(j.recover(&inv(&[])), Recovery::VerifyAbsence);
        assert!(j.blocks_new_jobs());
    }
}
