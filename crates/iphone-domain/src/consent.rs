//! Consent and authorization model.

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ConsentScope(pub String);

/// Scopes granted for network or destructive operations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConsentGrant {
    IpswCatalogQuery,
    IpswDownload,
    AppleTssRequest,
    DestructiveOperation,
    Network(String), // custom scope
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ApprovalToken {
    pub id: Uuid,
    pub operation_id: Uuid,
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
            scope: ConsentScope("IpswDownload".into()),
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
}
