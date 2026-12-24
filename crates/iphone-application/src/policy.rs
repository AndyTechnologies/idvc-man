//! Safety policies: consent gates, risk classification, exclusive device lock.

use iphone_domain::{OperationId, OperationRisk, consent::ApprovalToken};

pub trait ConsentGate {
    fn requires_network_consent(&self, risk: &OperationRisk) -> bool;
    fn requires_destructive_approval(&self, risk: &OperationRisk) -> bool;
    fn token_valid(&self, token: &ApprovalToken) -> bool;
}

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
    fn token_valid(&self, _token: &ApprovalToken) -> bool {
        true
    }
}

#[derive(Default)]
pub struct DeviceLock {
    locked: std::collections::HashMap<OperationId, bool>,
}

impl DeviceLock {
    pub fn try_lock(&mut self, device_id: OperationId) -> bool {
        if self.locked.get(&device_id).copied().unwrap_or(false) {
            return false;
        }
        self.locked.insert(device_id, true);
        true
    }
    pub fn unlock(&mut self, device_id: OperationId) {
        self.locked.remove(&device_id);
    }
    pub fn is_locked(&self, device_id: OperationId) -> bool {
        self.locked.get(&device_id).copied().unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iphone_domain::OperationRisk;

    #[test]
    fn destructive_approval_required_for_potential_data_loss() {
        let gate = DefaultConsentGate;
        assert!(gate.requires_destructive_approval(&OperationRisk::PotentialDataLoss));
        assert!(!gate.requires_destructive_approval(&OperationRisk::ReadOnly));
    }

    #[test]
    fn device_lock_excludes_concurrent_mutations() {
        let mut lock = DeviceLock::default();
        let id = OperationId::new();
        assert!(lock.try_lock(id.clone()));
        assert!(!lock.try_lock(id.clone()));
        lock.unlock(id.clone());
        assert!(lock.try_lock(id));
    }
}
