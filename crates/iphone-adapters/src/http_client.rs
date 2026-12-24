//! Minimal HTTP client abstraction over `ureq`.
//!
//! Network access is always gated by consent; this adapter performs no
//! requests on its own.

use iphone_application::ports::PortError;
use std::time::Duration;

pub struct HttpClient {
    client: ureq::Agent,
    timeout: Duration,
}

impl HttpClient {
    pub fn new(timeout: Duration) -> Self {
        Self {
            client: ureq::AgentBuilder::new().timeout(timeout).build(),
            timeout,
        }
    }

    pub fn get(&self, url: &str) -> Result<String, PortError> {
        let _ = url;
        Err(PortError::Network(
            "network calls require explicit consent".into(),
        ))
    }
}

impl Default for HttpClient {
    fn default() -> Self {
        Self::new(Duration::from_secs(30))
    }
}
