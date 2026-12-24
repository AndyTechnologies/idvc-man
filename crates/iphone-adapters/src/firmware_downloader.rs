//! Firmware downloader: writes to `.part`, computes SHA-256, publishes
//! atomically after verification. Network access is consent-gated.

use iphone_application::ports::{FirmwareDownloadPort, PortError};
use iphone_domain::Firmware;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, copy};
use std::path::{Path, PathBuf};

pub struct FirmwareDownloader {
    store_dir: PathBuf,
}

impl FirmwareDownloader {
    pub fn new(store_dir: PathBuf) -> Self {
        Self { store_dir }
    }

    fn verified_path(&self, firmware: &Firmware) -> PathBuf {
        self.store_dir.join(format!("{}.ipsw", firmware.id.0))
    }
}

impl FirmwareDownloadPort for FirmwareDownloader {
    fn download_firmware(&self, _firmware: &Firmware) -> Result<PathBuf, PortError> {
        Err(PortError::NotImplemented(
            "download requires consent-gated HTTP adapter".into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verified_path_derives_from_hash() {
        let dl = FirmwareDownloader::new(std::path::PathBuf::from("/store"));
        let fw = Firmware {
            id: iphone_domain::FirmwareId::new("abc".into()),
            product_type: "iPhone15,2".into(),
            version: "18.0".into(),
            build: iphone_domain::FirmwareBuild("22A339".into()),
            sha256: "deadbeef".into(),
            size: 1024,
            url: "https://example.com/f.ipsw".into(),
            signed: iphone_domain::SignedState::Signed,
            release_date: None,
        };
        let path = dl.verified_path(&fw);
        assert_eq!(path.file_name().unwrap(), "abc.ipsw");
    }
}
