use axum::body::Body;
use axum::http::{Request, StatusCode};
use bdn_suite::api::AppState;
use bdn_suite::bi;
use bdn_suite::catalog::ALL_MODULES;
use bdn_suite::config::Config;
use bdn_suite::seed::seed_demo;
use bdn_suite::store::Store;
use bdn_suite::{app, boot};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tempfile::tempdir;
use tower::ServiceExt;

fn enabled() -> Vec<String> {
    ALL_MODULES.iter().map(|s| s.to_string()).collect()
}

fn sample(module: &str, entity: &str) -> serde_json::Map<String, Value> {
    let v = match (module, entity) {
        ("crm", "customers") => json!({"name":"Cliente Test","company":"Test SL","status":"active"}),
        ("crm", "leads") => json!({"name":"Lead Test","stage":"qualified","value":1200}),
        ("crm", "followups") => json!({"subject":"Llamada test","customer":"Test SL"}),
        ("erp", "invoices") => json!({"number":"F-T-1","client":"Test SL","subtotal":10.0,"vat":2.1,"total":12.1,"status":"paid"}),
        ("erp", "products") => json!({"sku":"SKU-T","name":"Producto test","price":9.5,"stock":3,"min_stock":5}),
        ("erp", "purchase_orders") => json!({"number":"PO-T","supplier":"Prov","total":40.0,"status":"open"}),
        ("cpm", "budgets") => json!({"department":"IT","period":"2026-Q4","planned":1000.0,"actual":800.0}),
        ("cpm", "reports") => json!({"title":"Informe test","period":"2026-Q4"}),
        ("hcm", "employees") => json!({"name":"Eva Test","role":"Analista","salary":3[REDACTED].0}),
        ("hcm", "time_entries") => json!({"employee":"Eva Test","date":"2026-12-18","hours":8}),
        ("hcm", "leave_requests") => json!({"employee":"Eva Test","leave_type":"vacation","status":"pending"}),
        ("bi", "snapshots") => json!({"title":"Snapshot test","period":"2026-12"}),
        ("pm", "projects") => json!({"name":"Proyecto test","status":"active"}),
        ("pm", "tasks") => json!({"title":"Tarea test","status":"todo","assignee":"Eva Test"}),
        ("scm", "warehouses") => json!({"name":"Almacén test","location":"Valencia"}),
        ("scm", "bins") => json!({"code":"A-01","warehouse":"Almacén test"}),
        ("scm", "movements") => json!({"sku":"SKU-T","direction":"in","qty":4}),
        ("scm", "shipments") => json!({"reference":"SH-T","destination":"Madrid","status":"preparing"}),
        ("itsm", "tickets") => json!({"title":"Ticket test impresora","priority":"high","status":"open","category":"hardware"}),
        _ => json!({}),
    };
    v.as_object().cloned().unwrap()
}

#[test]
fn crud_and_vector_search_cover_all_modules() {
    let dir = tempdir().unwrap();
    let mut store = Store::open(dir.path().join("suite.bdn")).unwrap();
    let ents = [
        ("crm", "customers"),
        ("crm", "leads"),
        ("crm", "followups"),
        ("erp", "invoices"),
        ("erp", "products"),
        ("erp", "purchase_orders"),
        ("cpm", "budgets"),
        ("cpm", "reports"),
        ("hcm", "employees"),
        ("hcm", "time_entries"),
        ("hcm", "leave_requests"),
        ("bi", "snapshots"),
        ("pm", "projects"),
        ("pm", "tasks"),
        ("scm", "warehouses"),
        ("scm", "bins"),
        ("scm", "movements"),
        ("scm", "shipments"),
        ("itsm", "tickets"),
    ];
    for (module, entity) in ents {
        let rec = store.create(module, entity, sample(module, entity)).unwrap();
        let listed = store.list(module, entity).unwrap();
        assert_eq!(listed.len(), 1, "{module}/{entity}");
        let mut updated = sample(module, entity);
        updated.insert("notes".into(), json!("updated"));
        store.update(module, entity, rec.id, updated).unwrap();
        let got = store.get(rec.id).unwrap();
        assert_eq!(got.data["notes"], "updated");
        let q = store
            .search(module, 5, Some(module), Some(entity), &enabled())
            .unwrap();
        assert!(
            q.hits.iter().any(|h| h.id == rec.id),
            "search missed {module}/{entity}"
        );
        store.delete(module, entity, rec.id).unwrap();
        assert!(store.list(module, entity).unwrap().is_empty());
    }
}

#[test]
fn seed_bi_and_similar_tickets() {
    let dir = tempdir().unwrap();
    let mut store = Store::open(dir.path().join("suite.bdn")).unwrap();
    let n = seed_demo(&mut store, false).unwrap();
    assert!(n > 20);
    let dash = bi::dashboard(&mut store, &enabled()).unwrap();
    assert!(dash.kpis.iter().any(|k| k.id == "revenue" && k.value > 0.0));
    assert!(dash.kpis.iter().any(|k| k.id == "pipeline" && k.value > 0.0));
    assert!(dash.kpis.iter().any(|k| k.id == "headcount" && k.value >= 4.0));
    assert!(dash.kpis.iter().any(|k| k.id == "open_tickets" && k.value >= 1.0));
    let csv = bi::dashboard_csv(&dash);
    assert!(csv.contains("revenue"));

    let tickets = store.list("itsm", "tickets").unwrap();
    let open = tickets
        .iter()
        .find(|t| t.data["title"].as_str().unwrap_or("").contains("Impresora de oficina"))
        .unwrap();
    let similar = store.similar_resolved_tickets(open.id, 3).unwrap();
    assert!(
        similar
            .hits
            .iter()
            .any(|h| h.title.to_lowercase().contains("impresora")),
        "expected a similar resolved printer ticket, got {:?}",
        similar.hits.iter().map(|h| &h.title).collect::<Vec<_>>()
    );

    let global = store
        .search("Norte Logística", 8, None, None, &enabled())
        .unwrap();
    assert!(!global.hits.is_empty());
    assert!(global.latency_us < 5_000_000);
}

async fn json_body(res: axum::response::Response) -> Value {
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap_or(json!({}))
}

#[tokio::test]
async fn http_api_crud_toggle_and_search() {
    let dir = tempdir().unwrap();
    let cfg_path = dir.path().join("bdn-suite.toml");
    let mut cfg = Config::default();
    cfg.data_dir = dir.path().join("data").display().to_string();
    cfg.auth_token = "test-token".into();
    cfg.save(&cfg_path).unwrap();
    let (state, _) = boot(&cfg_path, false).unwrap();
    let app = app(state);

    let health = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(health.status(), StatusCode::OK);

    let unauth = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/crm/customers")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    let ticket = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/itsm/tickets")
                .header("authorization", "Bearer test-token")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"title":"API ticket title","priority":"low","status":"open"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ticket.status(), StatusCode::OK);
    let ticket = json_body(ticket).await;
    assert_eq!(ticket["data"]["title"], "API ticket title");

    let created = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/crm/customers")
                .header("authorization", "Bearer test-token")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"name":"API Customer","company":"HTTP SL"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::OK);
    let created = json_body(created).await;
    let id = created["id"].as_u64().unwrap();

    let listed = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/crm/customers")
                .header("authorization", "Bearer test-token")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let listed = json_body(listed).await;
    assert_eq!(listed["records"].as_array().unwrap().len(), 1);

    let search = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/search?q=API%20Customer&k=5")
                .header("authorization", "Bearer test-token")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let search = json_body(search).await;
    assert!(search["hits"].as_array().unwrap().iter().any(|h| h["id"] == id));
    assert!(search["latency_us"].as_u64().is_some());

    let toggle = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/modules/crm")
                .header("authorization", "Bearer test-token")
                .header("content-type", "application/json")
                .body(Body::from(json!({"enabled":false}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(toggle.status(), StatusCode::OK);
    let disabled = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/crm/customers")
                .header("authorization", "Bearer test-token")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(disabled.status(), StatusCode::FORBIDDEN);

    let reloaded = Config::load(&cfg_path).unwrap();
    assert!(!reloaded.module_enabled("crm"));

    let _ = id;
}

#[tokio::test]
async fn disabled_module_is_hidden_from_global_search() {
    let dir = tempdir().unwrap();
    let cfg_path = dir.path().join("bdn-suite.toml");
    let mut cfg = Config::default();
    cfg.data_dir = dir.path().join("data").display().to_string();
    cfg.save(&cfg_path).unwrap();
    let store = Store::open(cfg.db_path()).unwrap();
    let state = AppState::new(cfg_path.clone(), cfg, store);
    {
        let mut s = state.store.lock().unwrap();
        s.create(
            "crm",
            "customers",
            json!({"name":"Hidden Customer"}).as_object().cloned().unwrap(),
        )
        .unwrap();
    }
    {
        let mut c = state.config.lock().unwrap();
        c.set_module("crm", false).unwrap();
    }
    let app = app(state);
    let search = app
        .oneshot(
            Request::builder()
                .uri("/api/search?q=Hidden%20Customer")
                .header("authorization", "Bearer bdn-suite-dev-token")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let search = json_body(search).await;
    assert!(search["hits"].as_array().unwrap().is_empty());
}
