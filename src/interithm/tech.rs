//! Technician side of Interithm support sessions: attaches the portal's
//! connection ticket and the reconnect proof to the login request, and keeps
//! the reconnect secret the customer's computer sends after Accept.
//! Interithm addition (AGPL-3.0), see INTERITHM.md and docs §7.

use super::{secret_store, ticket};
use base::message_proto::{InterithmGrant, LoginRequest};
use hbb_common::{
    base64::{engine::general_purpose::STANDARD as B64, Engine as _},
    config::LocalConfig,
    log,
};

/// Set by the portal link `interithmremote://connect/<id>?t=<ticket>` as "<id>|<ticket>".
pub const OPTION_PENDING_TICKET: &str = "interithm-ticket";

fn peer_key(peer_id: &str) -> String {
    format!("interithm-grant-{}", bare(peer_id))
}

fn bare(peer_id: &str) -> String {
    peer_id.chars().take_while(|c| *c != '@' && *c != '?').filter(|c| !c.is_whitespace()).collect()
}

pub fn attach(lr: &mut LoginRequest, peer_id: &str, challenge: &str) {
    let peer = bare(peer_id);
    let pending = LocalConfig::get_option(OPTION_PENDING_TICKET);
    match pending.split_once('|') {
        Some((id, t)) if id == peer => {
            // Single use: a retry after this must come from the portal again.
            LocalConfig::set_option(OPTION_PENDING_TICKET.to_owned(), String::new());
            lr.interithm_ticket = t.to_owned();
            log::info!("interithm: portal ticket attached for {peer}");
        }
        Some((id, _)) => log::warn!("interithm: pending ticket is for {id}, not {peer}"),
        None => log::warn!("interithm: no portal ticket for {peer}; use Connect in the portal"),
    }
    if let Some((sid, secret)) = load_grant(&peer) {
        lr.interithm_sid = sid;
        lr.interithm_proof = ticket::reconnect_proof(&secret, challenge).to_vec().into();
    }
}

pub fn store_grant(peer_id: &str, g: &InterithmGrant) {
    match secret_store::protect(&g.secret) {
        Ok(p) => LocalConfig::set_option(peer_key(peer_id), format!("{}|{}", g.sid, B64.encode(p))),
        Err(e) => log::error!("interithm: cannot protect reconnect secret: {e}"),
    }
}

fn load_grant(peer: &str) -> Option<(String, Vec<u8>)> {
    let v = LocalConfig::get_option(&peer_key(peer));
    let (sid, enc) = v.split_once('|')?;
    let secret = secret_store::unprotect(&B64.decode(enc).ok()?).ok()?;
    Some((sid.to_owned(), secret))
}
