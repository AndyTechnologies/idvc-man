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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
        !self.revoked && now <= self.expires_at
    }
}
