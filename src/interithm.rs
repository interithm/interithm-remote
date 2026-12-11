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

/// Apply branding and server lock. Safe to call more than once.
pub fn apply() {
    *config::APP_NAME.write().unwrap() = APP_NAME.to_owned();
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
