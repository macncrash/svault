//! Axum HTTP server for SVault's captured Rust Web UI, REST API, and Native MCP endpoint.
//!
//! Security hardening:
//! - Loopback-only default bind (`127.0.0.1:7480`); refuses non-loopback bind without `--remote-token`
//! - Strict `Host` & `Origin` validation (zero wildcard CORS; rejects missing Host)
//! - Constant-time token verification (`subtle::ConstantTimeEq`)
//! - Strict `Content-Security-Policy` headers
//! - Unknown `/api/*` and `/mcp*` return 404 (never SPA `index.html`)

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use anyhow::{bail, Result};
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, Request, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};
use subtle::ConstantTimeEq;
use svault_core::export::{export_chirp_csv, export_manila_envelope, export_zero_js_static};
use svault_core::geo::{rank_nearest_pois, spherical_arc, GeodesicArc};
use svault_core::proto::StorePackEntry;
use svault_core::seed::builtin_radio_frequencies;
use svault_engine::analyzers::run_offline_analyzer;
use svault_engine::llm::{ChatMessage, UpdateLlmConfigReq};
use svault_engine::mcp::handle_mcp_jsonrpc;
use svault_engine::{Caller, SvaultEngine};
use svault_net::NetworkSwitch;
use svault_ui::keymap::command_registry;
use svault_ui::theme::{discover_all_themes, resolve_theme, ResolvedTheme};
use svault_ui::EmbeddedUi;
use tower_http::limit::RequestBodyLimitLayer;

pub struct ServerState {
    pub engine: Arc<SvaultEngine>,
    pub active_theme: RwLock<ResolvedTheme>,
    pub remote_token: Option<String>,
    pub allowed_bind_host: String,
}

#[derive(Deserialize)]
struct SearchQ {
    q: Option<String>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
struct TripleQ {
    s: Option<String>,
    p: Option<String>,
    o: Option<String>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
struct GraphQ {
    center: Option<String>,
    q: Option<String>,
    hops: Option<usize>,
}

#[derive(Deserialize)]
struct PoiQ {
    lat: Option<f64>,
    lon: Option<f64>,
    kind: Option<String>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
struct AskReq {
    question: String,
    #[serde(default)]
    history: Vec<ChatMessage>,
}

#[derive(Deserialize)]
struct ThemeReq {
    slug: String,
}

#[derive(Deserialize)]
struct TogglePackReq {
    id: String,
    enabled: bool,
}

#[derive(Deserialize)]
struct ImportLocalReq {
    path: String,
    pack_id: Option<String>,
    name: Option<String>,
    category: Option<String>,
}

#[derive(Deserialize)]
struct AddStoreTomlReq {
    toml: String,
}

#[derive(Deserialize)]
struct NetworkSwitchReq {
    switch: NetworkSwitch,
}

#[derive(Deserialize)]
struct AnalyzeReq {
    analyzer: String,
    input: String,
}

#[derive(Deserialize)]
struct ExportReq {
    kind: String,
    out_dir: Option<String>,
}

#[derive(Deserialize)]
struct ApprovalDecisionReq {
    id: String,
    approve: bool,
}

#[derive(Deserialize)]
struct BootstrapReq {
    token: String,
}

pub async fn run_server(
    engine: Arc<SvaultEngine>,
    bind: SocketAddr,
    initial_theme: &str,
    remote_token: Option<String>,
) -> Result<()> {
    if !bind.ip().is_loopback() && remote_token.as_deref().unwrap_or("").len() < 16 {
        bail!(
            "refusing non-loopback bind {bind} without --remote-token (minimum 16 characters)"
        );
    }

    let state = Arc::new(ServerState {
        engine,
        active_theme: RwLock::new(resolve_theme(initial_theme)),
        remote_token,
        allowed_bind_host: bind.ip().to_string(),
    });

    let api = Router::new()
        .route("/health", get(api_health))
        .route("/auth/bootstrap", post(api_auth_bootstrap))
        .route("/status", get(api_status))
        .route("/keymap", get(api_keymap))
        .route("/themes", get(api_themes).post(api_set_theme))
        .route("/factbook", get(api_factbook_list))
        .route("/factbook/{code}", get(api_factbook_get))
        .route("/docs", get(api_docs_list))
        .route("/docs/{id}", get(api_doc_get))
        .route("/search", get(api_search))
        .route("/triples", get(api_triples))
        .route("/graph", get(api_graph))
        .route("/geo/world", get(api_geo_world))
        .route("/geo/pois", get(api_geo_pois))
        .route("/radio", get(api_radio))
        .route("/packs", get(api_packs_list))
        .route("/packs/toggle", post(api_pack_toggle))
        .route("/packs/import", post(api_pack_import))
        .route("/packs/register", post(api_pack_register))
        .route("/packs/store", get(api_pack_stores).post(api_pack_store_add))
        .route("/llm/config", get(api_llm_config).post(api_llm_update))
        .route("/llm/discover", post(api_llm_discover))
        .route("/ask", post(api_ask))
        .route("/network/switch", post(api_network_switch))
        .route("/analyze", post(api_analyze))
        .route("/export", post(api_export))
        .route("/approvals", get(api_approvals_list).post(api_approvals_decide))
        .fallback(api_not_found);

    let app = Router::new()
        .nest("/api", api)
        .route("/mcp", post(mcp_http))
        .route("/theme.css", get(serve_theme_css))
        .fallback(serve_embedded_ui)
        .layer(RequestBodyLimitLayer::new(2 * 1024 * 1024))
        .layer(middleware::from_fn_with_state(state.clone(), security_middleware))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(bind).await?;
    tracing::info!("SVault listening on http://{bind}");
    println!("SVault ready at http://{bind}");
    axum::serve(listener, app).await?;
    Ok(())
}

async fn security_middleware(
    State(state): State<Arc<ServerState>>,
    req: Request<Body>,
    next: Next,
) -> Response {
    // 1. Validate Host header (reject missing or foreign Host)
    let Some(host_val) = req.headers().get(header::HOST).and_then(|v| v.to_str().ok()) else {
        return (StatusCode::FORBIDDEN, "missing Host header").into_response();
    };
    let host_only = host_val.split(':').next().unwrap_or("");
    let host_ok = matches!(host_only, "127.0.0.1" | "localhost" | "[::1]" | "::1")
        || host_only == state.allowed_bind_host;
    if !host_ok {
        return (StatusCode::FORBIDDEN, "disallowed Host header").into_response();
    }

    // 2. Validate Origin header on state-changing requests (blocks cross-site CSRF)
    if let Some(origin) = req.headers().get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        let allowed_origin = origin.starts_with("http://127.0.0.1:")
            || origin.starts_with("http://localhost:")
            || origin.starts_with(&format!("http://{}:", state.allowed_bind_host))
            || origin.starts_with(&format!("https://{}:", state.allowed_bind_host));
        if !allowed_origin {
            return (StatusCode::FORBIDDEN, "disallowed Origin header").into_response();
        }
    }

    // 3. Enforce token (Bearer OR HttpOnly cookie) when remote_token is configured
    let path = req.uri().path();
    let needs_auth = (path.starts_with("/api/") || path == "/mcp")
        && path != "/api/health"
        && path != "/api/auth/bootstrap";
    if needs_auth {
        if let Some(ref expected) = state.remote_token {
            if !check_auth(req.headers(), expected) {
                return (StatusCode::UNAUTHORIZED, "missing or invalid token").into_response();
            }
        }
    }

    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; worker-src 'self' blob:; connect-src 'self'; frame-ancestors 'none'; base-uri 'self'",
        ),
    );
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    resp
}

fn check_auth(headers: &HeaderMap, expected: &str) -> bool {
    if let Some(auth) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        if let Some(tok) = auth.strip_prefix("Bearer ") {
            if tok.as_bytes().ct_eq(expected.as_bytes()).into() {
                return true;
            }
        }
    }
    if let Some(cookie) = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()) {
        for part in cookie.split(';') {
            if let Some((k, v)) = part.trim().split_once('=') {
                if k == "svault_session" && v.as_bytes().ct_eq(expected.as_bytes()).into() {
                    return true;
                }
            }
        }
    }
    false
}

/// Exchange token via POST body for an `HttpOnly; SameSite=Strict` cookie (zero `#token=` in URLs!).
async fn api_auth_bootstrap(
    State(state): State<Arc<ServerState>>,
    Json(req): Json<BootstrapReq>,
) -> Response {
    let Some(ref expected) = state.remote_token else {
        return (StatusCode::OK, Json(json!({ "ok": true, "auth_required": false }))).into_response();
    };
    let ok: bool = req.token.as_bytes().ct_eq(expected.as_bytes()).into();
    if !ok {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "invalid token" }))).into_response();
    }
    let mut resp = (StatusCode::OK, Json(json!({ "ok": true }))).into_response();
    if let Ok(cookie) = HeaderValue::from_str(&format!(
        "svault_session={}; HttpOnly; SameSite=Strict; Path=/",
        expected
    )) {
        resp.headers_mut().insert(header::SET_COOKIE, cookie);
    }
    resp
}

async fn api_health() -> impl IntoResponse {
    Json(json!({ "ok": true, "service": "svault", "version": env!("CARGO_PKG_VERSION") }))
}

async fn api_not_found() -> impl IntoResponse {
    (StatusCode::NOT_FOUND, Json(json!({ "error": "not found" })))
}

async fn api_status(State(s): State<Arc<ServerState>>) -> impl IntoResponse {
    match s.engine.status_snapshot() {
        Ok(snap) => (StatusCode::OK, Json(json!(snap))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn api_keymap() -> impl IntoResponse {
    Json(command_registry())
}

async fn api_themes(State(s): State<Arc<ServerState>>) -> impl IntoResponse {
    let active = s.active_theme.read().unwrap_or_else(|e| e.into_inner()).clone();
    let themes = discover_all_themes();
    Json(json!({ "active": active, "themes": themes }))
}

async fn api_set_theme(
    State(s): State<Arc<ServerState>>,
    Json(req): Json<ThemeReq>,
) -> impl IntoResponse {
    let resolved = resolve_theme(&req.slug);
    *s.active_theme.write().unwrap_or_else(|e| e.into_inner()) = resolved.clone();
    Json(resolved)
}

async fn serve_theme_css(State(s): State<Arc<ServerState>>) -> impl IntoResponse {
    let css = s.active_theme.read().unwrap_or_else(|e| e.into_inner()).to_css();
    ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], css)
}

async fn api_factbook_list(State(s): State<Arc<ServerState>>) -> impl IntoResponse {
    match s.engine.store().list_factbook() {
        Ok(list) => (StatusCode::OK, Json(json!(list))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn api_factbook_get(
    State(s): State<Arc<ServerState>>,
    Path(code): Path<String>,
) -> impl IntoResponse {
    match s.engine.store().get_factbook(&code) {
        Ok(Some(d)) => (StatusCode::OK, Json(json!(d))).into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, Json(json!({ "error": "country not found" }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn api_docs_list(State(s): State<Arc<ServerState>>) -> impl IntoResponse {
    match s.engine.store().list_docs(None, 250) {
        Ok(list) => (StatusCode::OK, Json(json!(list))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn api_doc_get(State(s): State<Arc<ServerState>>, Path(id): Path<String>) -> impl IntoResponse {
    match s.engine.store().get_doc(&id) {
        Ok(Some(d)) => (StatusCode::OK, Json(json!(d))).into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, Json(json!({ "error": "document not found" }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn api_search(State(s): State<Arc<ServerState>>, Query(q): Query<SearchQ>) -> impl IntoResponse {
    let query = q.q.unwrap_or_default();
    let lim = q.limit.unwrap_or(10).min(50);
    match s.engine.hybrid_search(&query, lim) {
        Ok(res) => (StatusCode::OK, Json(json!(res))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn api_triples(State(s): State<Arc<ServerState>>, Query(q): Query<TripleQ>) -> impl IntoResponse {
    match s
        .engine
        .store()
        .query_triples(q.s.as_deref(), q.p.as_deref(), q.o.as_deref(), q.limit.unwrap_or(80))
    {
        Ok(list) => (StatusCode::OK, Json(json!(list))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn api_graph(State(s): State<Arc<ServerState>>, Query(q): Query<GraphQ>) -> impl IntoResponse {
    let g = s.engine.graph();
    let hops = q.hops.unwrap_or(2).min(3);
    let res = if let Some(cid) = q.center.as_deref() {
        g.neighborhood(Some(cid), hops, 200)
    } else if let Some(qs) = q.q.as_deref() {
        g.neighborhood_for_query(qs, 200)
    } else {
        g.neighborhood(None, hops, 200)
    };
    Json(res)
}

async fn api_geo_world(State(s): State<Arc<ServerState>>) -> impl IntoResponse {
    let coastlines = s.engine.world_coastlines();
    let countries = s.engine.store().list_factbook().unwrap_or_default();
    let pois = s.engine.store().list_pois(None).unwrap_or_default();

    // Generate spherical geodesic arcs between bordering countries (capped at 120)
    let mut arcs: Vec<GeodesicArc> = Vec::new();
    for c in &countries {
        for b in &c.borders {
            if c.iso_a2 < *b {
                if let Some(other) = countries.iter().find(|o| o.iso_a2 == *b) {
                    arcs.push(GeodesicArc {
                        from_label: c.name.clone(),
                        to_label: other.name.clone(),
                        kind: "BORDERS".into(),
                        points: spherical_arc(c.lat, c.lon, other.lat, other.lon, 14),
                    });
                }
            }
            if arcs.len() >= 120 {
                break;
            }
        }
    }
    Json(json!({
        "coastlines": coastlines,
        "countries": countries,
        "pois": pois,
        "arcs": arcs,
    }))
}

async fn api_geo_pois(State(s): State<Arc<ServerState>>, Query(q): Query<PoiQ>) -> impl IntoResponse {
    let pois = s.engine.store().list_pois(q.kind.as_deref()).unwrap_or_default();
    if let (Some(lat), Some(lon)) = (q.lat, q.lon) {
        return Json(rank_nearest_pois(pois, lat, lon, q.limit.unwrap_or(10)));
    }
    Json(pois)
}

async fn api_radio() -> impl IntoResponse {
    Json(builtin_radio_frequencies())
}

async fn api_packs_list(State(s): State<Arc<ServerState>>) -> impl IntoResponse {
    match s.engine.store().list_packs() {
        Ok(list) => (StatusCode::OK, Json(json!(list))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn api_pack_toggle(
    State(s): State<Arc<ServerState>>,
    Json(req): Json<TogglePackReq>,
) -> impl IntoResponse {
    match s.engine.toggle_pack(&req.id, req.enabled) {
        Ok(changed) => (StatusCode::OK, Json(json!({ "ok": changed }))).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn api_pack_import(
    State(s): State<Arc<ServerState>>,
    Json(req): Json<ImportLocalReq>,
) -> impl IntoResponse {
    match s.engine.import_local_pack(
        &PathBuf::from(&req.path),
        req.pack_id.as_deref(),
        req.name.as_deref(),
        req.category.as_deref(),
    ) {
        Ok(rep) => (StatusCode::OK, Json(json!(rep))).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn api_pack_register(
    State(s): State<Arc<ServerState>>,
    Json(entry): Json<StorePackEntry>,
) -> impl IntoResponse {
    match s.engine.register_external_pack_entry(entry) {
        Ok(rec) => (StatusCode::OK, Json(json!(rec))).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn api_pack_stores(State(s): State<Arc<ServerState>>) -> impl IntoResponse {
    Json(s.engine.list_store_catalogs())
}

async fn api_pack_store_add(
    State(s): State<Arc<ServerState>>,
    Json(req): Json<AddStoreTomlReq>,
) -> impl IntoResponse {
    match s.engine.add_store_catalog_toml(&req.toml) {
        Ok(cat) => (StatusCode::OK, Json(json!(cat))).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn api_llm_config(State(s): State<Arc<ServerState>>) -> impl IntoResponse {
    Json(s.engine.llm().config())
}

async fn api_llm_update(
    State(s): State<Arc<ServerState>>,
    Json(req): Json<UpdateLlmConfigReq>,
) -> impl IntoResponse {
    match s.engine.update_llm_config(req) {
        Ok(cfg) => (StatusCode::OK, Json(json!(cfg))).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn api_llm_discover(State(s): State<Arc<ServerState>>) -> impl IntoResponse {
    match s.engine.llm().discover_models().await {
        Ok(models) => (StatusCode::OK, Json(json!({ "models": models }))).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn api_ask(State(s): State<Arc<ServerState>>, Json(req): Json<AskReq>) -> impl IntoResponse {
    match s.engine.ask(&req.question, &req.history).await {
        Ok(res) => (StatusCode::OK, Json(json!(res))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn api_network_switch(
    State(s): State<Arc<ServerState>>,
    Json(req): Json<NetworkSwitchReq>,
) -> impl IntoResponse {
    match s.engine.set_network_switch(req.switch) {
        Ok(st) => (StatusCode::OK, Json(json!(st))).into_response(),
        Err(e) => (StatusCode::FORBIDDEN, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn api_analyze(Json(req): Json<AnalyzeReq>) -> impl IntoResponse {
    Json(run_offline_analyzer(&req.analyzer, &req.input))
}

async fn api_export(State(s): State<Arc<ServerState>>, Json(req): Json<ExportReq>) -> impl IntoResponse {
    let out_dir = req
        .out_dir
        .map(PathBuf::from)
        .unwrap_or_else(|| s.engine.data_dir().join("exports").join(&req.kind));
    let res = match req.kind.as_str() {
        "zero_js_static" => export_zero_js_static(s.engine.store(), &out_dir),
        "manila_envelope" => export_manila_envelope(s.engine.store(), &out_dir),
        "chirp_csv" => export_chirp_csv(&out_dir.join("svault-radio-rxonly.csv")),
        other => Err(anyhow::anyhow!("unknown export kind: {other}")),
    };
    match res {
        Ok(sum) => (StatusCode::OK, Json(json!(sum))).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn api_approvals_list(State(s): State<Arc<ServerState>>) -> impl IntoResponse {
    Json(s.engine.list_approvals())
}

async fn api_approvals_decide(
    State(s): State<Arc<ServerState>>,
    Json(req): Json<ApprovalDecisionReq>,
) -> impl IntoResponse {
    match s.engine.decide_approval(Caller::Ui, &req.id, req.approve) {
        Ok(p) => (StatusCode::OK, Json(json!(p))).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn mcp_http(State(s): State<Arc<ServerState>>, Json(req): Json<Value>) -> Response {
    match handle_mcp_jsonrpc(&s.engine, req).await {
        Some(reply) => (StatusCode::OK, Json(reply)).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}

async fn serve_embedded_ui(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let file_path = if path.is_empty() { "index.html" } else { path };

    if let Some(file) = EmbeddedUi::get(file_path) {
        let mime = mime_guess::from_path(file_path).first_or_octet_stream();
        return ([(header::CONTENT_TYPE, mime.as_ref())], file.data).into_response();
    }
    if let Some(index) = EmbeddedUi::get("index.html") {
        return ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], index.data).into_response();
    }
    (
        StatusCode::NOT_FOUND,
        "Embedded UI assets missing — build ui/ first",
    )
        .into_response()
}
