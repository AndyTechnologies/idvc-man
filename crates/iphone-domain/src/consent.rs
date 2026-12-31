//! Consent and authorization model.

use crate::error::DomainError;
use crate::operation::OperationRisk;
use crate::{BackupId, DeviceId};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

/// Valid consent scopes.
///
/// Only the strings recognized here may be used as a consent scope. Any
/// other string is rejected, so a generic scope such as `Network("...")`
/// can never be confused with an authorization for any operation.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ConsentScope(String);

impl ConsentScope {
    /// Parse and validate a scope string.
    ///
    /// Recognized scopes: `IpswCatalogQuery`, `IpswDownload`,
    /// `AppleTssRequest`, `DestructiveOperation`, `Network`, and any
    /// `Network:<specific>` scoped network consent.
    pub fn new(value: String) -> Result<Self, DomainError> {
        if value.is_empty() {
            return Err(DomainError::UnsupportedDeviceState(
                "consent scope must not be empty".into(),
            ));
        }
        let valid = matches!(
            value.as_str(),
            "IpswCatalogQuery"
                | "IpswDownload"
                | "AppleTssRequest"
                | "DestructiveOperation"
                | "Network"
        ) || value.starts_with("Network:");
        if !valid {
            return Err(DomainError::UnsupportedDeviceState(format!(
                "unknown consent scope: {value}"
            )));
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Scopes granted for network or destructive operations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConsentGrant {
    IpswCatalogQuery,
    IpswDownload,
    AppleTssRequest,
    DestructiveOperation,
    /// Scoped network consent: the inner string is the exact scope that is
    /// authorized, never a blanket authorization.
    Network(String),
}

impl ConsentGrant {
    /// Returns `true` when this grant authorizes the given consent scope.
    pub fn is_granted_by(&self, scope: &ConsentScope) -> bool {
        match self {
            ConsentGrant::IpswCatalogQuery => scope.as_str() == "IpswCatalogQuery",
            ConsentGrant::IpswDownload => scope.as_str() == "IpswDownload",
            ConsentGrant::AppleTssRequest => scope.as_str() == "AppleTssRequest",
            ConsentGrant::DestructiveOperation => scope.as_str() == "DestructiveOperation",
            ConsentGrant::Network(required) => scope.as_str() == required.as_str(),
        }
    }
}

/// The consent required for an operation, derived from its risk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsentRequirement {
    pub network: Vec<ConsentGrant>,
    pub destructive: Vec<ConsentGrant>,
}

impl ConsentRequirement {
    /// The grants required for an operation of the given risk.
    pub fn for_risk(risk: &OperationRisk) -> Self {
        match risk {
            OperationRisk::ReadOnly => ConsentRequirement {
                network: vec![],
                destructive: vec![],
            },
            OperationRisk::Network => ConsentRequirement {
                network: vec![ConsentGrant::Network("Network".into())],
                destructive: vec![],
            },
            OperationRisk::LocalWrite => ConsentRequirement {
                network: vec![],
                destructive: vec![],
            },
            OperationRisk::DeviceMutation => ConsentRequirement {
                network: vec![],
                destructive: vec![ConsentGrant::DestructiveOperation],
            },
            OperationRisk::PotentialDataLoss => ConsentRequirement {
                network: vec![ConsentGrant::Network("Network".into())],
                destructive: vec![ConsentGrant::DestructiveOperation],
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ApprovalToken {
    pub id: Uuid,
    pub operation_id: Uuid,
    pub device_id: DeviceId,
    /// The exact `BackupId` this token authorizes. When `Some`, the token
    /// only authorizes restore of that specific backup. Prevents restoring
    /// a different backup with a token issued for another one (F2).
    pub backup_id: Option<BackupId>,
    pub scope: ConsentScope,
    pub granted_at: OffsetDateTime,
    pub expires_at: OffsetDateTime,
    pub revoked: bool,
}

impl ApprovalToken {
    pub fn is_valid(&self, now: OffsetDateTime) -> bool {
        !self.revoked && now < self.expires_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::Duration;

    fn token(expires_in: Duration, revoked: bool) -> ApprovalToken {
        let now = OffsetDateTime::now_utc();
        ApprovalToken {
            id: Uuid::new_v4(),
            operation_id: Uuid::new_v4(),
            device_id: DeviceId::new(),
            backup_id: None,
            scope: ConsentScope::new("IpswDownload".into()).unwrap(),
            granted_at: now,
            expires_at: now + expires_in,
            revoked,
        }
    }

    #[test]
    fn token_is_valid_when_not_expired_and_not_revoked() {
        let t = token(Duration::seconds(3600), false);
        assert!(t.is_valid(t.granted_at + Duration::seconds(60)));
    }

    #[test]
    fn token_is_invalid_when_expired() {
        let t = token(Duration::seconds(60), false);
        assert!(!t.is_valid(t.granted_at + Duration::seconds(120)));
    }

    #[test]
    fn token_is_invalid_when_revoked() {
        let t = token(Duration::seconds(3600), true);
        assert!(!t.is_valid(t.granted_at + Duration::seconds(60)));
    }

    #[test]
    fn token_is_invalid_at_exact_expiry() {
        // Security rule: now == expires_at => expired (fail closed).
        let t = token(Duration::seconds(60), false);
        assert!(!t.is_valid(t.expires_at));
    }

    #[test]
    fn consent_scope_rejects_empty() {
        assert!(ConsentScope::new(String::new()).is_err());
    }

    #[test]
    fn consent_scope_rejects_unknown() {
        assert!(ConsentScope::new("Arbitrary-Scope".into()).is_err());
    }

    #[test]
    fn consent_scope_accepts_valid() {
        assert!(ConsentScope::new("IpswDownload".into()).is_ok());
        assert!(ConsentScope::new("DestructiveOperation".into()).is_ok());
        assert!(ConsentScope::new("Network:firmware-download".into()).is_ok());
    }

    #[test]
    fn destructive_grant_grants_destructive_scope() {
        let grant = ConsentGrant::DestructiveOperation;
        let scope = ConsentScope::new("DestructiveOperation".into()).unwrap();
        assert!(grant.is_granted_by(&scope));
    }

    #[test]
    fn destructive_grant_does_not_grant_other_scope() {
        let grant = ConsentGrant::DestructiveOperation;
        let scope = ConsentScope::new("IpswDownload".into()).unwrap();
        assert!(!grant.is_granted_by(&scope));
    }

    #[test]
    fn network_grant_grants_only_matching_scope() {
        let grant = ConsentGrant::Network("Network:firmware-download".into());
        let matching = ConsentScope::new("Network:firmware-download".into()).unwrap();
        let other = ConsentScope::new("Network:other".into()).unwrap();
        assert!(grant.is_granted_by(&matching));
        assert!(!grant.is_granted_by(&other));
    }

    #[test]
    fn consent_requirement_for_read_only_is_empty() {
        let req = ConsentRequirement::for_risk(&OperationRisk::ReadOnly);
        assert!(req.network.is_empty());
        assert!(req.destructive.is_empty());
    }

    #[test]
    fn consent_requirement_for_potential_data_loss() {
        let req = ConsentRequirement::for_risk(&OperationRisk::PotentialDataLoss);
        assert_eq!(req.network.len(), 1);
        assert_eq!(req.destructive.len(), 1);
    }
}
