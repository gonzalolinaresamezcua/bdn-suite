use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, Request, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use tower_http::cors::CorsLayer;

use crate::bi;
use crate::catalog::{entity_def, module_catalog, module_known};
use crate::config::Config;
use crate::seed::seed_demo;
use crate::store::Store;
use crate::web;

#[derive(Clone)]
pub struct AppState {
    pub config_path: PathBuf,
    pub config: Arc<Mutex<Config>>,
    pub store: Arc<Mutex<Store>>,
}

impl AppState {
    pub fn new(config_path: PathBuf, config: Config, store: Store) -> Self {
        Self {
            config_path,
            config: Arc::new(Mutex::new(config)),
            store: Arc::new(Mutex::new(store)),
        }
    }
}

#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    message: String,
}

impl ApiError {
    fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }
    fn bad(msg: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, msg)
    }
    fn not_found(msg: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, msg)
    }
    fn forbidden(msg: impl Into<String>) -> Self {
        Self::new(StatusCode::FORBIDDEN, msg)
    }
    fn unauthorized() -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "unauthorized")
    }
    fn internal(msg: impl Into<String>) -> Self {
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, msg)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(json!({ "error": self.message }))).into_response()
    }
}

type ApiResult<T> = Result<T, ApiError>;

fn lock_config(state: &AppState) -> Result<std::sync::MutexGuard<'_, Config>, ApiError> {
    state
        .config
        .lock()
        .map_err(|_| ApiError::internal("config lock"))
}

fn lock_store(state: &AppState) -> Result<std::sync::MutexGuard<'_, Store>, ApiError> {
    state
        .store
        .lock()
        .map_err(|_| ApiError::internal("store lock"))
}

fn bearer_ok(headers: &HeaderMap, token: &str) -> bool {
    if let Some(value) = headers.get(header::AUTHORIZATION) {
        if let Ok(s) = value.to_str() {
            if let Some(rest) = s.strip_prefix("Bearer ") {
                return rest == token;
            }
        }
    }
    if let Some(value) = headers.get("x-bdn-token") {
        if let Ok(s) = value.to_str() {
            return s == token;
        }
    }
    false
}

async fn require_auth(
    State(state): State<AppState>,
    req: Request<Body>,
    next: Next,
) -> Result<Response, ApiError> {
    let token = {
        let cfg = lock_config(&state)?;
        cfg.auth_token.clone()
    };
    if bearer_ok(req.headers(), &token) {
        Ok(next.run(req).await)
    } else {
        Err(ApiError::unauthorized())
    }
}

pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/api/health", get(health))
        .route("/api/login", post(login))
        .route("/api/session", get(session))
        .route("/api/config", get(get_config).put(put_config))
        .route("/api/modules", get(get_modules).put(put_modules))
        .route("/api/modules/:module", axum::routing::put(put_module))
        .route("/api/search", get(search))
        .route("/api/seed", post(seed))
        .route("/api/bi/dashboard", get(bi_dashboard))
        .route("/api/bi/export.csv", get(bi_export))
        .route("/api/cpm/summary", get(cpm_summary))
        .route("/api/hcm/payroll", get(hcm_payroll))
        .route("/api/hcm/clock", post(hcm_clock))
        .route("/api/scm/alerts", get(scm_alerts))
        .route("/api/itsm/tickets/:id/similar", get(similar_tickets))
        .route("/api/:module/:entity", get(list_records).post(create_record))
        .route(
            "/api/:module/:entity/:id",
            get(get_record).put(update_record).delete(delete_record),
        )
        .route_layer(middleware::from_fn_with_state(state.clone(), require_auth_public));

    Router::new()
        .route("/", get(web::index))
        .route("/index.html", get(web::index))
        .route("/app.js", get(web::app_js))
        .route("/styles.css", get(web::styles))
        .route("/i18n/es.json", get(web::i18n_es))
        .route("/i18n/en.json", get(web::i18n_en))
        .merge(api)
        .layer(CorsLayer::permissive())
        .with_state(state)
}

async fn require_auth_public(
    State(state): State<AppState>,
    req: Request<Body>,
    next: Next,
) -> Result<Response, ApiError> {
    let path = req.uri().path();
    if path == "/api/health" || path == "/api/login" {
        return Ok(next.run(req).await);
    }
    require_auth(State(state), req, next).await
}

async fn health() -> Json<Value> {
    Json(json!({
        "ok": true,
        "service": "bdn-suite",
        "engine": "bdn"
    }))
}

#[derive(Deserialize)]
struct LoginBody {
    user: String,
    token: String,
}

async fn login(State(state): State<AppState>, Json(body): Json<LoginBody>) -> ApiResult<Json<Value>> {
    let cfg = lock_config(&state)?;
    if body.user == cfg.admin_user && body.token == cfg.auth_token {
        Ok(Json(json!({
            "ok": true,
            "user": cfg.admin_user,
            "token": cfg.auth_token,
            "language": cfg.language,
            "company_name": cfg.company_name
        })))
    } else {
        Err(ApiError::unauthorized())
    }
}

async fn session(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let cfg = lock_config(&state)?;
    Ok(Json(json!({
        "user": cfg.admin_user,
        "language": cfg.language,
        "company_name": cfg.company_name,
        "enabled_modules": cfg.enabled_modules
    })))
}

async fn get_config(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let cfg = lock_config(&state)?;
    Ok(Json(json!({
        "bind_host": cfg.bind_host,
        "port": cfg.port,
        "data_dir": cfg.data_dir,
        "language": cfg.language,
        "company_name": cfg.company_name,
        "enabled_modules": cfg.enabled_modules,
        "admin_user": cfg.admin_user
    })))
}

#[derive(Deserialize)]
struct ConfigPatch {
    language: Option<String>,
    company_name: Option<String>,
    enabled_modules: Option<Vec<String>>,
}

async fn put_config(
    State(state): State<AppState>,
    Json(patch): Json<ConfigPatch>,
) -> ApiResult<Json<Value>> {
    let mut cfg = lock_config(&state)?;
    if let Some(lang) = patch.language {
        cfg.language = lang;
    }
    if let Some(name) = patch.company_name {
        cfg.company_name = name;
    }
    if let Some(mods) = patch.enabled_modules {
        cfg.enabled_modules = mods;
    }
    cfg.normalize();
    cfg.save(&state.config_path).map_err(ApiError::internal)?;
    Ok(Json(json!({
        "ok": true,
        "language": cfg.language,
        "company_name": cfg.company_name,
        "enabled_modules": cfg.enabled_modules
    })))
}

async fn get_modules(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let cfg = lock_config(&state)?;
    let catalog = module_catalog();
    let modules: Vec<Value> = catalog
        .into_iter()
        .map(|m| {
            json!({
                "id": m.id,
                "enabled": cfg.module_enabled(m.id),
                "entities": m.entities
            })
        })
        .collect();
    Ok(Json(json!({ "modules": modules })))
}

#[derive(Deserialize)]
struct ModulesBody {
    enabled_modules: Vec<String>,
}

async fn put_modules(
    State(state): State<AppState>,
    Json(body): Json<ModulesBody>,
) -> ApiResult<Json<Value>> {
    let mut cfg = lock_config(&state)?;
    cfg.enabled_modules = body.enabled_modules;
    cfg.normalize();
    cfg.save(&state.config_path).map_err(ApiError::internal)?;
    Ok(Json(json!({ "enabled_modules": cfg.enabled_modules })))
}

#[derive(Deserialize)]
struct ModuleToggle {
    enabled: bool,
}

async fn put_module(
    State(state): State<AppState>,
    Path(module): Path<String>,
    Json(body): Json<ModuleToggle>,
) -> ApiResult<Json<Value>> {
    let mut cfg = lock_config(&state)?;
    cfg.set_module(&module, body.enabled).map_err(ApiError::bad)?;
    cfg.save(&state.config_path).map_err(ApiError::internal)?;
    Ok(Json(json!({
        "module": module,
        "enabled": cfg.module_enabled(&module),
        "enabled_modules": cfg.enabled_modules
    })))
}

fn ensure_module(cfg: &Config, module: &str) -> ApiResult<()> {
    if !module_known(module) {
        return Err(ApiError::not_found("unknown module"));
    }
    if !cfg.module_enabled(module) {
        return Err(ApiError::forbidden("module disabled"));
    }
    Ok(())
}

fn ensure_entity(module: &str, entity: &str) -> ApiResult<()> {
    if entity_def(module, entity).is_none() {
        return Err(ApiError::not_found("unknown entity"));
    }
    Ok(())
}

async fn list_records(
    State(state): State<AppState>,
    Path((module, entity)): Path<(String, String)>,
    Query(q): Query<SearchQuery>,
) -> ApiResult<Json<Value>> {
    let cfg = lock_config(&state)?;
    ensure_module(&cfg, &module)?;
    ensure_entity(&module, &entity)?;
    let enabled = cfg.enabled_modules.clone();
    drop(cfg);
    let mut store = lock_store(&state)?;
    if let Some(query) = q.q.filter(|s| !s.trim().is_empty()) {
        let k = q.k.unwrap_or(20);
        let res = store
            .search(&query, k, Some(&module), Some(&entity), &enabled)
            .map_err(ApiError::internal)?;
        return Ok(Json(json!(res)));
    }
    let records = store.list(&module, &entity).map_err(ApiError::internal)?;
    Ok(Json(json!({ "records": records })))
}

async fn create_record(
    State(state): State<AppState>,
    Path((module, entity)): Path<(String, String)>,
    Json(body): Json<Value>,
) -> ApiResult<Json<Value>> {
    let cfg = lock_config(&state)?;
    ensure_module(&cfg, &module)?;
    ensure_entity(&module, &entity)?;
    drop(cfg);
    let data = body_map(body)?;
    let mut store = lock_store(&state)?;
    let rec = store
        .create(&module, &entity, data)
        .map_err(ApiError::bad)?;
    Ok(Json(json!(rec)))
}

async fn get_record(
    State(state): State<AppState>,
    Path((module, entity, id)): Path<(String, String, u32)>,
) -> ApiResult<Json<Value>> {
    let cfg = lock_config(&state)?;
    ensure_module(&cfg, &module)?;
    ensure_entity(&module, &entity)?;
    drop(cfg);
    let mut store = lock_store(&state)?;
    let rec = store.get(id).map_err(|_| ApiError::not_found("record not found"))?;
    if rec.module != module || rec.entity != entity {
        return Err(ApiError::not_found("record not found"));
    }
    Ok(Json(json!(rec)))
}

async fn update_record(
    State(state): State<AppState>,
    Path((module, entity, id)): Path<(String, String, u32)>,
    Json(body): Json<Value>,
) -> ApiResult<Json<Value>> {
    let cfg = lock_config(&state)?;
    ensure_module(&cfg, &module)?;
    ensure_entity(&module, &entity)?;
    drop(cfg);
    let data = body_map(body)?;
    let mut store = lock_store(&state)?;
    let rec = store
        .update(&module, &entity, id, data)
        .map_err(ApiError::bad)?;
    Ok(Json(json!(rec)))
}

async fn delete_record(
    State(state): State<AppState>,
    Path((module, entity, id)): Path<(String, String, u32)>,
) -> ApiResult<Json<Value>> {
    let cfg = lock_config(&state)?;
    ensure_module(&cfg, &module)?;
    ensure_entity(&module, &entity)?;
    drop(cfg);
    let mut store = lock_store(&state)?;
    store
        .delete(&module, &entity, id)
        .map_err(|_| ApiError::not_found("record not found"))?;
    Ok(Json(json!({ "ok": true, "id": id })))
}

fn body_map(body: Value) -> ApiResult<Map<String, Value>> {
    match body {
        Value::Object(mut map) => {
            if let Some(Value::Object(inner)) = map.remove("data") {
                return Ok(inner);
            }
            map.remove("id");
            map.remove("module");
            map.remove("entity");
            map.remove("search_text");
            Ok(map)
        }
        _ => Err(ApiError::bad("JSON object required")),
    }
}

#[derive(Deserialize)]
struct SearchQuery {
    q: Option<String>,
    k: Option<u32>,
    module: Option<String>,
}

async fn search(
    State(state): State<AppState>,
    Query(q): Query<SearchQuery>,
) -> ApiResult<Json<Value>> {
    let query = q.q.unwrap_or_default();
    if query.trim().is_empty() {
        return Err(ApiError::bad("missing q"));
    }
    let cfg = lock_config(&state)?;
    let enabled = cfg.enabled_modules.clone();
    drop(cfg);
    let mut store = lock_store(&state)?;
    let res = store
        .search(
            &query,
            q.k.unwrap_or(12),
            q.module.as_deref(),
            None,
            &enabled,
        )
        .map_err(ApiError::internal)?;
    Ok(Json(json!(res)))
}

#[derive(Deserialize)]
struct SeedBody {
    force: Option<bool>,
}

async fn seed(
    State(state): State<AppState>,
    body: Option<Json<SeedBody>>,
) -> ApiResult<Json<Value>> {
    let force = body.and_then(|b| b.force).unwrap_or(false);
    let mut store = lock_store(&state)?;
    let n = seed_demo(&mut store, force).map_err(ApiError::internal)?;
    Ok(Json(json!({ "ok": true, "inserted": n, "seeded": store.seeded() })))
}

async fn bi_dashboard(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let cfg = lock_config(&state)?;
    ensure_module(&cfg, "bi")?;
    let enabled = cfg.enabled_modules.clone();
    drop(cfg);
    let mut store = lock_store(&state)?;
    let dash = bi::dashboard(&mut store, &enabled).map_err(ApiError::internal)?;
    Ok(Json(json!(dash)))
}

async fn bi_export(State(state): State<AppState>) -> ApiResult<Response> {
    let cfg = lock_config(&state)?;
    ensure_module(&cfg, "bi")?;
    let enabled = cfg.enabled_modules.clone();
    drop(cfg);
    let mut store = lock_store(&state)?;
    let dash = bi::dashboard(&mut store, &enabled).map_err(ApiError::internal)?;
    let csv = bi::dashboard_csv(&dash);
    let mut res = Response::new(Body::from(csv));
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    res.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        header::HeaderValue::from_static("attachment; filename=\"bdn-suite-bi.csv\""),
    );
    Ok(res)
}

async fn cpm_summary(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let cfg = lock_config(&state)?;
    ensure_module(&cfg, "cpm")?;
    drop(cfg);
    let mut store = lock_store(&state)?;
    Ok(Json(bi::cpm_summary(&mut store).map_err(ApiError::internal)?))
}

async fn hcm_payroll(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let cfg = lock_config(&state)?;
    ensure_module(&cfg, "hcm")?;
    drop(cfg);
    let mut store = lock_store(&state)?;
    Ok(Json(bi::hcm_payroll(&mut store).map_err(ApiError::internal)?))
}

#[derive(Deserialize)]
struct ClockBody {
    employee: String,
    action: String,
    date: Option<String>,
    time: Option<String>,
}

async fn hcm_clock(
    State(state): State<AppState>,
    Json(body): Json<ClockBody>,
) -> ApiResult<Json<Value>> {
    let cfg = lock_config(&state)?;
    ensure_module(&cfg, "hcm")?;
    drop(cfg);
    let now = chrono::Local::now();
    let date = body
        .date
        .unwrap_or_else(|| now.format("%Y-%m-%d").to_string());
    let time = body
        .time
        .unwrap_or_else(|| now.format("%H:%M").to_string());
    let mut store = lock_store(&state)?;
    if body.action == "in" {
        let mut data = Map::new();
        data.insert("employee".into(), json!(body.employee));
        data.insert("date".into(), json!(date));
        data.insert("clock_in".into(), json!(time));
        data.insert("clock_out".into(), json!(""));
        data.insert("hours".into(), json!(0));
        data.insert("notes".into(), json!("clock-in"));
        let rec = store
            .create("hcm", "time_entries", data)
            .map_err(ApiError::bad)?;
        return Ok(Json(json!(rec)));
    }
    if body.action == "out" {
        let entries = store.list("hcm", "time_entries").map_err(ApiError::internal)?;
        let open = entries.into_iter().rev().find(|e| {
            e.data.get("employee").and_then(|v| v.as_str()) == Some(body.employee.as_str())
                && e.data
                    .get("clock_out")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .is_empty()
        });
        let Some(open) = open else {
            return Err(ApiError::bad("no open clock-in"));
        };
        let mut data = open.data.clone();
        data.insert("clock_out".into(), json!(time));
        let hours = hours_between(
            data.get("clock_in").and_then(|v| v.as_str()).unwrap_or("00:00"),
            &time,
        );
        data.insert("hours".into(), json!(hours));
        let rec = store
            .update("hcm", "time_entries", open.id, data)
            .map_err(ApiError::bad)?;
        return Ok(Json(json!(rec)));
    }
    Err(ApiError::bad("action must be in or out"))
}

fn hours_between(start: &str, end: &str) -> f64 {
    let parse = |s: &str| -> Option<f64> {
        let mut p = s.split(':');
        let h: f64 = p.next()?.parse().ok()?;
        let m: f64 = p.next()?.parse().ok()?;
        Some(h + m / 60.0)
    };
    match (parse(start), parse(end)) {
        (Some(a), Some(b)) if b >= a => ((b - a) * 100.0).round() / 100.0,
        _ => 0.0,
    }
}

async fn scm_alerts(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let cfg = lock_config(&state)?;
    ensure_module(&cfg, "scm")?;
    drop(cfg);
    let mut store = lock_store(&state)?;
    Ok(Json(bi::scm_alerts(&mut store).map_err(ApiError::internal)?))
}

async fn similar_tickets(
    State(state): State<AppState>,
    Path(id): Path<u32>,
    Query(q): Query<SearchQuery>,
) -> ApiResult<Json<Value>> {
    let cfg = lock_config(&state)?;
    ensure_module(&cfg, "itsm")?;
    drop(cfg);
    let mut store = lock_store(&state)?;
    let res = store
        .similar_resolved_tickets(id, q.k.unwrap_or(5))
        .map_err(ApiError::bad)?;
    Ok(Json(json!(res)))
}
