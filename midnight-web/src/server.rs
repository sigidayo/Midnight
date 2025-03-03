use crate::routes::osu_auth_callback;
use axum::Router;
use axum::response::Response;
use axum::routing::get;
use dashmap::DashMap;
use hyper::Request;
use std::net::SocketAddr;
use std::sync::LazyLock;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::oneshot::Sender;
use tower_http::trace::TraceLayer;
use tracing::{Span, error, info};

pub static INTERMEDIARY: LazyLock<DashMap<u64, Sender<String>>> = LazyLock::new(DashMap::new);

#[derive(Default)]
pub struct WebServer;
impl WebServer {
    pub fn new() -> Self {
        Self
    }
    pub async fn run(&self, port: u16) {
        let trace = TraceLayer::new_for_http()
            .on_request(|req: &Request<_>, _: &Span| info!("{} {}", req.method(), req.uri()))
            .on_response(|res: &Response, latency: Duration, _: &Span| {
                let status = res.status().as_u16();
                if (500..600).contains(&status) {
                    error!(status, "Response: latency={}ms", latency.as_millis());
                } else {
                    info!(status, "Response: latency={}ms", latency.as_millis());
                }
            });

        let router = Router::new()
            .route("/callback", get(osu_auth_callback))
            .layer(trace);

        let addr = SocketAddr::from(([0, 0, 0, 0], port));
        let listener = match TcpListener::bind(addr).await {
            Ok(listener) => listener,
            Err(err) => return error!(?err, "Failed to create listener"),
        };

        let server = axum::serve(listener, router);

        info!("Running server...");
        if let Err(err) = server.await {
            error!(?err, "Server failed");
        }
    }
}
