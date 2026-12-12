//! Interithm Support API device protocol: Ed25519 request signing,
//! enrolment and heartbeat. Kept free of RustDesk internals so it can be
//! tested on its own. Interithm addition (AGPL-3.0), see INTERITHM.md.
//!
//! Signed string (see support-platform/api/README.md):
//!   METHOD \n PATH?QUERY \n TIMESTAMP \n NONCE \n hex(sha256(body))

use hbb_common::{
    base64::{
        engine::general_purpose::{STANDARD as B64, URL_SAFE_NO_PAD},
        Engine as _,
    },
    serde_json::{self, json, Value},
    sha2::{Digest, Sha256},
    sodiumoxide::crypto::sign,
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub struct DeviceKey {
    public: sign::PublicKey,
    secret: sign::SecretKey,
}

impl DeviceKey {
    pub fn generate() -> Self {
        let (public, secret) = sign::gen_keypair();
        Self { public, secret }
    }

    pub fn from_secret_bytes(bytes: &[u8]) -> Option<Self> {
        let secret = sign::SecretKey::from_slice(bytes)?;
        let public = secret.public_key();
        Some(Self { public, secret })
    }

    pub fn secret_bytes(&self) -> &[u8] {
        &self.secret.0
    }

    /// Raw 32-byte public key, base64.
    pub fn public_b64(&self) -> String {
        B64.encode(self.public.0)
    }

    fn sign_b64(&self, msg: &[u8]) -> String {
        B64.encode(sign::sign_detached(msg, &self.secret).to_bytes())
    }
}

pub fn signing_string(method: &str, path_and_query: &str, ts: u64, nonce: &str, body: &[u8]) -> String {
    let digest = Sha256::digest(body);
    let hex: String = digest.iter().map(|b| format!("{:02x}", b)).collect();
    format!("{method}\n{path_and_query}\n{ts}\n{nonce}\n{hex}")
}

fn new_nonce() -> String {
    URL_SAFE_NO_PAD.encode(hbb_common::sodiumoxide::randombytes::randombytes(18))
}

/// What the computer reports. Never POS data: only these fields.
#[derive(Clone, Debug)]
pub struct DeviceInfo {
    pub device_name: String,
    pub rustdesk_id: String,
    pub os: String,
    pub app_version: String,
}

#[derive(Debug)]
pub enum CallError {
    /// HTTP error with the API's `error` code.
    Api(u16, String),
    /// Could not reach the API or read its answer.
    Network(String),
}

impl std::fmt::Display for CallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CallError::Api(s, c) => write!(f, "API {s} {c}"),
            CallError::Network(e) => write!(f, "network: {e}"),
        }
    }
}

pub struct Api {
    base: String,
    client: reqwest::blocking::Client,
}

impl Api {
    pub fn new(base: &str, client: reqwest::blocking::Client) -> Self {
        Self { base: base.trim_end_matches('/').to_owned(), client }
    }

    fn call(&self, path: &str, device_id: Option<&str>, key: &DeviceKey, body: &Value) -> Result<Value, CallError> {
        let body = serde_json::to_vec(body).map_err(|e| CallError::Network(e.to_string()))?;
        let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or_default();
        let nonce = new_nonce();
        let sig = key.sign_b64(signing_string("POST", path, ts, &nonce, &body).as_bytes());
        let mut req = self
            .client
            .post(format!("{}{}", self.base, path))
            .timeout(Duration::from_secs(20))
            .header("content-type", "application/json")
            .header("x-timestamp", ts.to_string())
            .header("x-nonce", nonce)
            .header("x-signature", sig);
        if let Some(id) = device_id {
            req = req.header("x-device-id", id);
        }
        let res = req.body(body).send().map_err(|e| CallError::Network(e.to_string()))?;
        let status = res.status().as_u16();
        let text = res.text().map_err(|e| CallError::Network(e.to_string()))?;
        let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if (200..300).contains(&status) {
            Ok(value)
        } else {
            let code = value.get("error").and_then(Value::as_str).unwrap_or("error").to_owned();
            Err(CallError::Api(status, code))
        }
    }

    /// First start: registers this key as a new, unassigned computer.
    pub fn register(&self, key: &DeviceKey, info: &DeviceInfo) -> Result<Answer, CallError> {
        let v = self.call(
            "/v1/device/register",
            None,
            key,
            &json!({
                "publicKey": key.public_b64(),
                "deviceName": info.device_name,
                "rustdeskId": info.rustdesk_id,
                "os": info.os,
                "appVersion": info.app_version,
            }),
        )?;
        Answer::parse(&v, true)
    }

    pub fn heartbeat(&self, device_id: &str, key: &DeviceKey, info: &DeviceInfo) -> Result<Answer, CallError> {
        let v = self.call(
            "/v1/device/heartbeat",
            Some(device_id),
            key,
            &json!({ "rustdeskId": info.rustdesk_id, "os": info.os, "appVersion": info.app_version }),
        )?;
        Answer::parse(&v, false)
    }
}

impl Api {
    /// Sends queued session events; `events` is a JSON array.
    pub fn session_events(&self, device_id: &str, key: &DeviceKey, events: Value) -> Result<(), CallError> {
        self.call("/v1/device/session-events", Some(device_id), key, &json!({ "events": events })).map(|_| ())
    }
}

#[derive(Debug, Clone)]
pub struct Answer {
    /// Set on registration only.
    pub device_id: Option<String>,
    /// Assigned to a business by a technician.
    pub assigned: bool,
    pub active: bool,
    pub business_name: String,
    pub product: String,
    pub heartbeat_interval_sec: u64,
    /// Heartbeat only: sessions the API still considers open.
    pub open_sessions: Option<Vec<String>>,
}

impl Answer {
    fn parse(v: &Value, enroll: bool) -> Result<Self, CallError> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
        let device_id = s("deviceId");
        if enroll && device_id.is_none() {
            return Err(CallError::Network("bad registration answer".into()));
        }
        Ok(Self {
            device_id,
            assigned: v.get("assigned").and_then(Value::as_bool).unwrap_or(false),
            active: v.get("active").and_then(Value::as_bool).unwrap_or(true),
            business_name: s("businessName").unwrap_or_default(),
            product: s("product").unwrap_or_default(),
            heartbeat_interval_sec: v
                .get("heartbeatIntervalSec")
                .and_then(Value::as_u64)
                .unwrap_or(60)
                .clamp(15, 3600),
            open_sessions: v.get("openSessions").and_then(Value::as_array).map(|a| {
                a.iter().filter_map(Value::as_str).map(str::to_owned).collect()
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signing_string_matches_api_format() {
        let s = signing_string("POST", "/v1/device/heartbeat", 1700000000, "abc", b"{}");
        assert_eq!(
            s,
            "POST\n/v1/device/heartbeat\n1700000000\nabc\n44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a"
        );
    }

    #[test]
    fn key_roundtrip() {
        let k = DeviceKey::generate();
        let k2 = DeviceKey::from_secret_bytes(k.secret_bytes()).unwrap();
        assert_eq!(k.public_b64(), k2.public_b64());
        assert_eq!(B64.decode(k.public_b64()).unwrap().len(), 32);
    }
}
