//! HTTP server exposing the simulation over a REST API.
//!
//! All in Rust: axum + tokio hosting the `Economy` library directly.
//! Binds to loopback only by default (pass `--addr host:port` to override).
//!
//! Endpoints (JSON in/out):
//!   POST   /sims                     {"households":300,"firms":30,"seed":7}
//!   GET    /sims/{id}                last tick state (null before first step)
//!   POST   /sims/{id}/step           {"steps":10} -> ticks produced
//!   PUT    /sims/{id}/params         {"name":"productivity","value":1.0}
//!   GET    /sims/{id}/params/{name}  -> {"name":...,"value":...}
//!   DELETE /sims/{id}
//!   GET    /health

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Mutex;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use tower_http::cors::CorsLayer;
use tower_http::services::ServeDir;
use economy_sim::config::Config;
use economy_sim::economy::{Economy, Tick};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::Mutex as AsyncMutex;

type SharedEconomy = Arc<AsyncMutex<Economy>>;

#[derive(Default)]
struct Sims {
    next_id: u64,
    sims: HashMap<u64, SharedEconomy>,
}

type SharedSims = std::sync::Arc<Mutex<Sims>>;

#[derive(Deserialize)]
struct NewSim {
    #[serde(default = "default_households")]
    households: usize,
    #[serde(default = "default_firms")]
    firms: usize,
    #[serde(default = "default_seed")]
    seed: u64,
}
fn default_households() -> usize {
    300
}
fn default_firms() -> usize {
    30
}
fn default_seed() -> u64 {
    7
}

#[derive(Serialize, Deserialize)]
struct SimId {
    id: u64,
}

#[derive(Deserialize)]
struct StepRequest {
    #[serde(default = "one_step")]
    steps: u32,
}
fn one_step() -> u32 {
    1
}

#[derive(Deserialize)]
struct ParamValue {
    name: String,
    value: f64,
}

#[derive(Serialize, Deserialize)]
struct ParamResponse {
    name: String,
    value: f64,
}

async fn health() -> &'static str {
    "ok"
}

async fn new_sim(State(sims): State<SharedSims>, body: Json<NewSim>) -> (StatusCode, Json<SimId>) {
    let cfg = Config {
        n_households: body.households,
        n_firms: body.firms,
        seed: body.seed,
        ..Default::default()
    };
    let mut store = sims.lock().unwrap();
    let id = store.next_id;
    store.next_id += 1;
    store.sims.insert(id, Arc::new(AsyncMutex::new(Economy::new(cfg))));
    (StatusCode::CREATED, Json(SimId { id }))
}

async fn sim_state(
    State(sims): State<SharedSims>,
    Path(id): Path<u64>,
) -> Result<Json<Option<Tick>>, StatusCode> {
    let sim = get_sim(&sims, id).await?;
    let sim = sim.lock().await;
    Ok(Json(sim.last_tick.clone()))
}

async fn sim_step(
    State(sims): State<SharedSims>,
    Path(id): Path<u64>,
    body: Json<StepRequest>,
) -> Result<Json<Vec<Tick>>, StatusCode> {
    let sim = get_sim(&sims, id).await?;
    let mut sim = sim.lock().await;
    let mut ticks = Vec::with_capacity(body.steps as usize);
    for _ in 0..body.steps {
        ticks.push(sim.step());
    }
    Ok(Json(ticks))
}

async fn set_param(
    State(sims): State<SharedSims>,
    Path(id): Path<u64>,
    body: Json<ParamValue>,
) -> Result<Json<ParamResponse>, StatusCode> {
    let sim = get_sim(&sims, id).await?;
    let mut sim = sim.lock().await;
    if !sim.cfg.set_param(&body.name, body.value) {
        return Err(StatusCode::NOT_FOUND);
    }
    Ok(Json(ParamResponse {
        name: body.name.clone(),
        value: sim.cfg.get_param(&body.name).unwrap_or(f64::NAN),
    }))
}

async fn get_param(
    State(sims): State<SharedSims>,
    Path((id, name)): Path<(u64, String)>,
) -> Result<Json<ParamResponse>, StatusCode> {
    let sim = get_sim(&sims, id).await?;
    let sim = sim.lock().await;
    let value = sim
        .cfg
        .get_param(&name)
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(ParamResponse { name, value }))
}

async fn drop_sim(State(sims): State<SharedSims>, Path(id): Path<u64>) -> Result<&'static str, StatusCode> {
    let removed = sims.lock().unwrap().sims.remove(&id);
    match removed {
        Some(_) => Ok("dropped"),
        None => Err(StatusCode::NOT_FOUND),
    }
}

async fn get_sim(sims: &SharedSims, id: u64) -> Result<SharedEconomy, StatusCode> {
    sims.lock()
        .unwrap()
        .sims
        .get(&id)
        .cloned()
        .ok_or(StatusCode::NOT_FOUND)
}

fn api_routes() -> Router {
    let sims: SharedSims = std::sync::Arc::new(Mutex::new(Sims::default()));
    Router::new()
        .route("/health", get(health))
        .route("/sims", post(new_sim))
        .route("/sims/{id}", get(sim_state).delete(drop_sim))
        .route("/sims/{id}/step", post(sim_step))
        .route("/sims/{id}/params", put(set_param))
        .route("/sims/{id}/params/{name}", get(get_param))
        .with_state(sims)
}

/// Static frontend served on its own port; `dir` should contain
/// index.html and economy_sim.wasm.
fn frontend_routes(dir: &str) -> Router {
    Router::new().fallback_service(ServeDir::new(dir))
}

#[tokio::main]
async fn main() {
    // econ-server [api_addr] [frontend_addr] [frontend_dir]
    let mut args = std::env::args().skip(1);
    let api_addr: SocketAddr = args
        .next()
        .unwrap_or_else(|| "127.0.0.1:8008".into())
        .parse()
        .expect("invalid api address, expected host:port");
    let frontend_addr: SocketAddr = args
        .next()
        .unwrap_or_else(|| "127.0.0.1:4500".into())
        .parse()
        .expect("invalid frontend address, expected host:port");
    let frontend_dir = args.next().unwrap_or_else(|| "frontend".into());

    let api = tokio::net::TcpListener::bind(api_addr)
        .await
        .expect("failed to bind api port");
    println!("api       listening on http://{api_addr}");
    let api_task = tokio::spawn(async move {
        let app = api_routes().layer(CorsLayer::permissive());
        if let Err(e) = axum::serve(api, app).await {
            eprintln!("api server error: {e}");
        }
    });

    let frontend = tokio::net::TcpListener::bind(frontend_addr)
        .await
        .expect("failed to bind frontend port");
    println!("frontend  listening on http://{frontend_addr}");
    println!("open http://localhost:{}/ to use the interface", frontend_addr.port());
    let dir = frontend_dir.clone();
    let frontend_task = tokio::spawn(async move {
        let app = frontend_routes(&dir);
        if let Err(e) = axum::serve(frontend, app).await {
            eprintln!("frontend server error: {e}");
        }
    });

    let _ = tokio::join!(api_task, frontend_task);
}

#[cfg(test)]
mod tests {
    use super::*;
    use tower::util::ServiceExt;

    #[tokio::test]
    async fn server_controls_a_simulation_end_to_end() {
        let app = api_routes();
        // create
        let (status, sim_id): (StatusCode, SimId) = {
            let response = app.clone()
                .oneshot(
                    axum::extract::Request::builder()
                        .method("POST")
                        .uri("/sims")
                        .header("content-type", "application/json")
                        .body(axum::body::Body::from(r#"{"households":50,"firms":5,"seed":1}"#))
                        .unwrap(),
                )
                .await
                .unwrap();
            let status = response.status();
            let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap();
            (status, serde_json::from_slice(&body).unwrap())
        };
        assert_eq!(status, StatusCode::CREATED);
        let id = sim_id.id;

        // step
        let response = app.clone()
            .oneshot(
                axum::extract::Request::builder()
                    .method("POST")
                    .uri(format!("/sims/{id}/step"))
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(r#"{"steps":30}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let ticks: Vec<Tick> =
            serde_json::from_slice(&axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(ticks.len(), 30);
        assert!(ticks.last().unwrap().unemployment < 1.0);

        // param round-trip
        let response = app.clone()
            .oneshot(
                axum::extract::Request::builder()
                    .method("PUT")
                    .uri(format!("/sims/{id}/params"))
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(r#"{"name":"productivity","value":1.0}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let response = app.clone()
            .oneshot(
                axum::extract::Request::builder()
                    .method("GET")
                    .uri(format!("/sims/{id}/params/productivity"))
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let param: ParamResponse =
            serde_json::from_slice(&axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(param.name, "productivity");
        assert_eq!(param.value, 1.0);

        // unknown param -> 404
        let response = app.clone()
            .oneshot(
                axum::extract::Request::builder()
                    .method("GET")
                    .uri(format!("/sims/{id}/params/nonsense"))
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);

        // delete
        let response = app.clone()
            .oneshot(
                axum::extract::Request::builder()
                    .method("DELETE")
                    .uri(format!("/sims/{id}"))
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }
}
