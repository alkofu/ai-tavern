use std::sync::Arc;
use tokio::sync::Mutex;

use crate::agent::Agent;

#[derive(Clone)]
pub struct AppState {
    pub service_name: Arc<str>,
    pub agent: Arc<Mutex<Agent>>,
}
