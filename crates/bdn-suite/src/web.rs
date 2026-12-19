use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};

const INDEX: &str = include_str!("../../../web/index.html");
const APP_JS: &str = include_str!("../../../web/app.js");
const STYLES: &str = include_str!("../../../web/styles.css");
const I18N_ES: &str = include_str!("../../../web/i18n/es.json");
const I18N_EN: &str = include_str!("../../../web/i18n/en.json");

fn asset(body: &'static str, mime: &'static str) -> Response {
    let mut res = (StatusCode::OK, body).into_response();
    res.headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    res.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-cache"),
    );
    res
}

pub async fn index() -> Response {
    asset(INDEX, "text/html; charset=utf-8")
}

pub async fn app_js() -> Response {
    asset(APP_JS, "application/javascript; charset=utf-8")
}

pub async fn styles() -> Response {
    asset(STYLES, "text/css; charset=utf-8")
}

pub async fn i18n_es() -> Response {
    asset(I18N_ES, "application/json; charset=utf-8")
}

pub async fn i18n_en() -> Response {
    asset(I18N_EN, "application/json; charset=utf-8")
}

pub fn i18n_es_raw() -> &'static str {
    I18N_ES
}

pub fn i18n_en_raw() -> &'static str {
    I18N_EN
}
