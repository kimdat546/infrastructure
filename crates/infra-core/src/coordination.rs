//! R5 pure fencing model; no durable store, external dispatch or clock access.
use crate::MicroUsd;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Reserved,
    CreatePending,
    Owned,
    ExecPending,
    CleanupPending,
    Reconcile,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Intent,
    Receipt,
    Uncertain,
    Exec,
    Cleanup,
    Close { absence_verified: bool },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reject {
    AcquireBlocked,
    InvalidTime,
    StaleFence,
    ExpiredManualReconcile,
    InvalidTransition,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fence {
    epoch: u64,
    holder: String,
    job: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Coordinator {
    epoch: u64,
    phase: Phase,
    fence: Option<Fence>,
    expires_at_ms: Option<u64>,
    reserve: MicroUsd,
}
fn valid(s: &str) -> bool {
    (1..=80).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}
impl Default for Coordinator {
    fn default() -> Self {
        Self {
            epoch: 0,
            phase: Phase::Idle,
            fence: None,
            expires_at_ms: None,
            reserve: MicroUsd::new(0),
        }
    }
}
impl Coordinator {
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn epoch(&self) -> u64 {
        self.epoch
    }
    pub fn reserved(&self) -> MicroUsd {
        self.reserve
    }
    pub fn blocks_new_jobs(&self) -> bool {
        self.phase != Phase::Idle
    }
    pub fn expired(&self, now_ms: u64) -> bool {
        self.expires_at_ms.is_some_and(|t| now_ms >= t)
    }
    pub fn acquire(
        &mut self,
        holder: &str,
        job: &str,
        reserve: MicroUsd,
        evidence_verified: bool,
        now_ms: u64,
    ) -> Result<Fence, Reject> {
        if self.blocks_new_jobs()
            || self.fence.is_some()
            || !valid(holder)
            || !valid(job)
            || !evidence_verified
            || reserve.value() != 69984
        {
            return Err(Reject::AcquireBlocked);
        }
        let expiry = now_ms
            .checked_add(300_000)
            .filter(|n| *n <= 9_007_199_254_740_991)
            .ok_or(Reject::InvalidTime)?;
        let epoch = self
            .epoch
            .checked_add(1)
            .filter(|n| *n <= 9007199254740991)
            .ok_or(Reject::AcquireBlocked)?;
        let fence = Fence {
            epoch,
            holder: holder.into(),
            job: job.into(),
        };
        self.epoch = epoch;
        self.phase = Phase::Reserved;
        self.fence = Some(fence.clone());
        self.expires_at_ms = Some(expiry);
        self.reserve = reserve;
        Ok(fence)
    }
    pub fn transition(&mut self, fence: &Fence, event: Event, now_ms: u64) -> Result<(), Reject> {
        if self.phase == Phase::Idle || self.fence.as_ref() != Some(fence) {
            return Err(Reject::StaleFence);
        }
        if self.expired(now_ms) {
            return Err(Reject::ExpiredManualReconcile);
        }
        let next = match (self.phase, event) {
            (Phase::Reserved, Event::Intent) => Phase::CreatePending,
            (Phase::CreatePending, Event::Receipt) => Phase::Owned,
            (
                Phase::CreatePending | Phase::ExecPending | Phase::CleanupPending,
                Event::Uncertain,
            ) => Phase::Reconcile,
            (Phase::Owned, Event::Exec) => Phase::ExecPending,
            (Phase::Owned | Phase::ExecPending, Event::Cleanup) => Phase::CleanupPending,
            (
                Phase::CleanupPending,
                Event::Close {
                    absence_verified: true,
                },
            ) => {
                self.phase = Phase::Idle;
                self.fence = None;
                self.expires_at_ms = None;
                self.reserve = MicroUsd::new(0);
                return Ok(());
            }
            _ => return Err(Reject::InvalidTransition),
        };
        self.phase = next;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn reserve() -> MicroUsd {
        MicroUsd::new(69984)
    }
    #[test]
    fn unsafe_time_and_unverified_acquisition_fail_closed() {
        let mut c = Coordinator::default();
        assert!(c.acquire("a", "job", reserve(), false, 0).is_err());
        assert_eq!(
            c.acquire("a", "job", reserve(), true, 9_007_199_254_740_991),
            Err(Reject::InvalidTime)
        );
        assert!(!c.blocks_new_jobs());
        assert_eq!(c.epoch(), 0);
    }
    #[test]
    fn stale_fence_rejected_after_close() {
        let mut c = Coordinator::default();
        let f = c.acquire("a", "job1", reserve(), true, 0).unwrap();
        assert!(c.acquire("b", "job2", reserve(), true, 1).is_err());
        c.transition(&f, Event::Intent, 1).unwrap();
        c.transition(&f, Event::Receipt, 2).unwrap();
        c.transition(&f, Event::Cleanup, 3).unwrap();
        assert!(
            c.transition(
                &f,
                Event::Close {
                    absence_verified: false
                },
                4
            )
            .is_err()
        );
        c.transition(
            &f,
            Event::Close {
                absence_verified: true,
            },
            4,
        )
        .unwrap();
        let f2 = c.acquire("b", "job2", reserve(), true, 5).unwrap();
        assert_eq!(c.epoch(), 2);
        assert_ne!(f, f2);
        assert_eq!(c.transition(&f, Event::Intent, 6), Err(Reject::StaleFence));
    }
    #[test]
    fn expiration_never_releases_credit_or_lock() {
        let mut c = Coordinator::default();
        let f = c.acquire("a", "job", reserve(), true, 0).unwrap();
        assert_eq!(
            c.transition(&f, Event::Intent, 300000),
            Err(Reject::ExpiredManualReconcile)
        );
        assert!(c.blocks_new_jobs());
        assert_eq!(c.reserved(), reserve());
        assert!(c.acquire("b", "job2", reserve(), true, 300001).is_err());
    }
    #[test]
    fn uncertain_creation_never_retries() {
        let mut c = Coordinator::default();
        let f = c.acquire("a", "job", reserve(), true, 0).unwrap();
        c.transition(&f, Event::Intent, 1).unwrap();
        c.transition(&f, Event::Uncertain, 2).unwrap();
        assert_eq!(c.phase(), Phase::Reconcile);
        assert!(c.transition(&f, Event::Intent, 3).is_err());
        assert!(
            c.transition(
                &f,
                Event::Close {
                    absence_verified: true
                },
                3
            )
            .is_err()
        );
        assert!(c.blocks_new_jobs());
    }
}
