use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Request, State, rejection::JsonRejection},
    http::{StatusCode as Code, header::AUTHORIZATION},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::json;
use std::{
    env,
    io::{Read, Write},
    net::TcpStream,
    sync::Arc,
    time::Duration,
};
use subtle::ConstantTimeEq;
use tokio::sync::Semaphore;
use website_feed_check::{Config, Error, FeedChecker, Mode};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    url: String,
    #[serde(default)]
    mode: Mode,
    #[serde(default)]
    health: bool,
    #[serde(default)]
    strict: bool,
    #[serde(default)]
    entries: usize,
}

fn failure(code: Code, error: &str) -> Response {
    (code, Json(json!({"error":error}))).into_response()
}

async fn authenticate(State(expected): State<Arc<str>>, request: Request, next: Next) -> Response {
    let valid = request
        .headers()
        .get(AUTHORIZATION)
        .is_some_and(|value| bool::from(value.as_bytes().ct_eq(expected.as_bytes())));
    if !valid {
        return (
            Code::UNAUTHORIZED,
            [("www-authenticate", "Bearer")],
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    next.run(request).await
}

async fn check(
    State(slots): State<Arc<Semaphore>>,
    input: Result<Json<Input>, JsonRejection>,
) -> Response {
    let Json(input) = match input {
        Ok(data) => data,
        Err(e) => return failure(e.status(), "invalid_body"),
    };
    if input.entries > 10 {
        return failure(Code::UNPROCESSABLE_ENTITY, "invalid_entries");
    }
    let Ok(permit) = slots.try_acquire_owned() else {
        return failure(Code::SERVICE_UNAVAILABLE, "busy");
    };
    let task = tokio::task::spawn_blocking(move || {
        // A disconnected client must not free a slot while its check is still running.
        let _permit = permit;
        let config = Config {
            mode: input.mode,
            health: input.health,
            strict: input.strict,
            entries: input.entries,
            max_requests: Some(if input.mode == Mode::Deep { 24 } else { 14 }),
            timeout: Some(5),
            ..Config::default()
        };
        match FeedChecker::with_config(config).and_then(|checker| checker.check(&input.url)) {
            Ok(report) => Json(report).into_response(),
            Err(error) => {
                let code = match error {
                    Error::InvalidUrl | Error::Config => Code::UNPROCESSABLE_ENTITY,
                    Error::Timeout => Code::GATEWAY_TIMEOUT,
                    Error::Blocked => Code::FORBIDDEN,
                    _ => Code::BAD_GATEWAY,
                };
                (code, Json(json!({"error":error}))).into_response()
            }
        }
    });
    match tokio::time::timeout(Duration::from_secs(45), task).await {
        Ok(Ok(result)) => result,
        Ok(Err(_)) => failure(Code::INTERNAL_SERVER_ERROR, "internal"),
        Err(_) => failure(Code::GATEWAY_TIMEOUT, "deadline"),
    }
}

fn app(key: &str, limit: usize) -> Router {
    Router::new()
        .route("/v1/check", post(check))
        .layer(DefaultBodyLimit::max(8192))
        .route_layer(middleware::from_fn_with_state(
            Arc::<str>::from(format!("Bearer {key}")),
            authenticate,
        ))
        .route(
            "/healthz",
            get(|| async { Json(json!({"status":"ok","version":env!("CARGO_PKG_VERSION")})) }),
        )
        .with_state(Arc::new(Semaphore::new(limit)))
}

async fn shutdown() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term = signal(SignalKind::terminate()).expect("SIGTERM");
        tokio::select! { _=term.recv()=>{}, _=tokio::signal::ctrl_c()=>{} }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let port: u16 = env::var("PORT").unwrap_or_else(|_| "8080".into()).parse()?;
    if port == 0 {
        return Err("Invalid PORT".into());
    }
    if env::args().nth(1).as_deref() == Some("healthcheck") {
        let mut socket = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))?;
        socket.set_read_timeout(Some(Duration::from_secs(2)))?;
        socket
            .write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")?;
        let mut status = [0; 12];
        socket.read_exact(&mut status)?;
        if &status != b"HTTP/1.1 200" {
            return Err("Unhealthy".into());
        }
        return Ok(());
    }
    let key = env::var("WFC_API_KEY").unwrap_or_default();
    if !(32..=256).contains(&key.len()) || !key.bytes().all(|c| c.is_ascii_graphic()) {
        return Err("Set WFC_API_KEY to 32-256 printable ASCII characters without spaces".into());
    }
    let limit: usize = env::var("WFC_CONCURRENCY")
        .unwrap_or_else(|_| "2".into())
        .parse()?;
    if !(1..=16).contains(&limit) {
        return Err("WFC_CONCURRENCY must be 1-16".into());
    }
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    eprintln!("Listening on port {port}");
    axum::serve(listener, app(&key, limit))
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}
