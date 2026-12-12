//! Interithm device agent. Runs in the service ("--server") process of the
//! customer edition: on first start registers the computer by itself (a new
//! key, no business), keeps the key DPAPI-protected, sends heartbeats, and
//! tells the connection layer whether incoming connections are allowed. The
//! computer waits unassigned until a technician assigns it to a business in
//! the portal. Interithm addition (AGPL-3.0).
//!
//! The UI talks to it over the existing IPC config channel:
//!   get "interithm-status"  -> JSON Status

use super::{
    protocol::{Answer, Api, CallError, DeviceInfo, DeviceKey},
    secret_store,
};
use serde_derive::{Deserialize, Serialize};
use hbb_common::{
    base64::{engine::general_purpose::STANDARD as B64, Engine as _},
    config::Config,
    log,

    serde_json, ResultType,
};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

const API_URL: Option<&str> = option_env!("INTERITHM_API_URL");
const STORE_FILE: &str = "InterithmDevice.json";
const MAX_BACKOFF_SEC: u64 = 300;

pub fn api_url() -> Option<&'static str> {
    API_URL.map(str::trim).filter(|s| !s.is_empty())
}

/// The agent runs, and the gate applies, only in customer builds that know the API.
pub fn is_enabled() -> bool {
    api_url().is_some() && super::is_customer_edition()
}

#[derive(Serialize, Deserialize, Default)]
struct Stored {
    device_id: String,
    /// base64 of the DPAPI-protected Ed25519 secret key.
    key: String,
    business_name: String,
    product: String,
    active: bool,
    #[serde(default)]
    assigned: bool,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub enabled: bool,
    /// Registered with the API (has a device key).
    pub enrolled: bool,
    /// A technician assigned this computer to a business.
    pub assigned: bool,
    /// The number the customer tells the technician (the RustDesk ID).
    pub support_id: String,
    pub active: bool,
    pub business_name: String,
    pub product: String,
    /// Last registration error code for the UI: network, storage, ...
    pub error: String,
    /// The API answered the last heartbeat.
    pub connected: bool,
    /// Active support session: technician name, and whether connected now.
    pub session_technician: String,
    pub session_connected: bool,
    /// No answer from the API for OFFLINE_NOTICE (the UI shows a notice).
    pub api_unreachable: bool,
}

lazy_static::lazy_static! {
    static ref STATUS: Mutex<Status> = Mutex::new(Status::default());
    static ref DEVICE_ID: Mutex<Option<String>> = Mutex::new(None);
    static ref EVENTS: Mutex<Vec<serde_json::Value>> = Mutex::new(Vec::new());
    static ref LAST_API_OK: Mutex<Instant> = Mutex::new(Instant::now());
    /// Last time the customer app (main window or tray badge) asked for the status.
    static ref LAST_APP_POLL: Mutex<Option<Instant>> = Mutex::new(None);
}

const OFFLINE_NOTICE: Duration = Duration::from_secs(180);
/// The app polls every 2 s; this long without a poll means it was closed or killed.
const APP_GONE: Duration = Duration::from_secs(20);
/// Heartbeat interval while a support session is open, so an End from the
/// portal reaches the computer within seconds (API limit: 10 a minute).
const SESSION_HEARTBEAT_SEC: u64 = 10;

/// The customer app has polled before and stopped polling.
fn app_gone() -> bool {
    LAST_APP_POLL.lock().unwrap().map_or(false, |t| t.elapsed() > APP_GONE)
}

const MAX_QUEUED_EVENTS: usize = 200;

pub fn device_id() -> Option<String> {
    DEVICE_ID.lock().unwrap().clone()
}

/// The API answered recently (used for the offline reconnect rule).
pub fn api_reachable() -> bool {
    STATUS.lock().unwrap().connected
}

/// Session events are queued with their own time and sent when the API is reachable.
pub fn queue_event(session_id: &str, kind: &str, detail: Option<&str>) {
    let mut e = serde_json::json!({
        "sessionId": session_id,
        "type": kind,
        "at": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
    });
    if let Some(d) = detail {
        e["detail"] = d.into();
    }
    let mut q = EVENTS.lock().unwrap();
    if q.len() >= MAX_QUEUED_EVENTS {
        q.remove(0);
    }
    q.push(e);
}

fn flush_events(api: &Api, device_id: &str, key: &DeviceKey) {
    let batch: Vec<_> = {
        let q = EVENTS.lock().unwrap();
        q.iter().take(50).cloned().collect()
    };
    if batch.is_empty() {
        return;
    }
    let n = batch.len();
    match api.session_events(device_id, key, serde_json::Value::Array(batch)) {
        // Sent, or refused for good (4xx): either way do not resend.
        Ok(()) | Err(CallError::Api(400..=499, _)) => {
            EVENTS.lock().unwrap().drain(..n);
        }
        Err(e) => {
            log::debug!("interithm: events not sent yet: {e}");
            STATUS.lock().unwrap().connected = false;
        }
    }
}

/// Called by the connection layer before a login is processed.
/// Returns the reason to refuse, or None to continue.
pub fn connection_refusal() -> Option<&'static str> {
    if !is_enabled() {
        return None;
    }
    let s = STATUS.lock().unwrap();
    if !s.enrolled {
        Some("This computer is not registered with Interithm Support yet.")
    } else if !s.assigned {
        Some("This computer is not assigned to a business yet. Assign it in the Interithm Support portal first.")
    } else if !s.active {
        Some("Remote support is turned off for this computer. Please contact Interithm Support.")
    } else if app_gone() {
        Some("Interithm Remote Support is not open on this computer. Please ask the customer to open it.")
    } else {
        None
    }
}

pub fn status_json() -> String {
    *LAST_APP_POLL.lock().unwrap() = Some(Instant::now());
    let mut s = STATUS.lock().unwrap().clone();
    s.support_id = Config::get_id();
    s.api_unreachable = !s.connected && LAST_API_OK.lock().unwrap().elapsed() > OFFLINE_NOTICE;
    if let Some((name, live)) = super::grants::current() {
        s.session_technician = name;
        s.session_connected = live;
    }
    serde_json::to_string(&s).unwrap_or_default()
}

fn store_path() -> std::path::PathBuf {
    Config::path(STORE_FILE)
}

fn load() -> Option<(Stored, DeviceKey)> {
    let text = std::fs::read_to_string(store_path()).ok()?;
    let stored: Stored = serde_json::from_str(&text).ok()?;
    let protected = B64.decode(&stored.key).ok()?;
    let secret = match secret_store::unprotect(&protected) {
        Ok(s) => s,
        Err(e) => {
            log::error!("interithm: cannot unprotect device key: {e}");
            return None;
        }
    };
    let key = DeviceKey::from_secret_bytes(&secret)?;
    Some((stored, key))
}

fn save(stored: &Stored) -> ResultType<()> {
    let path = store_path();
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(stored)?)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

fn forget() {
    std::fs::remove_file(store_path()).ok();
    *DEVICE_ID.lock().unwrap() = None;
    let mut s = STATUS.lock().unwrap();
    s.enrolled = false;
    s.assigned = false;
    s.active = false;
    s.business_name.clear();
    s.product.clear();
}

fn device_info() -> DeviceInfo {
    use hbb_common::sysinfo::System;
    DeviceInfo {
        device_name: crate::common::hostname(),
        rustdesk_id: Config::get_id(),
        os: System::new().long_os_version().unwrap_or_else(|| std::env::consts::OS.to_owned()),
        app_version: crate::VERSION.to_owned(),
    }
}

pub(crate) fn http_client(url: &str) -> ResultType<reqwest::blocking::Client> {
    if url.starts_with("https://") {
        return crate::hbbs_http::create_http_client_with_url_strict(url);
    }
    // Plain HTTP only for a local test API.
    let host = url::Url::parse(url)?.host_str().unwrap_or_default().to_owned();
    if host == "127.0.0.1" || host == "localhost" {
        return Ok(reqwest::blocking::Client::builder().build()?);
    }
    hbb_common::bail!("Interithm API must use HTTPS: {url}")
}

fn apply_answer(stored: &mut Stored, a: &Answer) {
    stored.active = a.active;
    stored.assigned = a.assigned;
    stored.business_name = a.business_name.clone();
    stored.product = a.product.clone();
    let mut s = STATUS.lock().unwrap();
    s.enrolled = true;
    s.assigned = a.assigned;
    s.active = a.active;
    s.business_name = a.business_name.clone();
    s.product = a.product.clone();
    s.connected = true;
    *LAST_API_OK.lock().unwrap() = Instant::now();
}

/// Start once, in the service process. Loads saved state synchronously so the
/// connection gate is correct before the first connection arrives.
pub fn start() {
    if !is_enabled() {
        return;
    }
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let saved = load();
        {
            let mut s = STATUS.lock().unwrap();
            s.enabled = true;
            if let Some((stored, _)) = &saved {
                *DEVICE_ID.lock().unwrap() = Some(stored.device_id.clone());
                s.enrolled = true;
                // Last known state; refreshed by the first heartbeat.
                s.assigned = stored.assigned;
                s.active = stored.active;
                s.business_name = stored.business_name.clone();
                s.product = stored.product.clone();
            }
        }
        std::thread::spawn(move || run(saved));
    });
}

fn run(mut saved: Option<(Stored, DeviceKey)>) {
    let url = api_url().unwrap_or_default();
    let api = match http_client(url) {
        Ok(c) => Api::new(url, c),
        Err(e) => {
            log::error!("interithm: {e}");
            return;
        }
    };
    let mut next_heartbeat = Instant::now();
    let mut interval = 60u64;
    let mut backoff = 0u64;
    loop {
        if saved.is_none() && Instant::now() >= next_heartbeat {
            // First start, or the device was removed in the portal: register again.
            saved = register(&api);
            let wait = if saved.is_some() {
                backoff = 0;
                SESSION_HEARTBEAT_SEC
            } else {
                backoff = (backoff.max(15) * 2).min(MAX_BACKOFF_SEC);
                backoff
            };
            next_heartbeat = Instant::now() + Duration::from_secs(wait);
            continue;
        }
        super::grants::tick();
        if app_gone() {
            super::grants::end_on_app_exit();
        }
        if super::grants::current().is_some() && STATUS.lock().unwrap().connected {
            next_heartbeat = next_heartbeat.min(Instant::now() + Duration::from_secs(SESSION_HEARTBEAT_SEC));
        }
        if let Some((stored, key)) = saved.as_ref() {
            if STATUS.lock().unwrap().connected {
                flush_events(&api, &stored.device_id, key);
            }
        }
        if Instant::now() >= next_heartbeat {
            if let Some((stored, key)) = saved.as_mut() {
                let wait = match api.heartbeat(&stored.device_id, key, &device_info()) {
                    Ok(a) => {
                        let changed = a.active != stored.active || a.assigned != stored.assigned || a.business_name != stored.business_name;
                        apply_answer(stored, &a);
                        if let Some(open) = &a.open_sessions {
                            super::grants::retain_open(open);
                        }
                        if changed {
                            hbb_common::allow_err!(save(stored));
                        }
                        interval = a.heartbeat_interval_sec;
                        backoff = 0;
                        if super::grants::current().is_some() || !a.assigned {
                            // Open session: End reaches us fast. Unassigned: the
                            // technician is assigning it right now, on the phone.
                            SESSION_HEARTBEAT_SEC
                        } else {
                            jitter(interval)
                        }
                    }
                    Err(CallError::Api(401, code)) if code == "unknown_device" => {
                        log::warn!("interithm: device was removed; registering again");
                        forget();
                        saved = None;
                        next_heartbeat = Instant::now();
                        continue;
                    }
                    Err(e) => {
                        log::warn!("interithm: heartbeat failed: {e}");
                        STATUS.lock().unwrap().connected = false;
                        backoff = (backoff.max(interval / 2) * 2).min(MAX_BACKOFF_SEC);
                        backoff
                    }
                };
                next_heartbeat = Instant::now() + Duration::from_secs(wait);
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn jitter(interval: u64) -> u64 {
    let r = hbb_common::rand::random::<u64>() % 21;
    (interval + r).saturating_sub(10).max(5)
}

fn register(api: &Api) -> Option<(Stored, DeviceKey)> {
    let info = device_info();
    if info.rustdesk_id.is_empty() {
        return None; // No ID yet; try again shortly.
    }
    let key = DeviceKey::generate();
    let result = api.register(&key, &info);
    let mut s = STATUS.lock().unwrap();
    match result {
        Ok(a) => {
            s.error.clear();
            drop(s);
            let protected = match secret_store::protect(key.secret_bytes()) {
                Ok(p) => p,
                Err(e) => {
                    log::error!("interithm: cannot protect key: {e}");
                    STATUS.lock().unwrap().error = "storage".into();
                    return None;
                }
            };
            let mut stored = Stored {
                device_id: a.device_id.clone().unwrap_or_default(),
                key: B64.encode(protected),
                ..Default::default()
            };
            apply_answer(&mut stored, &a);
            if let Err(e) = save(&stored) {
                log::error!("interithm: cannot save device: {e}");
                forget();
                STATUS.lock().unwrap().error = "storage".into();
                return None;
            }
            *DEVICE_ID.lock().unwrap() = Some(stored.device_id.clone());
            log::info!("interithm: registered as device {}", stored.device_id);
            Some((stored, key))
        }
        Err(CallError::Api(status, code)) => {
            log::warn!("interithm: registration refused: {status} {code}");
            s.error = code;
            None
        }
        Err(CallError::Network(e)) => {
            log::warn!("interithm: registration failed: {e}");
            s.error = "network".into();
            None
        }
    }
}
