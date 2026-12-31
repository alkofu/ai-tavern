mod echo;
mod error;
mod greet;
mod health;
mod state;

use std::net::SocketAddr;
use std::sync::Arc;

use crate::server::{echo::echo, greet::greet, health::health, state::AppState};

use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use tokio_util::sync::{CancellationToken, DropGuard};

use axum::{
    Router,
    routing::{get, post},
};

/// Handle to a running background HTTP server, used to trigger and await graceful shutdown.
pub struct ServerHandle {
    addr: SocketAddr,
    _guard: DropGuard,
    shutdown: CancellationToken,
    handle: JoinHandle<std::io::Result<()>>,
}

impl ServerHandle {
    /// Returns the socket address the server is listening on.
    #[must_use]
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Signals the server to shut down gracefully and waits for it to finish.
    ///
    /// # Errors
    ///
    /// Returns an error if the server task panicked or encountered an I/O error.
    pub async fn shutdown(self) -> Result<(), Box<dyn std::error::Error>> {
        self.shutdown.cancel();
        self.handle.await??;
        Ok(())
    }
}

/// Starts the HTTP server on `BIND_ADDR` (defaulting to `127.0.0.1:3000`) in the background.
///
/// Returns a [`ServerHandle`] immediately once the listener is bound so the caller can
/// continue running while the server handles requests.
///
/// # Errors
///
/// Returns an error if the configured listen address cannot be bound.
pub async fn start_server() -> Result<ServerHandle, Box<dyn std::error::Error>> {
    let addr = std::env::var("BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".to_string());
    start_server_on(&addr).await
}

async fn start_server_on(addr: &str) -> Result<ServerHandle, Box<dyn std::error::Error>> {
    let listener = TcpListener::bind(addr).await?;
    let local_addr = listener.local_addr()?;

    let state = AppState {
        service_name: Arc::from("http-server"),
    };

    let app = Router::new()
        .route("/health", get(health))
        .route("/greet/{name}", get(greet))
        .route("/echo", post(echo))
        .with_state(state);

    let shutdown = CancellationToken::new();
    let server_shutdown = shutdown.clone();
    let guard = shutdown.clone().drop_guard();

    let handle = tokio::spawn(async move {
        axum::serve(listener, app)
            .with_graceful_shutdown(server_shutdown.cancelled_owned())
            .await
    });
    println!("Server listening on http://{local_addr}");

    Ok(ServerHandle {
        addr: local_addr,
        _guard: guard,
        shutdown,
        handle,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn start_server_runs_in_background_and_shuts_down()
    -> Result<(), Box<dyn std::error::Error>> {
        let server = start_server_on("127.0.0.1:0").await?;
        let url = format!("http://{}/health", server.addr());

        let response = reqwest::get(&url).await?;
        assert!(response.status().is_success());

        server.shutdown().await?;
        Ok(())
    }
}
