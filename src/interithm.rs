//! Interithm Remote Support: compiled-in branding and server lock.
//!
//! Interithm modification of RustDesk (AGPL-3.0). See INTERITHM.md.
//!
//! Server settings come from build-time environment variables, so no address
//! or key is hard-coded in this public repository:
//!   INTERITHM_ID_SERVER     e.g. id.interithm.com
//!   INTERITHM_RELAY_SERVER  e.g. relay.interithm.com (defaults to the ID server)
//!   INTERITHM_SERVER_KEY    contents of hbbs `id_ed25519.pub`
//! When ID server and key are set, they are written into OVERWRITE_SETTINGS,
//! which take precedence over the user's config and cannot be saved over, and
//! server settings embedded in the executable's file name are ignored.
//! Only *public* values belong here: never put secrets in these variables.

use hbb_common::config;

pub mod agent;
#[cfg(windows)]
pub mod badge;
pub mod grants;
pub mod protocol;
pub mod tech;
pub mod tech_api;
pub mod ticket;
mod secret_store;

/// Internal name: executable (`InterithmRemote.exe`), Windows service,
/// install folder, config folder, IPC names.
pub const APP_NAME: &str = "InterithmRemote";
/// Name shown to people.
pub const DISPLAY_NAME: &str = "Interithm Remote Support";

const ID_SERVER: Option<&str> = option_env!("INTERITHM_ID_SERVER");
const RELAY_SERVER: Option<&str> = option_env!("INTERITHM_RELAY_SERVER");
const SERVER_KEY: Option<&str> = option_env!("INTERITHM_SERVER_KEY");

fn non_empty(v: Option<&'static str>) -> Option<&'static str> {
    v.map(str::trim).filter(|s| !s.is_empty())
}

/// True when this build is locked to Interithm's own servers.
pub fn is_server_locked() -> bool {
    non_empty(ID_SERVER).is_some() && non_empty(SERVER_KEY).is_some()
}

const EDITION: Option<&str> = option_env!("INTERITHM_EDITION");
const SUPPORT_PHONE: Option<&str> = option_env!("INTERITHM_SUPPORT_PHONE");
const SUPPORT_EMAIL: Option<&str> = option_env!("INTERITHM_SUPPORT_EMAIL");

/// Build-time option read by the Flutter UI via `mainGetBuildinOption`.
pub const OPTION_EDITION: &str = "interithm-edition";

/// `INTERITHM_EDITION=technician` builds the full technician app.
/// Anything else (including unset) builds the locked-down customer app.
pub fn is_customer_edition() -> bool {
    non_empty(EDITION) != Some("technician")
}

/// Customer edition: incoming-only, simplified UI, no settings, click-to-approve only.
/// All of these use RustDesk's own built-in/hard/override option mechanism.
fn apply_customer_edition() {
    {
        let mut b = config::BUILTIN_SETTINGS.write().unwrap();
        for (k, v) in [
            (OPTION_EDITION, "customer"),
            ("hide-general-settings", "Y"),
            ("hide-security-settings", "Y"),
            ("hide-network-settings", "Y"),
            ("hide-server-settings", "Y"),
            ("hide-proxy-settings", "Y"),
            ("hide-remote-printer-settings", "Y"),
            ("hide-websocket-settings", "Y"),
            ("hide-stop-service", "Y"),
            ("hide-powered-by-me", "Y"),
            ("remove-preset-password-warning", "Y"),
            ("disable-change-permanent-password", "Y"),
            ("disable-change-id", "Y"),
            ("allow-deep-link-password", "N"),
            ("allow-deep-link-server-settings", "N"),
            ("allow-logon-screen-password", "N"),
        ] {
            b.insert(k.to_owned(), v.to_owned());
        }
        if let Some(p) = non_empty(SUPPORT_PHONE) {
            b.insert("interithm-support-phone".to_owned(), p.to_owned());
        }
        if let Some(e) = non_empty(SUPPORT_EMAIL) {
            b.insert("interithm-support-email".to_owned(), e.to_owned());
        }
    }
    {
        let mut h = config::HARD_SETTINGS.write().unwrap();
        for (k, v) in [
            ("conn-type", "incoming"), // no outgoing connections from customer PCs
            ("disable-settings", "Y"),
            ("disable-ab", "Y"),
            ("disable-account", "Y"),
        ] {
            h.insert(k.to_owned(), v.to_owned());
        }
    }
    {
        let mut o = config::OVERWRITE_SETTINGS.write().unwrap();
        for (k, v) in [
            // Every incoming session must be accepted by a click on the customer PC.
            // No permanent or temporary password can open a session.
            ("approve-mode", "click"),
            ("verification-method", "use-temporary-password"),
            ("enable-lan-discovery", "N"),
            ("direct-server", "N"),
        ] {
            o.insert(k.to_owned(), v.to_owned());
        }
    }
}

/// Apply branding and server lock. Safe to call more than once.
pub fn apply() {
    *config::APP_NAME.write().unwrap() = APP_NAME.to_owned();
    if is_customer_edition() {
        apply_customer_edition();
    } else {
        config::BUILTIN_SETTINGS
            .write()
            .unwrap()
            .insert(OPTION_EDITION.to_owned(), "technician".to_owned());
        // Technician edition only connects out: no ID/password boards, no incoming
        // connections, no Windows service.
        config::HARD_SETTINGS
            .write()
            .unwrap()
            .insert("conn-type".to_owned(), "outgoing".to_owned());
    }
    if let (Some(id), Some(key)) = (non_empty(ID_SERVER), non_empty(SERVER_KEY)) {
        let relay = non_empty(RELAY_SERVER).unwrap_or(id);
        let mut o = config::OVERWRITE_SETTINGS.write().unwrap();
        o.insert("custom-rendezvous-server".to_owned(), id.to_owned());
        o.insert("relay-server".to_owned(), relay.to_owned());
        o.insert("key".to_owned(), key.to_owned());
    } else {
        hbb_common::log::warn!(
            "Interithm: built without INTERITHM_ID_SERVER/INTERITHM_SERVER_KEY; server is NOT locked"
        );
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn names_are_safe_for_paths_and_services() {
        assert!(super::APP_NAME.chars().all(|c| c.is_ascii_alphanumeric()));
        assert!(!super::DISPLAY_NAME.contains("RustDesk"));
    }
}
