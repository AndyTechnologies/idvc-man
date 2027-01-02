//! Safety policies: consent gates, risk classification, exclusive device lock.

use iphone_domain::consent::ConsentGrant;
use iphone_domain::{DeviceId, OperationRisk, consent::ApprovalToken};
use time::OffsetDateTime;
use uuid::Uuid;

pub trait ConsentGate {
    fn requires_network_consent(&self, risk: &OperationRisk) -> bool;
    fn requires_destructive_approval(&self, risk: &OperationRisk) -> bool;
    /// The grants required for an operation of the given risk.
    fn required_grants(&self, risk: &OperationRisk) -> iphone_domain::consent::ConsentRequirement;
    /// Validate an approval token: not revoked, not expired (`now < expires_at`),
    /// bound to the given `operation_id` and `device_id`, and the token's scope
    /// grants every required consent. Fail closed.
    fn token_valid(
        &self,
        token: &ApprovalToken,
        operation_id: Uuid,
        device_id: DeviceId,
        now: OffsetDateTime,
        required_grants: &[ConsentGrant],
    ) -> bool;
}

/// Default implementation of the consent gate.
///
/// Network risks (`Network`, `PotentialDataLoss`) require network consent.
/// Destructive risks (`DeviceMutation`, `PotentialDataLoss`) require
/// destructive approval.
pub struct DefaultConsentGate;

impl ConsentGate for DefaultConsentGate {
    fn requires_network_consent(&self, risk: &OperationRisk) -> bool {
        matches!(
            risk,
            OperationRisk::Network | OperationRisk::PotentialDataLoss
        )
    }

    fn requires_destructive_approval(&self, risk: &OperationRisk) -> bool {
        matches!(
            risk,
            OperationRisk::DeviceMutation | OperationRisk::PotentialDataLoss
        )
    }

    fn required_grants(&self, risk: &OperationRisk) -> iphone_domain::consent::ConsentRequirement {
        iphone_domain::consent::ConsentRequirement::for_risk(risk)
    }

    fn token_valid(
        &self,
        token: &ApprovalToken,
        operation_id: Uuid,
        device_id: DeviceId,
        now: OffsetDateTime,
        required_grants: &[ConsentGrant],
    ) -> bool {
        // Fail closed: every condition must hold.
        !token.revoked
            && now < token.expires_at // equal or later than expires_at => expired
            && token.operation_id == operation_id // token bound to one operation only
            && token.device_id == device_id // token bound to one device only
            && required_grants
                .iter()
                .all(|g| g.is_granted_by(&token.scope)) // scope must grant each required consent
    }
}

/// Device-locking RAII guard. Locks a device by `DeviceId`; auto-unlocks on
/// `Drop`. Guarantees no orphaned lock: the lock is released when the guard
/// is dropped, including during unwinding. `unlock()` is idempotent.
///
/// The guard borrows the lock immutably (the lock uses interior mutability
/// via `Mutex`), so other parts of the coordinator can keep working on
/// different devices while one device is locked.
pub struct DeviceLockGuard<'a> {
    lock: &'a DeviceLock,
    device_id: DeviceId,
    released: bool,
}

impl<'a> DeviceLockGuard<'a> {
    /// Explicitly release the lock before the guard is dropped.
    pub fn unlock(mut self) {
        self.release();
        self.released = true;
    }

    /// Returns `true` if the lock is still held (not yet released).
    pub fn is_locked(&self) -> bool {
        !self.released
    }

    fn release(&self) {
        let mut locked = self.lock.locked.lock().expect("device lock mutex poisoned");
        locked.remove(&self.device_id);
    }
}

impl<'a> Drop for DeviceLockGuard<'a> {
    fn drop(&mut self) {
        if !self.released {
            self.release();
        }
    }
}

/// Exclusive per-device lock. Prevents two concurrent mutating operations on
/// the same iPhone while allowing independent devices to operate in parallel.
///
/// Thread-safe: all state is guarded by a `Mutex`, so multiple threads can
/// operate on different devices in parallel. Only one mutating operation per
/// device at a time.
#[derive(Default)]
pub struct DeviceLock {
    locked: std::sync::Mutex<std::collections::HashSet<DeviceId>>,
}

impl DeviceLock {
    /// Attempt to acquire the exclusive lock for `device_id`.
    /// Returns `false` if the device is already locked.
    pub fn try_lock(&self, device_id: DeviceId) -> bool {
        let mut locked = self.locked.lock().expect("device lock mutex poisoned");
        if locked.contains(&device_id) {
            return false;
        }
        locked.insert(device_id);
        true
    }

    /// Acquire the lock and return a RAII guard that releases it on drop.
    /// Returns `None` if the device is already locked.
    pub fn lock_device(&self, device_id: DeviceId) -> Option<DeviceLockGuard<'_>> {
        if self.try_lock(device_id) {
            Some(DeviceLockGuard {
                lock: self,
                device_id,
                released: false,
            })
        } else {
            None
        }
    }

    /// Run `f` while holding the exclusive lock for `device_id`, then release
    /// it (also when `f` panics or returns an error). The mutex is dropped
    /// before `f` runs, so `f` may freely borrow `self` (e.g. call coordinator
    /// methods) without borrow conflicts; the lock is held logically by the
    /// inserted `device_id` entry for the duration of `f`.
    ///
    /// Returns `None` if the device is already locked.
    pub fn with_lock<R>(&self, device_id: DeviceId, f: impl FnOnce() -> R) -> Option<R> {
        struct Release<'a> {
            lock: &'a std::sync::Mutex<std::collections::HashSet<DeviceId>>,
            device_id: DeviceId,
        }
        impl<'a> Drop for Release<'a> {
            fn drop(&mut self) {
                let mut locked = self.lock.lock().expect("device lock mutex poisoned");
                locked.remove(&self.device_id);
            }
        }

        let mut locked = self.locked.lock().expect("device lock mutex poisoned");
        if locked.contains(&device_id) {
            return None;
        }
        locked.insert(device_id);
        // `_release` borrows the mutex immutably and removes `device_id` on
        // drop, so the lock is released even if `f` panics.
        let _release = Release {
            lock: &self.locked,
            device_id,
        };
        drop(locked);
        let result = f();
        Some(result)
    }

    /// Releases the lock for the given device ID.
    pub fn unlock(&self, device_id: DeviceId) {
        let mut locked = self.locked.lock().expect("device lock mutex poisoned");
        locked.remove(&device_id);
    }

    /// Returns `true` if the device is currently locked.
    pub fn is_locked(&self, device_id: DeviceId) -> bool {
        let locked = self.locked.lock().expect("device lock mutex poisoned");
        locked.contains(&device_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iphone_domain::OperationRisk;
    use time::Duration;

    fn make_token(revoked: bool, expires_in: Duration) -> ApprovalToken {
        let now = OffsetDateTime::now_utc();
        ApprovalToken {
            id: Uuid::new_v4(),
            operation_id: Uuid::new_v4(),
            device_id: DeviceId::new(),
            backup_id: None,
            scope: iphone_domain::consent::ConsentScope::new("IpswDownload".into()).unwrap(),
            granted_at: now,
            expires_at: now + expires_in,
            revoked,
        }
    }

    fn token_with(
        op_id: Uuid,
        device_id: DeviceId,
        revoked: bool,
        expires_in: Duration,
    ) -> ApprovalToken {
        let mut t = make_token(revoked, expires_in);
        t.operation_id = op_id;
        t.device_id = device_id;
        t
    }

    #[test]
    fn destructive_approval_required_for_potential_data_loss() {
        let gate = DefaultConsentGate;
        assert!(gate.requires_destructive_approval(&OperationRisk::PotentialDataLoss));
        assert!(!gate.requires_destructive_approval(&OperationRisk::ReadOnly));
    }

    #[test]
    fn network_consent_required_for_network_risk() {
        let gate = DefaultConsentGate;
        assert!(gate.requires_network_consent(&OperationRisk::Network));
        assert!(!gate.requires_network_consent(&OperationRisk::ReadOnly));
    }

    #[test]
    fn token_valid_when_not_expired_not_revoked_correct_operation_and_device() {
        let gate = DefaultConsentGate;
        let op_id = Uuid::new_v4();
        let device_id = DeviceId::new();
        let token = token_with(op_id, device_id, false, Duration::seconds(3600));
        let now = OffsetDateTime::now_utc();
        let required =
            iphone_domain::consent::ConsentRequirement::for_risk(&OperationRisk::ReadOnly);
        let grants: Vec<ConsentGrant> = required
            .network
            .iter()
            .cloned()
            .chain(required.destructive.iter().cloned())
            .collect();
        assert!(gate.token_valid(&token, op_id, device_id, now, &grants));
    }

    #[test]
    fn token_invalid_when_revoked() {
        let gate = DefaultConsentGate;
        let op_id = Uuid::new_v4();
        let device_id = DeviceId::new();
        let token = token_with(op_id, device_id, true, Duration::seconds(3600));
        let now = OffsetDateTime::now_utc();
        let required =
            iphone_domain::consent::ConsentRequirement::for_risk(&OperationRisk::ReadOnly);
        let grants: Vec<ConsentGrant> = required
            .network
            .iter()
            .cloned()
            .chain(required.destructive.iter().cloned())
            .collect();
        assert!(!gate.token_valid(&token, op_id, device_id, now, &grants));
    }

    #[test]
    fn token_invalid_when_expired() {
        let gate = DefaultConsentGate;
        let op_id = Uuid::new_v4();
        let device_id = DeviceId::new();
        let token = token_with(op_id, device_id, false, Duration::seconds(60));
        let token_with_op = ApprovalToken {
            operation_id: op_id,
            ..token
        };
        let now = OffsetDateTime::now_utc() + Duration::seconds(120);
        let required =
            iphone_domain::consent::ConsentRequirement::for_risk(&OperationRisk::ReadOnly);
        let grants: Vec<ConsentGrant> = required
            .network
            .iter()
            .cloned()
            .chain(required.destructive.iter().cloned())
            .collect();
        assert!(!gate.token_valid(&token_with_op, op_id, device_id, now, &grants));
    }

    #[test]
    fn token_invalid_at_exact_expiry() {
        // Security rule: now == expires_at => expired (fail closed).
        let gate = DefaultConsentGate;
        let op_id = Uuid::new_v4();
        let device_id = DeviceId::new();
        let now = OffsetDateTime::now_utc();
        let token = ApprovalToken {
            id: Uuid::new_v4(),
            operation_id: op_id,
            device_id,
            backup_id: None,
            scope: iphone_domain::consent::ConsentScope::new("IpswDownload".into()).unwrap(),
            granted_at: now,
            expires_at: now,
            revoked: false,
        };
        let required =
            iphone_domain::consent::ConsentRequirement::for_risk(&OperationRisk::ReadOnly);
        let grants: Vec<ConsentGrant> = required
            .network
            .iter()
            .cloned()
            .chain(required.destructive.iter().cloned())
            .collect();
        assert!(!gate.token_valid(&token, op_id, device_id, now, &grants));
    }

    #[test]
    fn token_invalid_when_wrong_operation() {
        let gate = DefaultConsentGate;
        let token = make_token(false, Duration::seconds(3600));
        let other_op = Uuid::new_v4();
        let device_id = DeviceId::new();
        let now = OffsetDateTime::now_utc();
        let required =
            iphone_domain::consent::ConsentRequirement::for_risk(&OperationRisk::ReadOnly);
        let grants: Vec<ConsentGrant> = required
            .network
            .iter()
            .cloned()
            .chain(required.destructive.iter().cloned())
            .collect();
        assert!(!gate.token_valid(&token, other_op, device_id, now, &grants));
    }

    #[test]
    fn token_invalid_when_wrong_device() {
        let gate = DefaultConsentGate;
        let op_id = Uuid::new_v4();
        let device_id = DeviceId::new();
        let other_device = DeviceId::new();
        let token = token_with(op_id, device_id, false, Duration::seconds(3600));
        let now = OffsetDateTime::now_utc();
        let required =
            iphone_domain::consent::ConsentRequirement::for_risk(&OperationRisk::ReadOnly);
        let grants: Vec<ConsentGrant> = required
            .network
            .iter()
            .cloned()
            .chain(required.destructive.iter().cloned())
            .collect();
        assert!(!gate.token_valid(&token, op_id, other_device, now, &grants));
    }

    #[test]
    fn token_invalid_when_scope_does_not_grant_required_consent() {
        let gate = DefaultConsentGate;
        let op_id = Uuid::new_v4();
        let device_id = DeviceId::new();
        // Token scoped for IpswDownload cannot authorize a destructive operation.
        let token = ApprovalToken {
            id: Uuid::new_v4(),
            operation_id: op_id,
            device_id,
            backup_id: None,
            scope: iphone_domain::consent::ConsentScope::new("IpswDownload".into()).unwrap(),
            granted_at: OffsetDateTime::now_utc(),
            expires_at: OffsetDateTime::now_utc() + Duration::seconds(3600),
            revoked: false,
        };
        let now = OffsetDateTime::now_utc();
        let required =
            iphone_domain::consent::ConsentRequirement::for_risk(&OperationRisk::DeviceMutation);
        assert!(!gate.token_valid(&token, op_id, device_id, now, &required.destructive));
    }

    #[test]
    fn token_valid_when_scope_grants_required_consent() {
        let gate = DefaultConsentGate;
        let op_id = Uuid::new_v4();
        let device_id = DeviceId::new();
        let token = ApprovalToken {
            id: Uuid::new_v4(),
            operation_id: op_id,
            device_id,
            backup_id: None,
            scope: iphone_domain::consent::ConsentScope::new("DestructiveOperation".into())
                .unwrap(),
            granted_at: OffsetDateTime::now_utc(),
            expires_at: OffsetDateTime::now_utc() + Duration::seconds(3600),
            revoked: false,
        };
        let now = OffsetDateTime::now_utc();
        let required =
            iphone_domain::consent::ConsentRequirement::for_risk(&OperationRisk::DeviceMutation);
        assert!(gate.token_valid(&token, op_id, device_id, now, &required.destructive));
    }

    #[test]
    fn unknown_scope_is_rejected_by_domain() {
        assert!(iphone_domain::consent::ConsentScope::new("Arbitrary-Scope".into()).is_err());
    }

    #[test]
    fn device_lock_excludes_concurrent_mutations_same_device() {
        let lock = DeviceLock::default();
        let device_id = DeviceId::new();
        assert!(lock.try_lock(device_id));
        assert!(!lock.try_lock(device_id)); // same device, second operation rejected
        lock.unlock(device_id);
        assert!(lock.try_lock(device_id));
    }

    #[test]
    fn device_lock_independent_devices() {
        let lock = DeviceLock::default();
        let device_a = DeviceId::new();
        let device_b = DeviceId::new();
        assert!(lock.try_lock(device_a));
        assert!(lock.try_lock(device_b)); // different device, independent
    }

    #[test]
    fn device_lock_excludes_same_device_across_threads() {
        use std::sync::{Arc, Barrier};
        use std::thread;

        let lock = Arc::new(DeviceLock::default());
        let device_id = DeviceId::new();

        let barrier = Arc::new(Barrier::new(2));

        // t1 acquires the lock first and holds it briefly.
        let first = lock.clone();
        let barrier_c = barrier.clone();
        let t1 = thread::spawn(move || {
            let _g = first.lock_device(device_id).unwrap();
            barrier_c.wait(); // signal: t1 now holds the lock
            thread::sleep(std::time::Duration::from_millis(50));
        });
        // t2 waits until t1 holds the lock, then tries to lock the same device.
        let second = lock.clone();
        let barrier_c2 = barrier.clone();
        let t2 = thread::spawn(move || {
            barrier_c2.wait(); // wait for t1 to hold the lock
            second.try_lock(device_id) // must fail while t1 holds it
        });
        t1.join().unwrap();
        assert!(
            !t2.join().unwrap(),
            "second thread must not lock same device"
        );
        // Once t1 released its guard, the device is free again.
        assert!(lock.try_lock(device_id));
    }

    #[test]
    fn device_lock_guard_releases_on_drop() {
        let lock = DeviceLock::default();
        let device_id = DeviceId::new();
        // While the guard is held, a second lock attempt on the same device fails.
        {
            let guard = lock.lock_device(device_id).unwrap();
            let _ = guard; // guard holds &mut DeviceLock; lock.* cannot be called here
        }
        assert!(!lock.is_locked(device_id));
    }

    #[test]
    fn device_lock_guard_explicit_unlock() {
        let lock = DeviceLock::default();
        let device_id = DeviceId::new();
        {
            let guard = lock.lock_device(device_id).unwrap();
            guard.unlock();
        }
        assert!(!lock.is_locked(device_id));
    }
}
