//! The reports of drops and recruitment tags (企鹅物流, 一图流). MaaCore writes them and hands them over; whoever runs
//! MaaCore sends them. They exist only when the task's params ask for them.

use std::time::Duration;

use crate::lines::Line;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub subtask: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Report {
    /// Send it and say how it went. Blocks, for at most 30 s.
    pub fn send(self) -> Line {
        let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(30))).user_agent(concat!("MaaCPFS/", env!("CARGO_PKG_VERSION"))).http_status_as_error(false).build();
        let mut request = ureq::Agent::new_with_config(config).post(&self.url).content_type("application/json");
        for (name, value) in &self.headers {
            request = request.header(name, value);
        }
        match request.send(&self.body) {
            Ok(response) if response.status().is_success() => Line::info(format!("Successfully {}", self.subtask)),
            Ok(response) => Line::warn(format!("Failed to {}: HTTP {}", self.subtask, response.status())),
            Err(error) => Line::warn(format!("Failed to {}: {error}", self.subtask)),
        }
    }
}
