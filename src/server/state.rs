use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub service_name: Arc<str>,
}
