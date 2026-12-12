//! Technician app sign-in to the Interithm Support API. The session token is
//! kept DPAPI-protected in the local config; the app's screens call the API
//! through `call`, which adds the token as a bearer token. Every answer is
//! JSON `{"status": <http status>, "body": <api json>}`; status 0 means the API
//! could not be reached. Interithm addition (AGPL-3.0), see INTERITHM.md.

use super::{agent, secret_store};
use hbb_common::{
    base64::{engine::general_purpose::STANDARD as B64, Engine as _},
    config::LocalConfig,
    log,
    serde_json::{self, json, Value},
};
use std::time::Duration;

const OPTION_TOKEN: &str = "interithm-tech-session";
const OPTION_NAME: &str = "interithm-tech-name";

fn token() -> Option<String> {
    let v = LocalConfig::get_option(OPTION_TOKEN);
    let enc = B64.decode(v).ok()?;
    let raw = secret_store::unprotect(&enc).ok()?;
    String::from_utf8(raw).ok().filter(|t| !t.is_empty())
}

fn store(token: &str, name: &str) {
    match secret_store::protect(token.as_bytes()) {
        Ok(p) => LocalConfig::set_option(OPTION_TOKEN.to_owned(), B64.encode(p)),
        Err(e) => log::error!("interithm: cannot protect sign-in token: {e}"),
    }
    LocalConfig::set_option(OPTION_NAME.to_owned(), name.to_owned());
}

fn forget() {
    LocalConfig::set_option(OPTION_TOKEN.to_owned(), String::new());
    LocalConfig::set_option(OPTION_NAME.to_owned(), String::new());
}

fn answer(status: u16, body: Value) -> String {
    json!({ "status": status, "body": body }).to_string()
}

fn request(method: &str, path: &str, body: Option<&str>, bearer: Option<&str>) -> String {
    let Some(base) = agent::api_url() else {
        return answer(0, json!({ "error": "not_configured" }));
    };
    let url = format!("{}{}", base.trim_end_matches('/'), path);
    let client = match agent::http_client(&url) {
        Ok(c) => c,
        Err(e) => return answer(0, json!({ "error": "network", "message": e.to_string() })),
    };
    let m = match method {
        "GET" => reqwest::Method::GET,
        "POST" => reqwest::Method::POST,
        "PATCH" => reqwest::Method::PATCH,
        "DELETE" => reqwest::Method::DELETE,
        _ => return answer(0, json!({ "error": "bad_method" })),
    };
    let mut req = client.request(m, &url).timeout(Duration::from_secs(20));
    if let Some(t) = bearer {
        req = req.header("authorization", format!("Bearer {t}"));
    }
    if let Some(b) = body.filter(|b| !b.is_empty()) {
        req = req.header("content-type", "application/json").body(b.to_owned());
    }
    match req.send() {
        Ok(res) => {
            let status = res.status().as_u16();
            let text = res.text().unwrap_or_default();
            answer(status, serde_json::from_str(&text).unwrap_or(Value::Null))
        }
        Err(e) => {
            log::warn!("interithm: API request failed: {e}");
            answer(0, json!({ "error": "network" }))
        }
    }
}

/// `{"signedIn": bool, "displayName": "..."}` from local state only.
pub fn status() -> String {
    json!({
        "signedIn": token().is_some(),
        "displayName": LocalConfig::get_option(OPTION_NAME),
    })
    .to_string()
}

/// Password step. On success the token is stored; the answer's body says
/// whether an authenticator code is still needed (`mfa`).
pub fn login(email: &str, password: &str) -> String {
    let body = json!({ "email": email, "password": password, "client": "app" }).to_string();
    let out = request("POST", "/v1/auth/login", Some(&body), None);
    if let Ok(v) = serde_json::from_str::<Value>(&out) {
        if v["status"] == 200 {
            let t = v["body"]["token"].as_str().unwrap_or_default();
            let name = v["body"]["displayName"].as_str().unwrap_or_default();
            if !t.is_empty() {
                store(t, name);
            }
            // The token never goes back to the UI.
            return answer(200, json!({ "mfa": v["body"]["mfa"], "displayName": name }));
        }
    }
    out
}

pub fn logout() -> String {
    let out = match token() {
        Some(t) => request("POST", "/v1/auth/logout", None, Some(&t)),
        None => answer(200, json!({ "ok": true })),
    };
    forget();
    out
}

/// Authorized API call for the app's screens. Only `/v1/` paths, never the
/// device endpoints. A rejected session signs the app out.
pub fn call(method: &str, path: &str, body: &str) -> String {
    if !path.starts_with("/v1/") || path.starts_with("/v1/device/") || path.contains("..") {
        return answer(0, json!({ "error": "bad_path" }));
    }
    let Some(t) = token() else {
        return answer(401, json!({ "error": "not_authenticated" }));
    };
    let out = request(method, path, Some(body), Some(&t));
    if let Ok(v) = serde_json::from_str::<Value>(&out) {
        if v["status"] == 401 && v["body"]["error"] == "not_authenticated" {
            forget();
        }
    }
    out
}
