//! Customer side of Interithm support sessions: decides whether an incoming
//! login may proceed, keeps the approved session grant in memory only, and
//! reports session events. Lives in the service process, next to `Connection`.
//! Interithm addition (AGPL-3.0), see INTERITHM.md and docs §7.
//!
//! Rules (decision Q1, no fallback):
//! * No valid API ticket: refused. Only exception: reconnect to an existing
//!   grant with the secret proof while the API is unreachable.
//! * Initial ticket: the customer must click Accept; the approval window shows
//!   the technician name from the signed ticket.
//! * Reconnect ticket: accepted without a dialog only if the grant exists, the
//!   technician matches and the reconnect proof is correct.
//! * Grants die with the process, on End Support, after 1 h disconnected,
//!   after 8 h in total, or when the API no longer lists the session as open.

use super::{agent, ticket};
use base::message_proto::{InterithmGrant, LoginRequest, Message, Misc};
use hbb_common::{config::Config, log, sodiumoxide::randombytes::randombytes};
use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const TICKET_PUBKEY: Option<&str> = option_env!("INTERITHM_TICKET_PUBKEY");
pub const GRANT_IDLE: Duration = Duration::from_secs(3600);
pub const GRANT_MAX: Duration = Duration::from_secs(8 * 3600);

struct Grant {
    sid: String,
    tech: String,
    tech_name: String,
    secret: Vec<u8>,
    created: Instant,
    live: HashSet<i32>,
    disconnected_since: Option<Instant>,
}

#[derive(Clone)]
struct Pending {
    sid: String,
    tech: String,
    tech_name: String,
    reconnect: bool,
    authorized: bool,
}

#[derive(Default)]
struct State {
    grant: Option<Grant>,
    conns: HashMap<i32, Pending>,
    used_jti: HashMap<String, u64>,
    to_close: HashSet<i32>,
}

lazy_static::lazy_static! {
    static ref STATE: Mutex<State> = Mutex::new(State::default());
}

fn now_sec() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or_default()
}

fn ticket_key() -> Option<Vec<u8>> {
    use hbb_common::base64::{engine::general_purpose::STANDARD, Engine as _};
    let k = STANDARD.decode(TICKET_PUBKEY?.trim()).ok()?;
    (k.len() == 32).then_some(k)
}

const MSG_ONLY_INTERITHM: &str = "Only Interithm Support can connect to this computer.";
const MSG_ENDED: &str = "This support session has ended. Please start a new session from the Interithm Support Portal.";

/// Called first for every login. Returns the (possibly renamed) request, or the reason to refuse.
/// With the agent disabled (technician edition / API not configured) nothing changes.
pub fn on_login(conn_id: i32, mut lr: LoginRequest, challenge: &str) -> Result<LoginRequest, &'static str> {
    if !agent::is_enabled() {
        return Ok(lr);
    }
    if let Some(reason) = agent::connection_refusal() {
        log::warn!("interithm: login refused: {reason}");
        return Err(reason);
    }
    let mut st = STATE.lock().unwrap();
    st.conns.remove(&conn_id);
    // Every way in requires either a ticket or a live grant; password logins never reach here.
    let pending = if !lr.interithm_ticket.is_empty() {
        let Some(key) = ticket_key() else {
            log::error!("interithm: no ticket key compiled in");
            return Err(MSG_ONLY_INTERITHM);
        };
        let now = now_sec();
        let c = match ticket::verify(&lr.interithm_ticket, &key, now) {
            Ok(c) => c,
            Err(e) => {
                log::warn!("interithm: ticket refused: {e}");
                return Err(MSG_ONLY_INTERITHM);
            }
        };
        if Some(c.dev.as_str()) != agent::device_id().as_deref() || c.rid != Config::get_id() {
            log::warn!("interithm: ticket for another computer");
            return Err(MSG_ONLY_INTERITHM);
        }
        st.used_jti.retain(|_, exp| *exp + 120 > now);
        if st.used_jti.insert(c.jti.clone(), c.exp).is_some() {
            log::warn!("interithm: ticket reused");
            return Err(MSG_ONLY_INTERITHM);
        }
        match c.kind {
            ticket::Kind::Initial => Pending { sid: c.sid, tech: c.tech, tech_name: c.tech_name, reconnect: false, authorized: false },
            ticket::Kind::Reconnect => match st.grant.as_ref() {
                Some(g) if g.sid == c.sid && g.tech == c.tech && ticket::proof_matches(&g.secret, challenge, &lr.interithm_proof) => {
                    Pending { sid: c.sid, tech: c.tech, tech_name: c.tech_name, reconnect: true, authorized: false }
                }
                _ => return Err(MSG_ENDED),
            },
        }
    } else {
        // API unreachable: the stored secret alone may resume an approved session (docs §7.4a).
        match st.grant.as_ref() {
            Some(g) if !agent::api_reachable()
                && g.sid == lr.interithm_sid
                && ticket::proof_matches(&g.secret, challenge, &lr.interithm_proof) =>
            {
                Pending { sid: g.sid.clone(), tech: g.tech.clone(), tech_name: g.tech_name.clone(), reconnect: true, authorized: false }
            }
            Some(g) if g.sid == lr.interithm_sid => return Err(MSG_ENDED),
            _ => {
                log::warn!("interithm: login refused: no ticket and no matching grant");
                return Err(MSG_ONLY_INTERITHM);
            }
        }
    };
    // The approval window and connection list show the verified name, never the peer's own.
    lr.my_name = format!("Interithm Support – {}", pending.tech_name);
    st.conns.insert(conn_id, pending);
    Ok(lr)
}

/// True when this login resumes an approved session and needs no new click.
pub fn is_silent_reconnect(conn_id: i32) -> bool {
    STATE.lock().unwrap().conns.get(&conn_id).map_or(false, |p| p.reconnect)
}

/// The connection was authorized (customer clicked Accept, or silent reconnect).
/// Returns the grant message to send to the technician for a new approval.
pub fn on_authorized(conn_id: i32) -> Option<Message> {
    let mut st = STATE.lock().unwrap();
    let p = st.conns.get_mut(&conn_id)?;
    p.authorized = true;
    let p = p.clone();
    let mut out = None;
    if !p.reconnect {
        // A new approval replaces any older grant: one support session at a time.
        if let Some(old) = st.grant.take() {
            if old.sid != p.sid {
                agent::queue_event(&old.sid, "expired", Some("replaced"));
                st.to_close.extend(old.live);
            }
        }
        let secret = randombytes(32);
        let mut misc = Misc::new();
        misc.set_interithm_grant(InterithmGrant { sid: p.sid.clone(), secret: secret.clone().into(), ..Default::default() });
        let mut msg = Message::new();
        msg.set_misc(misc);
        out = Some(msg);
        st.grant = Some(Grant {
            sid: p.sid.clone(), tech: p.tech, tech_name: p.tech_name, secret,
            created: Instant::now(), live: HashSet::new(), disconnected_since: None,
        });
        agent::queue_event(&p.sid, "approved", None);
    }
    if let Some(g) = st.grant.as_mut().filter(|g| g.sid == p.sid) {
        g.live.insert(conn_id);
        g.disconnected_since = None;
        agent::queue_event(&p.sid, "connected", None);
    }
    out
}

pub fn on_close(conn_id: i32) {
    let mut st = STATE.lock().unwrap();
    st.to_close.remove(&conn_id);
    let Some(p) = st.conns.remove(&conn_id) else { return };
    if !p.authorized {
        if !p.reconnect {
            // Rejected, approval window closed, or timed out before Accept.
            agent::queue_event(&p.sid, "rejected", Some("closed_before_approval"));
        }
        return;
    }
    if let Some(g) = st.grant.as_mut().filter(|g| g.sid == p.sid) {
        g.live.remove(&conn_id);
        if g.live.is_empty() {
            g.disconnected_since = Some(Instant::now());
            agent::queue_event(&p.sid, "disconnected", None);
        }
    }
}

/// Asked by each connection once a second: should it close now?
pub fn should_close(conn_id: i32) -> bool {
    STATE.lock().unwrap().to_close.contains(&conn_id)
}

fn drop_grant(st: &mut State, event: Option<(&str, Option<&str>)>) {
    if let Some(g) = st.grant.take() {
        if let Some((ty, detail)) = event {
            agent::queue_event(&g.sid, ty, detail);
        }
        log::info!("interithm: support session {} ended", g.sid);
        st.to_close.extend(g.live);
    }
}

/// End Support clicked by the customer. Works without the API.
pub fn end_by_customer() {
    drop_grant(&mut STATE.lock().unwrap(), Some(("ended_by_customer", None)));
}

/// The customer app (UI) went away: the grant must not outlive it (docs §7.5).
pub fn end_on_app_exit() {
    drop_grant(&mut STATE.lock().unwrap(), Some(("ended_by_customer", Some("app_closed"))));
}

/// Heartbeat answered: drop the grant if the API no longer lists its session.
pub fn retain_open(open: &[String]) {
    let mut st = STATE.lock().unwrap();
    if st.grant.as_ref().map_or(false, |g| !open.contains(&g.sid)) {
        drop_grant(&mut st, None);
    }
}

/// Called by the agent loop: enforce the grant limits.
pub fn tick() {
    let mut st = STATE.lock().unwrap();
    let Some(g) = st.grant.as_ref() else { return };
    if g.created.elapsed() > GRANT_MAX {
        drop_grant(&mut st, Some(("expired", Some("max_duration"))));
    } else if g.disconnected_since.map_or(false, |t| t.elapsed() > GRANT_IDLE) {
        drop_grant(&mut st, Some(("expired", Some("idle"))));
    }
}

/// For the badge and main window: (technician name, connected now).
pub fn current() -> Option<(String, bool)> {
    let st = STATE.lock().unwrap();
    st.grant.as_ref().map(|g| (g.tech_name.clone(), !g.live.is_empty()))
}
