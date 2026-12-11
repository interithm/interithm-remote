//! Connection tickets issued by the Interithm Support API (EdDSA JWS) and
//! the reconnect proof. Pure functions, tested on their own.
//! Interithm addition (AGPL-3.0), see INTERITHM.md.

use hbb_common::{
    base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _},
    serde_json::{self, Value},
    sha2::{Digest, Sha256},
    sodiumoxide::{crypto::sign, utils::memcmp},
};

/// Accepted clock difference between the API server and this computer.
const CLOCK_SKEW_SEC: u64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Initial,
    Reconnect,
}

#[derive(Debug, Clone)]
pub struct Claims {
    pub sid: String,
    pub dev: String,
    pub rid: String,
    pub tech: String,
    pub tech_name: String,
    pub kind: Kind,
    pub jti: String,
    pub exp: u64,
}

pub fn verify(ticket: &str, public_key: &[u8], now: u64) -> Result<Claims, &'static str> {
    let mut parts = ticket.split('.');
    let (Some(h), Some(p), Some(s), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else {
        return Err("malformed");
    };
    let header: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(h).map_err(|_| "malformed")?).map_err(|_| "malformed")?;
    if header.get("alg").and_then(Value::as_str) != Some("EdDSA") {
        return Err("bad_alg");
    }
    let sig = URL_SAFE_NO_PAD.decode(s).map_err(|_| "malformed")?;
    let sig = sign::Signature::from_bytes(&sig).map_err(|_| "malformed")?;
    let pk = sign::PublicKey::from_slice(public_key).ok_or("no_key")?;
    if !sign::verify_detached(&sig, format!("{h}.{p}").as_bytes(), &pk) {
        return Err("bad_signature");
    }
    let c: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(p).map_err(|_| "malformed")?).map_err(|_| "malformed")?;
    let text = |k: &str| c.get(k).and_then(Value::as_str).map(str::to_owned).ok_or("malformed");
    if c.get("aud").and_then(Value::as_str) != Some("interithm-remote") {
        return Err("bad_audience");
    }
    let exp = c.get("exp").and_then(Value::as_u64).ok_or("malformed")?;
    let iat = c.get("iat").and_then(Value::as_u64).ok_or("malformed")?;
    if now > exp + CLOCK_SKEW_SEC || iat > now + CLOCK_SKEW_SEC {
        return Err("expired");
    }
    let kind = match text("kind")?.as_str() {
        "initial" => Kind::Initial,
        "reconnect" => Kind::Reconnect,
        _ => return Err("malformed"),
    };
    Ok(Claims {
        sid: text("sid")?,
        dev: text("dev")?,
        rid: text("rid")?,
        tech: text("tech")?,
        tech_name: text("tech_name")?,
        kind,
        jti: text("jti")?,
        exp,
    })
}

pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let (mut ipad, mut opad) = ([0x36u8; 64], [0x5cu8; 64]);
    for i in 0..64 {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let inner = Sha256::new().chain_update(ipad).chain_update(msg).finalize();
    Sha256::new().chain_update(opad).chain_update(inner).finalize().into()
}

/// Proof that the connecting technician PC holds the session's reconnect secret.
/// Bound to this connection's challenge, so it cannot be replayed.
pub fn reconnect_proof(secret: &[u8], challenge: &str) -> [u8; 32] {
    hmac_sha256(secret, format!("interithm-reconnect:{challenge}").as_bytes())
}

pub fn proof_matches(secret: &[u8], challenge: &str, proof: &[u8]) -> bool {
    proof.len() == 32 && memcmp(&reconnect_proof(secret, challenge), proof)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hbb_common::base64::engine::general_purpose::STANDARD;

    fn make(sk: &sign::SecretKey, claims: &str) -> String {
        let h = URL_SAFE_NO_PAD.encode(r#"{"alg":"EdDSA","typ":"JWT"}"#);
        let p = URL_SAFE_NO_PAD.encode(claims);
        let s = URL_SAFE_NO_PAD.encode(sign::sign_detached(format!("{h}.{p}").as_bytes(), sk).to_bytes());
        format!("{h}.{p}.{s}")
    }

    const CLAIMS: &str = r#"{"aud":"interithm-remote","sid":"s1","dev":"d1","rid":"123456789","tech":"t1","tech_name":"Ann","kind":"initial","jti":"j1","iat":1000,"exp":1090}"#;

    #[test]
    fn accepts_valid_and_rejects_tampered_foreign_or_expired() {
        let (pk, sk) = sign::gen_keypair();
        let t = make(&sk, CLAIMS);
        let c = verify(&t, &pk.0, 1010).unwrap();
        assert_eq!((c.sid.as_str(), c.tech_name.as_str(), c.kind), ("s1", "Ann", Kind::Initial));
        assert_eq!(verify(&t, &pk.0, 1200).unwrap_err(), "expired");
        let (other_pk, _) = sign::gen_keypair();
        assert_eq!(verify(&t, &other_pk.0, 1010).unwrap_err(), "bad_signature");
        let parts: Vec<&str> = t.split('.').collect();
        let forged = URL_SAFE_NO_PAD.encode(CLAIMS.replace("Ann", "Eve"));
        assert_eq!(verify(&format!("{}.{}.{}", parts[0], forged, parts[2]), &pk.0, 1010).unwrap_err(), "bad_signature");
    }

    #[test]
    fn hmac_matches_rfc4231_and_proof_is_bound_to_challenge() {
        let mac = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
        assert_eq!(STANDARD.encode(mac), STANDARD.encode(hex_bytes("5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843")));
        let p = reconnect_proof(b"secret", "challenge-1");
        assert!(proof_matches(b"secret", "challenge-1", &p));
        assert!(!proof_matches(b"secret", "challenge-2", &p));
        assert!(!proof_matches(b"other", "challenge-1", &p));
    }

    fn hex_bytes(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }
}
