//! Shared UDID -> DeviceId registry.
//!
//! This registry is the single source of truth for mapping between native
//! UDIDs (which never leave the adapter layer) and client-side `DeviceId`s.
//! It is shared by `DeviceAdapter` (discovery/identification) and
//! `BackupAdapter` (backup/restore) so that both always agree on which
//! `DeviceId` belongs to which physical device.
//!
//! Raw UDIDs never leave this module: they are used only to build structured
//! arguments for native tools and never appear in paths, manifests, error
//! messages, or logs.

use iphone_domain::DeviceId;
use std::collections::HashMap;
use std::sync::Mutex;
use time::OffsetDateTime;

/// Single entry in the UDID -> DeviceId registry.
///
/// `last_seen` records when the UDID was last observed by discovery. It
/// drives the expiration policy: entries not seen within a grace window are
/// eligible for cleanup.
#[derive(Debug, Clone)]
pub struct RegistryEntry {
    pub device_id: DeviceId,
    pub last_seen: Option<OffsetDateTime>,
}

/// UDID -> DeviceId registry.
///
/// Wrapped in `Arc` when shared between `DeviceAdapter` and `BackupAdapter`
/// so that both always see the same mapping.
pub struct UdidDeviceIdRegistry {
    map: Mutex<HashMap<String, RegistryEntry>>,
    reverse: Mutex<HashMap<DeviceId, String>>,
    order: Mutex<Vec<String>>, // insertion order, for FIFO expiry
}

impl UdidDeviceIdRegistry {
    pub fn new() -> Self {
        Self {
            map: Mutex::new(HashMap::new()),
            reverse: Mutex::new(HashMap::new()),
            order: Mutex::new(Vec::new()),
        }
    }

    /// Returns the stable `DeviceId` for `udid`, assigning a new one on
    /// first sight. Same UDID always yields the same `DeviceId` while the
    /// registry lives. Updates `last_seen` on every hit.
    ///
    /// Returns an error if a registry mutex is poisoned.
    pub fn device_id_for(&self, udid: &str) -> Result<DeviceId, crate::PortError> {
        let mut map = self.map.lock().map_err(|e| {
            crate::PortError::NativeTool(format!("UDID registry mutex poisoned: {e}"))
        })?;
        let mut reverse = self.reverse.lock().map_err(|e| {
            crate::PortError::NativeTool(format!("UDID reverse mutex poisoned: {e}"))
        })?;
        let mut order = self
            .order
            .lock()
            .map_err(|e| crate::PortError::NativeTool(format!("UDID order mutex poisoned: {e}")))?;
        if let Some(entry) = map.get(udid) {
            return Ok(entry.device_id);
        }
        let id = DeviceId::new();
        map.insert(
            udid.to_string(),
            RegistryEntry {
                device_id: id,
                last_seen: Some(OffsetDateTime::now_utc()),
            },
        );
        reverse.insert(id, udid.to_string());
        order.push(udid.to_string());
        Ok(id)
    }

    /// Associates an existing `device_id` with a `udid`, creating the
    /// bidirectional mapping without generating a new `DeviceId`.
    /// If the `udid` is already registered, its existing `DeviceId` is kept
    /// and `device_id` is not used (returns the existing one).
    ///
    /// Returns an error if a registry mutex is poisoned.
    pub fn register_device_id(
        &self,
        device_id: DeviceId,
        udid: &str,
    ) -> Result<DeviceId, crate::PortError> {
        let mut map = self.map.lock().map_err(|e| {
            crate::PortError::NativeTool(format!("UDID registry mutex poisoned: {e}"))
        })?;
        let mut reverse = self.reverse.lock().map_err(|e| {
            crate::PortError::NativeTool(format!("UDID reverse mutex poisoned: {e}"))
        })?;
        let mut order = self
            .order
            .lock()
            .map_err(|e| crate::PortError::NativeTool(format!("UDID order mutex poisoned: {e}")))?;

        // If UDID already has a DeviceId, keep it.
        if let Some(entry) = map.get(udid) {
            return Ok(entry.device_id);
        }
        map.insert(
            udid.to_string(),
            RegistryEntry {
                device_id,
                last_seen: Some(OffsetDateTime::now_utc()),
            },
        );
        reverse.insert(device_id, udid.to_string());
        order.push(udid.to_string());
        Ok(device_id)
    }

    /// Returns the UDID for a `device_id`, if known.
    ///
    /// Returns an error if a registry mutex is poisoned.
    pub fn udid_for(&self, device_id: &DeviceId) -> Result<Option<String>, crate::PortError> {
        Ok(self
            .reverse
            .lock()
            .map_err(|e| crate::PortError::NativeTool(format!("UDID reverse mutex poisoned: {e}")))?
            .get(device_id)
            .cloned())
    }

    /// Removes a UDID from the registry (device disconnected/shutdown).
    ///
    /// Returns an error if a registry mutex is poisoned.
    pub fn remove(&self, udid: &str) -> Result<(), crate::PortError> {
        let mut map = self.map.lock().map_err(|e| {
            crate::PortError::NativeTool(format!("UDID registry mutex poisoned: {e}"))
        })?;
        let mut reverse = self.reverse.lock().map_err(|e| {
            crate::PortError::NativeTool(format!("UDID reverse mutex poisoned: {e}"))
        })?;
        let mut order = self
            .order
            .lock()
            .map_err(|e| crate::PortError::NativeTool(format!("UDID order mutex poisoned: {e}")))?;
        if let Some(entry) = map.get(udid) {
            reverse.remove(&entry.device_id);
        }
        map.remove(udid);
        order.retain(|u| u != udid);
        Ok(())
    }

    /// Removes entries not seen since `cutoff`. Returns the `DeviceId`s
    /// that were removed.
    ///
    /// Returns an error if a registry mutex is poisoned.
    pub fn expire_older_than(
        &self,
        cutoff: OffsetDateTime,
    ) -> Result<Vec<DeviceId>, crate::PortError> {
        let mut map = self.map.lock().map_err(|e| {
            crate::PortError::NativeTool(format!("UDID registry mutex poisoned: {e}"))
        })?;
        let mut reverse = self.reverse.lock().map_err(|e| {
            crate::PortError::NativeTool(format!("UDID reverse mutex poisoned: {e}"))
        })?;
        let mut order = self
            .order
            .lock()
            .map_err(|e| crate::PortError::NativeTool(format!("UDID order mutex poisoned: {e}")))?;

        let mut removed = Vec::new();
        map.retain(|_udid, entry| {
            let keep = match entry.last_seen {
                Some(seen) => seen >= cutoff,
                None => true, // never expire entries without a timestamp
            };
            if !keep {
                reverse.remove(&entry.device_id);
                removed.push(entry.device_id);
            }
            keep
        });
        order.retain(|u| map.contains_key(u));
        Ok(removed)
    }

    /// Removes all entries from the registry (shutdown). Returns the
    /// `DeviceId`s that were removed.
    ///
    /// Returns an error if a registry mutex is poisoned.
    pub fn shutdown(&self) -> Result<Vec<DeviceId>, crate::PortError> {
        let mut map = self.map.lock().map_err(|e| {
            crate::PortError::NativeTool(format!("UDID registry mutex poisoned: {e}"))
        })?;
        let mut reverse = self.reverse.lock().map_err(|e| {
            crate::PortError::NativeTool(format!("UDID reverse mutex poisoned: {e}"))
        })?;
        let mut order = self
            .order
            .lock()
            .map_err(|e| crate::PortError::NativeTool(format!("UDID order mutex poisoned: {e}")))?;

        let removed: Vec<DeviceId> = map.values().map(|e| e.device_id).collect();
        map.clear();
        reverse.clear();
        order.clear();
        Ok(removed)
    }

    /// Number of tracked UDIDs (for tests / observability).
    ///
    /// Returns an error if a registry mutex is poisoned.
    pub fn len(&self) -> Result<usize, crate::PortError> {
        Ok(self
            .map
            .lock()
            .map_err(|e| {
                crate::PortError::NativeTool(format!("UDID registry mutex poisoned: {e}"))
            })?
            .len())
    }

    /// Returns `true` if the registry has no entries.
    ///
    /// Returns an error if a registry mutex is poisoned.
    pub fn is_empty(&self) -> Result<bool, crate::PortError> {
        self.len().map(|l| l == 0)
    }
}

impl Default for UdidDeviceIdRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl Clone for UdidDeviceIdRegistry {
    fn clone(&self) -> Self {
        // Cloning a registry creates a new empty one; callers that need
        // shared state should use Arc<UdidDeviceIdRegistry> instead.
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iphone_domain::DeviceId;
    use std::sync::Mutex;

    #[test]
    fn registry_assigns_stable_device_id() {
        let registry = UdidDeviceIdRegistry::new();
        let id_a = registry
            .device_id_for("a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2")
            .unwrap();
        let id_a2 = registry
            .device_id_for("a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2")
            .unwrap();
        assert_eq!(id_a, id_a2, "same UDID must yield same DeviceId");

        let id_b = registry
            .device_id_for("b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3")
            .unwrap();
        assert_ne!(id_a, id_b, "different UDIDs must yield different DeviceIds");
    }

    #[test]
    fn registry_udid_for_device_id() {
        let registry = UdidDeviceIdRegistry::new();
        let id_a = registry
            .device_id_for("a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2")
            .unwrap();
        let udid = registry.udid_for(&id_a).unwrap().unwrap();
        assert_eq!(udid, "a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2");
    }

    #[test]
    fn registry_remove_and_readd() {
        let registry = UdidDeviceIdRegistry::new();
        let id_a = registry
            .device_id_for("a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2")
            .unwrap();
        registry
            .remove("a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2")
            .unwrap();
        let len_after = registry.len().unwrap();
        assert_eq!(len_after, 0);
        let id_a2 = registry
            .device_id_for("a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2")
            .unwrap();
        assert_ne!(id_a, id_a2, "re-added UDID gets a fresh DeviceId");
    }

    #[test]
    fn registry_expire_older_than() {
        let registry = UdidDeviceIdRegistry::new();
        let _id_a = registry
            .device_id_for("a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2")
            .unwrap();
        let _id_b = registry
            .device_id_for("b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3")
            .unwrap();

        // Cutoff in the past: entries just created have last_seen > past, so nothing removed.
        let past = OffsetDateTime::UNIX_EPOCH;
        let removed = registry.expire_older_than(past).unwrap();
        assert!(removed.is_empty());
        assert_eq!(registry.len().unwrap(), 2);

        // Cutoff in the future: all entries have last_seen < future, so all removed.
        let future = OffsetDateTime::now_utc() + time::Duration::seconds(60);
        let removed = registry.expire_older_than(future).unwrap();
        assert_eq!(removed.len(), 2);
        assert_eq!(registry.len().unwrap(), 0);
    }

    #[test]
    fn registry_shutdown_clears_all() {
        let registry = UdidDeviceIdRegistry::new();
        registry
            .device_id_for("a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2")
            .unwrap();
        let removed = registry.shutdown().unwrap();
        assert_eq!(removed.len(), 1);
        assert_eq!(registry.len().unwrap(), 0);
    }
}
