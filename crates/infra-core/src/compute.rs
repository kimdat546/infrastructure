//! Pure compute guards. No mutation transport; evidence is simulation input only.
use crate::discovery::PROTECTED_NAMES;
use crate::{MicroUsd, Observation};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    Micro,
    Small,
    Medium,
    Large,
    Xl,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateBasis {
    FoundationRoundedHourly,
    LifecycleConsolePerSecond,
}
pub fn estimate(size: Size, seconds: u64, basis: RateBasis) -> Option<MicroUsd> {
    if !(1..=86400).contains(&seconds) {
        return None;
    }
    let i = match size {
        Size::Micro => 0,
        Size::Small => 1,
        Size::Medium => 2,
        Size::Large => 3,
        Size::Xl => 4,
    };
    let (rate, divisor) = match basis {
        RateBasis::FoundationRoundedHourly => {
            ([70000_u64, 140004, 280008, 560016, 1120000][i], 3600)
        }
        RateBasis::LifecycleConsolePerSecond => ([1944_u64, 3889, 7778, 15556, 31111][i], 100),
    };
    Some(MicroUsd::new(rate.checked_mul(seconds)?.div_ceil(divisor)))
}
pub fn valid_id(s: &str) -> bool {
    (1..=128).contains(&s.len())
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}
pub fn probe_name(s: &str) -> bool {
    s.strip_prefix("infra-probe-").is_some_and(|suffix| {
        suffix.len() == 16
            && suffix
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}
pub fn protected_name(s: &str) -> bool {
    PROTECTED_NAMES.iter().any(|p| s.eq_ignore_ascii_case(p))
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeoutAction {
    Delete,
    Stop,
    Unknown,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    SmokeEcho,
    Other,
}
pub struct Job<'a> {
    pub name: &'a str,
    pub size: Size,
    pub work_seconds: u64,
    pub ttl_seconds: u64,
    pub timeout: TimeoutAction,
    pub task: Task,
}
pub struct Credit {
    pub balance: Observation<MicroUsd>,
    pub expires_at_unix_seconds: Option<u64>,
    pub eligible: bool,
    pub currency_usd: bool,
}
#[derive(Default)]
pub struct Evidence {
    pub account_identity: bool,
    pub tariff: bool,
    pub ttl_delete: bool,
    pub no_paid_overage: bool,
    pub complete_inventory: bool,
    pub exclusive_lease: bool,
    pub durable_journal: bool,
    pub restricted_network: bool,
    pub approved_exact_job: bool,
    pub schema_verified: bool,
    pub active_jobs: Option<u32>,
    pub unresolved_jobs: Option<u32>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Block {
    Job,
    Estimate,
    Reserve,
    Credit,
    Account,
    Tariff,
    Ttl,
    Overage,
    Inventory,
    Lease,
    Journal,
    Network,
    Approval,
    Schema,
    Concurrency,
    TransportDisabled,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub ready_for_simulation: bool,
    pub live_allowed: bool,
    pub reserve: Option<MicroUsd>,
    pub blockers: Vec<Block>,
}
pub fn allowed_job(job: &Job<'_>) -> bool {
    probe_name(job.name)
        && !protected_name(job.name)
        && job.size == Size::Micro
        && job.work_seconds == 300
        && job.ttl_seconds == 3600
        && job.timeout == TimeoutAction::Delete
        && job.task == Task::SmokeEcho
}
pub fn preflight(job: &Job<'_>, credit: &Credit, e: &Evidence, now: u64) -> Plan {
    let mut blockers = Vec::new();
    if !allowed_job(job) {
        blockers.push(Block::Job);
    }
    let reserve = estimate(
        job.size,
        job.ttl_seconds,
        RateBasis::LifecycleConsolePerSecond,
    );
    if reserve.is_none() {
        blockers.push(Block::Estimate);
    }
    if reserve.is_none_or(|r| r.value() > 70000) {
        blockers.push(Block::Reserve);
    }
    let fresh_credit = match credit.balance {
        Observation::Observed {
            value,
            observed_at_unix_seconds,
        } => {
            now.checked_sub(observed_at_unix_seconds)
                .is_some_and(|age| age <= 3600)
                && value.value() >= 1_000_000
                && reserve.is_some_and(|r| value >= r)
        }
        Observation::Unknown => false,
    };
    if !fresh_credit
        || !credit.currency_usd
        || !credit.eligible
        || !now
            .checked_add(86400)
            .zip(credit.expires_at_unix_seconds)
            .is_some_and(|(min, expiry)| expiry > min)
    {
        blockers.push(Block::Credit);
    }
    for (ok, b) in [
        (e.account_identity, Block::Account),
        (e.tariff, Block::Tariff),
        (e.ttl_delete, Block::Ttl),
        (e.no_paid_overage, Block::Overage),
        (e.complete_inventory, Block::Inventory),
        (e.exclusive_lease, Block::Lease),
        (e.durable_journal, Block::Journal),
        (e.restricted_network, Block::Network),
        (e.approved_exact_job, Block::Approval),
        (e.schema_verified, Block::Schema),
    ] {
        if !ok {
            blockers.push(b);
        }
    }
    if e.active_jobs != Some(0) || e.unresolved_jobs != Some(0) {
        blockers.push(Block::Concurrency);
    }
    let ready_for_simulation = blockers.is_empty();
    blockers.push(Block::TransportDisabled);
    Plan {
        ready_for_simulation,
        live_allowed: false,
        reserve,
        blockers,
    }
}
pub struct Resource<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub account: &'a str,
}
pub struct Receipt<'a> {
    pub resource: Resource<'a>,
    pub bound_to_request: bool,
    pub baseline_ids: &'a [&'a str],
    pub baseline_names: &'a [&'a str],
}
pub fn owned(receipt: &Receipt<'_>, row: &Resource<'_>) -> bool {
    let r = &receipt.resource;
    receipt.bound_to_request
        && valid_id(r.id)
        && valid_id(r.account)
        && probe_name(r.name)
        && !protected_name(row.name)
        && r.id == row.id
        && r.account == row.account
        && r.name == row.name
        && !receipt.baseline_ids.contains(&row.id)
        && !receipt.baseline_names.contains(&row.name)
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanupAction {
    ReconcileIdentity,
    ReconcileNoRetry,
    VerifiedAbsent,
    StoppedNotDeleted,
    ManualCleanup,
    Observe,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceState {
    Absent,
    Stopped,
    Other,
}
pub fn assess_cleanup(
    owned_id: &str,
    observed_id: &str,
    create_uncertain: bool,
    state: ResourceState,
    ttl_verified: bool,
    deadline_passed: bool,
    confirmed_absent: bool,
) -> CleanupAction {
    if owned_id.is_empty() || owned_id != observed_id {
        CleanupAction::ReconcileIdentity
    } else if create_uncertain {
        CleanupAction::ReconcileNoRetry
    } else if confirmed_absent && state == ResourceState::Absent {
        CleanupAction::VerifiedAbsent
    } else if state == ResourceState::Stopped {
        CleanupAction::StoppedNotDeleted
    } else if !ttl_verified || deadline_passed {
        CleanupAction::ManualCleanup
    } else {
        CleanupAction::Observe
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_js_rate_vectors_both_bases() {
        let sizes = [
            Size::Micro,
            Size::Small,
            Size::Medium,
            Size::Large,
            Size::Xl,
        ];
        let seconds = [1, 300, 3600, 86400];
        let newer = [
            [20, 5832, 69984, 1679616],
            [39, 11667, 140004, 3360096],
            [78, 23334, 280008, 6720192],
            [156, 46668, 560016, 13440384],
            [312, 93333, 1119996, 26879904],
        ];
        let older = [
            [20, 5834, 70000, 1680000],
            [39, 11667, 140004, 3360096],
            [78, 23334, 280008, 6720192],
            [156, 46668, 560016, 13440384],
            [312, 93334, 1120000, 26880000],
        ];
        for (i, size) in sizes.into_iter().enumerate() {
            for (j, secs) in seconds.into_iter().enumerate() {
                assert_eq!(
                    estimate(size, secs, RateBasis::LifecycleConsolePerSecond),
                    Some(MicroUsd::new(newer[i][j]))
                );
                assert_eq!(
                    estimate(size, secs, RateBasis::FoundationRoundedHourly),
                    Some(MicroUsd::new(older[i][j]))
                );
            }
        }
        assert!(estimate(Size::Micro, 0, RateBasis::LifecycleConsolePerSecond).is_none());
    }
    #[test]
    fn verified_simulation_never_enables_live() {
        let job = Job {
            name: "infra-probe-0123456789abcdef",
            size: Size::Micro,
            work_seconds: 300,
            ttl_seconds: 3600,
            timeout: TimeoutAction::Delete,
            task: Task::SmokeEcho,
        };
        let c = Credit {
            balance: Observation::Observed {
                value: MicroUsd::new(185350000),
                observed_at_unix_seconds: 100,
            },
            expires_at_unix_seconds: Some(200000),
            eligible: true,
            currency_usd: true,
        };
        let mut e = Evidence {
            account_identity: true,
            tariff: true,
            ttl_delete: true,
            no_paid_overage: true,
            complete_inventory: true,
            exclusive_lease: true,
            durable_journal: true,
            restricted_network: true,
            approved_exact_job: true,
            schema_verified: true,
            active_jobs: Some(0),
            unresolved_jobs: Some(0),
        };
        let p = preflight(&job, &c, &e, 100);
        assert!(p.ready_for_simulation);
        assert!(!p.live_allowed);
        assert_eq!(p.blockers, vec![Block::TransportDisabled]);
        assert!(
            preflight(&job, &c, &e, 3701)
                .blockers
                .contains(&Block::Credit)
        );
        e.no_paid_overage = false;
        assert!(!preflight(&job, &c, &e, 100).ready_for_simulation);
        assert!(!preflight(&job, &c, &Evidence::default(), 100).ready_for_simulation);
    }
    #[test]
    fn ownership_requires_receipt_and_baseline_exclusion() {
        let row = Resource {
            id: "new-1",
            name: "infra-probe-0123456789abcdef",
            account: "mock-account",
        };
        let mut r = Receipt {
            resource: Resource {
                id: row.id,
                name: row.name,
                account: row.account,
            },
            bound_to_request: true,
            baseline_ids: &["old-1"],
            baseline_names: &["web-box"],
        };
        assert!(owned(&r, &row));
        assert!(!owned(
            &r,
            &Resource {
                id: row.id,
                name: "web-box",
                account: row.account
            }
        ));
        r.baseline_ids = &["new-1"];
        assert!(!owned(&r, &row));
        assert!(protected_name("MONO-RESET-LOG"));
    }
    #[test]
    fn uncertain_and_stopped_are_not_closed() {
        assert_eq!(
            assess_cleanup("id", "id", true, ResourceState::Absent, true, false, true),
            CleanupAction::ReconcileNoRetry
        );
        assert_eq!(
            assess_cleanup(
                "id",
                "id",
                false,
                ResourceState::Stopped,
                true,
                false,
                false
            ),
            CleanupAction::StoppedNotDeleted
        );
        assert_eq!(
            assess_cleanup("id", "id", false, ResourceState::Absent, true, false, true),
            CleanupAction::VerifiedAbsent
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoundationBlock {
    Policy,
    Size,
    Work,
    Ttl,
    Estimate,
    Reserve,
    Credit,
    Disabled,
}
pub struct FoundationCredit {
    pub balance: MicroUsd,
    pub observed_ms: u64,
    pub expires_ms: u64,
    pub eligible: bool,
    pub currency_usd: bool,
}
pub struct FoundationInput {
    pub size: Option<Size>,
    pub work_minutes: Option<u64>,
    pub ttl_minutes: Option<u64>,
    pub now_ms: Option<u64>,
    pub credit: Option<FoundationCredit>,
    pub policy_disabled: bool,
}
pub struct FoundationPlan {
    pub estimate: Option<MicroUsd>,
    pub blockers: Vec<FoundationBlock>,
}
impl FoundationPlan {
    pub const fn launch_allowed(&self) -> bool {
        false
    }
}
pub fn foundation_plan(i: &FoundationInput) -> FoundationPlan {
    use FoundationBlock::*;
    let mut blockers = Vec::new();
    if !i.policy_disabled {
        blockers.push(Policy);
    }
    if !matches!(
        i.size,
        Some(
            crate::compute::Size::Micro
                | crate::compute::Size::Small
                | crate::compute::Size::Medium
        )
    ) {
        blockers.push(Size);
    }
    if !i.work_minutes.is_some_and(|n| (1..=30).contains(&n)) {
        blockers.push(Work);
    }
    if i.ttl_minutes != Some(60)
        || i.work_minutes
            .zip(i.ttl_minutes)
            .is_some_and(|(w, t)| w >= t)
    {
        blockers.push(Ttl);
    }
    let estimate = i
        .size
        .zip(i.ttl_minutes.and_then(|t| t.checked_mul(60)))
        .and_then(|(size, secs)| estimate(size, secs, RateBasis::FoundationRoundedHourly));
    if estimate.is_none() {
        blockers.push(Estimate);
    }
    if estimate.is_none_or(|x| x.value() > 500_000) {
        blockers.push(Reserve);
    }
    let credit_valid =
        i.credit
            .as_ref()
            .zip(i.now_ms)
            .zip(estimate)
            .is_some_and(|((c, now), cost)| {
                c.eligible
                    && c.currency_usd
                    && c.balance >= cost
                    && now
                        .checked_sub(c.observed_ms)
                        .is_some_and(|age| age <= 3_600_000)
                    && i.ttl_minutes
                        .and_then(|t| t.checked_mul(60_000))
                        .and_then(|t| now.checked_add(t))
                        .is_some_and(|end| c.expires_ms > end)
            });
    if !credit_valid {
        blockers.push(Credit);
    }
    blockers.push(Disabled);
    FoundationPlan { estimate, blockers }
}
