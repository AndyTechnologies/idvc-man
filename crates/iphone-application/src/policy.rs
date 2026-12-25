//! Safety policies: consent gates, risk classification, exclusive device lock.

use iphone_domain::{DeviceId, OperationRisk, consent::ApprovalToken};
use time::OffsetDateTime;
use uuid::Uuid;

pub trait ConsentGate {
    fn requires_network_consent(&self, risk: &OperationRisk) -> bool;
    fn requires_destructive_approval(&self, risk: &OperationRisk) -> bool;
    /// Validate an approval token: not revoked, not expired (`now < expires_at`),
    /// and bound to the given `operation_id`. Fail closed.
    fn token_valid(&self, token: &ApprovalToken, operation_id: Uuid, now: OffsetDateTime) -> bool;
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

    fn token_valid(&self, token: &ApprovalToken, operation_id: Uuid, now: OffsetDateTime) -> bool {
        // Fail closed: any invalid condition rejects the token.
        !token.revoked
            && now < token.expires_at // equal or later than expires_at => expired
            && token.operation_id == operation_id // token bound to one operation only
    }
}

/// Device-locking RAII guard. Locks a device by `DeviceId`; auto-unlocks on
/// `Drop`. Guarantees no orphaned lock: releasing the lock when the guard is
/// dropped, and explicit `unlock()` is idempotent (safe to call twice).
pub struct DeviceLockGuard<'a> {
    lock: &'a mut DeviceLock,
    device_id: DeviceId,
    released: bool,
}

impl<'a> DeviceLockGuard<'a> {
    fn new(lock: &'a mut DeviceLock, device_id: DeviceId) -> Option<Self> {
        if lock.try_lock(device_id) {
            Some(Self {
                lock,
                device_id,
                released: false,
            })
        } else {
            None
        }
    }

    /// Explicitly release the lock before the guard is dropped.
    pub fn unlock(mut self) {
        self.lock.unlock(self.device_id);
        self.released = true;
    }

    /// Returns `true` if the lock is still held (not yet released).
    pub fn is_locked(&self) -> bool {
        !self.released
    }
}

impl<'a> Drop for DeviceLockGuard<'a> {
    fn drop(&mut self) {
        if !self.released {
            self.lock.unlock(self.device_id);
        }
    }
}

/// Exclusive per-device lock. Prevents two concurrent mutating operations on
/// the same iPhone while allowing independent devices to operate in parallel.
#[derive(Default)]
pub struct DeviceLock {
    locked: std::collections::HashMap<DeviceId, bool>,
}

impl DeviceLock {
    /// Attempt to acquire the exclusive lock for `device_id`.
    /// Returns `false` if the device is already locked.
    pub fn try_lock(&mut self, device_id: DeviceId) -> bool {
        if self.locked.get(&device_id).copied().unwrap_or(false) {
            return false;
        }
        self.locked.insert(device_id, true);
        true
    }

    /// Acquire the lock and return a RAII guard that releases it on drop.
    /// Returns `None` if the device is already locked.
    pub fn lock_device(&mut self, device_id: DeviceId) -> Option<DeviceLockGuard<'_>> {
        DeviceLockGuard::new(self, device_id)
    }

    /// Releases the lock for the given device ID.
    pub fn unlock(&mut self, device_id: DeviceId) {
        self.locked.remove(&device_id);
    }

    /// Returns `true` if the device is currently locked.
    pub fn is_locked(&self, device_id: DeviceId) -> bool {
        self.locked.get(&device_id).copied().unwrap_or(false)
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
            scope: iphone_domain::ConsentScope("IpswDownload".into()),
            granted_at: now,
            expires_at: now + expires_in,
            revoked,
        }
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
    fn token_valid_when_not_expired_not_revoked_correct_operation() {
        let gate = DefaultConsentGate;
        let op_id = Uuid::new_v4();
        let token = make_token(false, Duration::seconds(3600));
        let token_with_op = ApprovalToken {
            operation_id: op_id,
            ..token
        };
        let now = OffsetDateTime::now_utc();
        assert!(gate.token_valid(&token_with_op, op_id, now));
    }

    #[test]
    fn token_invalid_when_revoked() {
        let gate = DefaultConsentGate;
        let op_id = Uuid::new_v4();
        let token = make_token(true, Duration::seconds(3600));
        let token_with_op = ApprovalToken {
            operation_id: op_id,
            ..token
        };
        let now = OffsetDateTime::now_utc();
        assert!(!gate.token_valid(&token_with_op, op_id, now));
    }

    #[test]
    fn token_invalid_when_expired() {
        let gate = DefaultConsentGate;
        let op_id = Uuid::new_v4();
        let token = make_token(false, Duration::seconds(60));
        let token_with_op = ApprovalToken {
            operation_id: op_id,
            ..token
        };
        let now = OffsetDateTime::now_utc() + Duration::seconds(120);
        assert!(!gate.token_valid(&token_with_op, op_id, now));
    }

    #[test]
    fn token_invalid_at_exact_expiry() {
        // Security rule: now == expires_at => expired (fail closed).
        let gate = DefaultConsentGate;
        let op_id = Uuid::new_v4();
        let now = OffsetDateTime::now_utc();
        let token = ApprovalToken {
            id: Uuid::new_v4(),
            operation_id: op_id,
            scope: iphone_domain::ConsentScope("IpswDownload".into()),
            granted_at: now,
            expires_at: now,
            revoked: false,
        };
        assert!(!gate.token_valid(&token, op_id, now));
    }

    #[test]
    fn token_invalid_when_wrong_operation() {
        let gate = DefaultConsentGate;
        let token = make_token(false, Duration::seconds(3600));
        let other_op = Uuid::new_v4();
        let now = OffsetDateTime::now_utc();
        assert!(!gate.token_valid(&token, other_op, now));
    }

    #[test]
    fn device_lock_excludes_concurrent_mutations_same_device() {
        let mut lock = DeviceLock::default();
        let device_id = DeviceId::new();
        assert!(lock.try_lock(device_id));
        assert!(!lock.try_lock(device_id)); // same device, second operation rejected
        lock.unlock(device_id);
        assert!(lock.try_lock(device_id));
    }

    #[test]
    fn device_lock_independent_devices() {
        let mut lock = DeviceLock::default();
        let device_a = DeviceId::new();
        let device_b = DeviceId::new();
        assert!(lock.try_lock(device_a));
        assert!(lock.try_lock(device_b)); // different device, independent
    }

    #[test]
    fn device_lock_guard_releases_on_drop() {
        let mut lock = DeviceLock::default();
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
        let mut lock = DeviceLock::default();
        let device_id = DeviceId::new();
        {
            let guard = lock.lock_device(device_id).unwrap();
            guard.unlock();
        }
        assert!(!lock.is_locked(device_id));
    }
}
