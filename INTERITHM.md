# Interithm Remote Support — fork record

This repository is a modified version of [RustDesk](https://github.com/rustdesk/rustdesk),
© Purslane Ltd. and contributors, licensed under the **GNU AGPL-3.0** (see `LICENCE`).
All Interithm modifications are published here under the same licence.

## Upstream

| Item | Value |
|---|---|
| Upstream repository | https://github.com/rustdesk/rustdesk |
| Base release | **1.5.5** (`c8fcee54fa301850cbe22190e0c2dc38ba4f67bf`) |
| Our working branch | `interithm/main` (based on the upstream tag, not master) |
| Upstream remote name | `upstream` |

## Branches

- `master`: untouched mirror of upstream master (the GitHub fork default). Do not commit here.
- `interithm/main`: upstream release tag + Interithm changes. Releases are built from here.
- `sync/<tag>`: temporary branches for merging a new upstream release.

## Modifications log

Every change to an upstream file must be listed here (AGPL §5a: modified files carry notice).

| Date | Files | Change |
|---|---|---|
| 2026-12-10 | `INTERITHM.md` (new) | This record. |
| 2026-12-10 | `.github/workflows/interithm-windows.yml` (new) | Windows x64 build, generated from upstream `flutter-build.yml` (see header of that file). No upstream files changed. Adds an `unzip` install step (missing on the windows-2022 runner image). |

| 2026-12-11 | `src/interithm.rs` (new), `src/lib.rs` | Branding constants (`InterithmRemote` / "Interithm Remote Support") and server lock from build-time variables `INTERITHM_ID_SERVER`, `INTERITHM_RELAY_SERVER`, `INTERITHM_SERVER_KEY`. |
| 2026-12-11 | `src/common.rs` | `load_custom_client()` applies Interithm settings instead of loading RustDesk-signed `custom.txt` (upstream body kept as `load_custom_client_upstream`). |
| 2026-12-11 | `src/platform/windows.rs` | `get_license_from_exe_name()` refuses file-name server settings when the build is locked. |
| 2026-12-11 | `src/lang.rs` | UI text shows "Interithm Remote Support" instead of "RustDesk". |
| 2026-12-11 | `src/auth_2fa.rs` | 2FA issuer name. |
| 2026-12-11 | `Cargo.toml`, `flutter/windows/runner/Runner.rc` | Windows file metadata (product, company, copyright with RustDesk attribution). |
| 2026-12-11 | `flutter/lib/desktop/widgets/tabbar_widget.dart` | Window title text. |
| 2026-12-11 | `res/*.png`, `res/*.ico`, `flutter/windows/runner/resources/app_icon.ico`, `flutter/assets/icon.svg` | Interithm crest icons (generated from `Branding/interithm-logo-crest.webp`; replace with a high-resolution source when available). |
| 2026-12-11 | `.github/workflows/interithm-windows.yml` | Passes the server variables to the build; renames outputs to `InterithmRemoteSetup-<ver>-x64.exe` / `InterithmRemote-<ver>-x64.msi`. |
| 2026-12-11 | `src/interithm.rs` | Customer edition (default; `INTERITHM_EDITION=technician` builds the full app): incoming-only, settings/account/address book disabled, click-to-approve only (no password logins), LAN discovery and direct IP access off. Uses RustDesk's built-in/hard/override options only. Support phone/email from `INTERITHM_SUPPORT_PHONE` / `INTERITHM_SUPPORT_EMAIL`. |
| 2026-12-11 | `flutter/lib/desktop/pages/interithm_customer_home.dart` (new), `flutter/assets/interithm_wordmark.png` (new), `flutter/lib/desktop/pages/desktop_home_page.dart` | Simplified customer home screen: logo, business name, support ID with Copy button, instructions, support contacts. `desktop_home_page.dart` only switches between it and the upstream widgets. |
| 2026-12-11 | `.github/workflows/interithm-windows.yml` | Builds both editions (matrix `edition: [customer, technician]`): `InterithmRemoteSetup-*` and `InterithmRemoteTechSetup-*`, artifacts `interithm-windows-x64-<edition>`. Passes support contact variables. |

Internal identifiers (crate names, `librustdesk.dll`, FFI function names) are intentionally unchanged to keep upstream merges simple; they are not user-facing branding.

## Merging an upstream release

```bash
git fetch upstream --tags
git checkout -b sync/<new-tag> interithm/main
git merge <new-tag>              # resolve conflicts, keep Interithm changes
# regenerate .github/workflows/interithm-windows.yml from the new flutter-build.yml
# run the build workflow, then the test checklist in the support-platform docs
git checkout interithm/main && git merge --ff-only sync/<new-tag>
```

Security releases should be merged within one week of publication.
| 2026-12-11 | `src/interithm/protocol.rs`, `src/interithm/secret_store.rs`, `src/interithm/agent.rs` (new), `src/interithm.rs` | Device agent for the Interithm Support API (`INTERITHM_API_URL`, HTTPS only; plain HTTP only for 127.0.0.1): Ed25519 device key protected with Windows DPAPI, enrolment with a setup code, signed heartbeats with back-off, returns to setup if the device is removed. Reports only device name, support ID, OS and app version. |
| 2026-12-11 | `src/server.rs`, `src/server/connection.rs`, `src/ipc.rs`, `src/flutter_ffi.rs`, `flutter/lib/web/bridge.dart`, `Cargo.toml` | One-line hooks: start the agent in the service; refuse every login while the customer edition is not registered or is deactivated; IPC config names `interithm-status` / `interithm-enroll`; FFI `mainInterithmStatus` / `mainInterithmEnroll` (web: no-op); `windows` feature `Win32_Security_Cryptography` for DPAPI. Inactive when `INTERITHM_API_URL` is unset or in the technician edition. |
| 2026-12-11 | `flutter/lib/desktop/pages/interithm_customer_home.dart` | Setup-code screen shown until the agent reports the computer as registered; business name now comes from the agent; "turned off" notice when deactivated. |
| 2026-12-11 | `libs/base/protos/message.proto` | `LoginRequest` fields 100–102 (`interithm_ticket`, `interithm_proof`, `interithm_sid`) and `Misc.interithm_grant` (100). Field numbers far from upstream's to avoid merge clashes. |
| 2026-12-11 | `src/interithm/ticket.rs`, `src/interithm/grants.rs`, `src/interithm/tech.rs` (new) | Session-based authorisation (docs §7): API-signed tickets (`INTERITHM_TICKET_PUBKEY`) checked in the customer's service, single use; initial ticket → Accept dialog showing the verified technician name; reconnect ticket + HMAC proof → no dialog; offline reconnect with the proof only while the API is unreachable; grants in memory only, ended by End Support, 1 h disconnected, 8 h total, or when the API stops listing the session. Technician side attaches ticket/proof and keeps the reconnect secret (DPAPI). |
| 2026-12-11 | `src/server/connection.rs`, `src/client.rs`, `src/client/io_loop.rs`, `src/ipc.rs`, `src/flutter_ffi.rs`, `flutter/lib/common.dart`, `flutter/lib/web/bridge.dart` | Thin hooks: login decision, silent reconnect branch before click approval, grant message after Accept, close on revoke (1 s timer), close bookkeeping; client attaches ticket/proof and stores the grant; IPC/FFI `interithm-end`; portal link parameter `t`. |
| 2026-12-11 | `flutter/lib/desktop/pages/interithm_customer_home.dart` | Session card: "Technician connected — name" / "Support session active — waiting for reconnection", with End Support. |
| 2026-12-11 | `src/interithm/badge.rs` (new), `src/tray.rs`, `Cargo.toml` | Always-on-top session badge (Win32, customer edition, `--tray` process): "Technician connected — name" / "Support session active — waiting for reconnection" with End Support; no close/minimise, no taskbar entry, draggable, re-asserted topmost and snapped back on screen every 2 s. `winapi` features `wingdi`, `libloaderapi`. |
| 2026-12-11 | `src/interithm/agent.rs`, `flutter/lib/desktop/pages/interithm_customer_home.dart` | Session grant ends when the customer app (window or tray badge) stops polling for 20 s, and logins are refused until it is back (§7.5; also covers a killed badge). Heartbeat every 10 s while a session is open, so a portal End reaches the computer within seconds. "Can't reach Interithm Support" notice after 3 min without an API answer. |
| 2026-12-12 | `src/interithm/agent.rs`, `src/interithm/protocol.rs`, `src/ipc.rs`, `src/flutter_ffi.rs`, `flutter/lib/web/bridge.dart`, `flutter/lib/desktop/pages/interithm_customer_home.dart` | Setup codes removed: on first start (and after the device is removed in the portal) the agent registers a new key by itself as an unassigned computer; a technician assigns it to a business in the portal. Logins are refused until it is assigned. The customer screen shows "Your support number … Tell this number to your Interithm support agent." until then. IPC `interithm-enroll` and FFI `mainInterithmEnroll` removed. |
| 2026-12-12 | `src/interithm/tech_api.rs` (new), `src/interithm.rs`, `src/interithm/agent.rs`, `src/flutter_ffi.rs`, `flutter/lib/web/bridge.dart`, `flutter/lib/desktop/pages/interithm_technician.dart` (new), `flutter/lib/common.dart`, `flutter/lib/desktop/pages/desktop_home_page.dart` | Technician edition: outgoing-only (no ID/password boards, no incoming connections, no service). Sign-in to the Interithm Support API in the app (token DPAPI-protected, bearer auth). `connect()` first gets a one-time ticket from the API: look up the support number, offer to assign a new computer (existing or new business, optional take-over), reconnect an own active session. Customers panel: search, connect, rename computer, edit business. FFI `mainInterithmTech{Status,Login,Logout,Call}`. |
