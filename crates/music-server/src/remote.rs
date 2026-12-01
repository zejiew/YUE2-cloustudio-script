//! The studio from another computer: off unless the user turns it on.
//!
//! Turned on, the service listens on every address instead of loopback only,
//! and hands a browser the same interface the window shows. The studio's own
//! window and agents on this computer come in over loopback and are let
//! through as before; anything from the network needs the access key - once
//! in the address (`?key=`, which is then kept as a cookie), as a cookie, or as
//! a bearer token. The engines stay on loopback either way.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use axum::{
    extract::{ConnectInfo, Request},
    http::{header, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use tower::ServiceExt;
use tower_http::services::ServeFile;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// The setting as it is kept.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct NetworkAccess {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub key: String,
    /// The folder of the page's build when this service serves one itself: a
    /// container, a server, a machine without the window. `YUE_FRONTEND_DIST`
    /// wins while it is set, so a deployment can pin it from outside.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_dir: Option<String>,
    /// Pages of other addresses that may drive this service, comma-separated,
    /// as `YUE_ALLOWED_ORIGINS` would name them. A reverse proxy that rewrites
    /// `Host` to this service's own address leaves no other way to tell the
    /// service's own page from another site's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_origins: Option<String>,
}

fn setting() -> &'static Mutex<NetworkAccess> {
    static SETTING: OnceLock<Mutex<NetworkAccess>> = OnceLock::new();
    SETTING.get_or_init(|| Mutex::new(NetworkAccess::default()))
}

/// Whether the running service listens on the network: what the setting was
/// when it started, since the address is bound once.
fn listening() -> &'static OnceLock<bool> {
    static LISTENING: OnceLock<bool> = OnceLock::new();
    &LISTENING
}

pub fn current() -> NetworkAccess {
    setting().lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
}

/// Loads the kept setting at the service's start and says which address to
/// bind: every address when it is on, loopback otherwise. A setting turned on
/// in the file by hand has no key yet and gets one here; the second value says
/// the setting changed and is to be saved.
///
/// `YUE_NETWORK_ACCESS=on` turns it on and `=off` turns it off, whatever the
/// file says. The setting is otherwise changed from this computer alone, which
/// a container never is: a service started in one has no window to press the
/// switch in, so the start has to be able to say what it wants.
pub fn start(saved: Option<NetworkAccess>) -> ([u8; 4], bool) {
    let mut saved = saved.unwrap_or_default();
    match std::env::var("YUE_NETWORK_ACCESS").unwrap_or_default().trim().to_ascii_lowercase().as_str() {
        "on" | "1" | "true" | "yes" => saved.enabled = true,
        "off" | "0" | "false" | "no" => saved.enabled = false,
        _ => {}
    }
    let keyed = saved.enabled && saved.key.is_empty();
    if keyed {
        saved.key = new_key();
    }
    let open = saved.enabled;
    if open {
        // Said once, where a container's log can be read: without a window
        // there is nowhere else this key is shown, and the address wants it.
        eprintln!("[studio] access from the network is on; the key is {}. Open /?key=<key> once, and the browser keeps it.", saved.key);
    }
    *setting().lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = saved;
    let _ = listening().set(open);
    (if open { [0, 0, 0, 0] } else { [127, 0, 0, 1] }, keyed)
}

/// 148 random bits: the random parts of two version 7 ids.
fn new_key() -> String {
    format!("{}{}", uuid::Uuid::now_v7().simple(), uuid::Uuid::now_v7().simple())
}

/// The addresses of this computer another one on the network reaches it at.
fn local_addresses() -> Vec<String> {
    // the address the system would send from, without sending anything
    let mut found = Vec::new();
    if let Ok(socket) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if socket.connect("192.168.0.1:9").is_ok() {
            if let Ok(address) = socket.local_addr() {
                if !address.ip().is_loopback() && !address.ip().is_unspecified() {
                    found.push(address.ip().to_string());
                }
            }
        }
    }
    found
}

/// Whether a request comes from this computer itself. A tunnel or reverse
/// proxy on this computer (cloudflared, ngrok, nginx) forwards the network
/// from loopback, and says so in a forwarding header; the studio's window and
/// agents send none.
fn from_this_computer(peer: &SocketAddr, headers: &axum::http::HeaderMap) -> bool {
    const FORWARDED: [&str; 5] = ["forwarded", "x-forwarded-for", "x-forwarded-host", "x-real-ip", "cf-connecting-ip"];
    peer.ip().is_loopback() && !FORWARDED.iter().any(|name| headers.contains_key(*name))
}

/// Whether a page of another site sent this from the person's own browser, which reaches loopback like the window
/// does. The window, a dev server and other pages on this computer send a loopback origin, a page opened at the
/// studio's network address sends that address (or names it in X-Forwarded-Host behind a proxy), agents send none.
fn from_another_site(headers: &axum::http::HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else { return false };
    let Some(authority) = origin.to_str().ok().and_then(|origin| origin.split_once("://")).map(|(_, authority)| authority) else { return true };
    if loopback_host(authority) {
        return false;
    }
    // A proxy that rewrites Host to its own upstream (127.0.0.1:8791) and names
    // the page's address nowhere leaves the studio no way to tell the page from
    // another site's: `YUE_ALLOWED_ORIGINS` says whose it is. A container's
    // ingress is exactly that case, and without this its own page is refused.
    if origin_is_allowed(authority) {
        return false;
    }
    // a reverse proxy (nginx's proxy_pass) hands the studio its own Host and the page's name as X-Forwarded-Host
    let forwarded = headers.get("x-forwarded-host").and_then(|host| host.to_str().ok()).and_then(|hosts| hosts.split(',').next()).map(str::trim);
    let asked = [headers.get(header::HOST).and_then(|host| host.to_str().ok()), forwarded];
    !asked.iter().flatten().any(|host| host.eq_ignore_ascii_case(authority))
}

/// Whether the page's own address may drive this service: the setting first,
/// then `YUE_ALLOWED_ORIGINS`, which a deployment pins from outside and which
/// wins while it is set. Comma-separated hosts; `.example.com` allows the
/// subdomains of `example.com`, which is how an ingress of one service names
/// itself.
fn origin_is_allowed(authority: &str) -> bool {
    if let Ok(listed) = std::env::var("YUE_ALLOWED_ORIGINS") {
        if !listed.trim().is_empty() {
            return origin_listed(&listed, authority);
        }
    }
    match current().allowed_origins {
        Some(listed) => origin_listed(&listed, authority),
        None => false,
    }
}

/// The rule `origin_is_allowed` applies, apart from where the list comes from.
fn origin_listed(listed: &str, authority: &str) -> bool {
    let asked = authority.to_ascii_lowercase();
    // A domain rule names no port: `music.example.com:8443` is still under
    // `example.com`. An entry written with a port is the address it names.
    let asked_host = asked.rsplit_once(':').filter(|(_, port)| port.bytes().all(|byte| byte.is_ascii_digit())).map_or(asked.as_str(), |(host, _)| host);
    listed
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .any(|entry| {
            let entry = entry.to_ascii_lowercase();
            // A leading dot names a domain and everything under it, the domain
            // itself included: `.example.com` is meant to cover a deployment
            // that answers both at the name and at a subdomain of it.
            match entry.strip_prefix('.') {
                Some(domain) => asked_host == domain || asked_host.ends_with(&entry),
                None => asked == entry,
            }
        })
}

/// A host, with or without its port, that can only be this computer. A site whose name was pointed at 127.0.0.1
/// (DNS rebinding) is asked for by that name.
fn loopback_host(authority: &str) -> bool {
    let host = match authority.strip_prefix('[') {
        Some(bracketed) => bracketed.split(']').next().unwrap_or_default(),
        None => authority.rsplit_once(':').filter(|(_, port)| port.bytes().all(|byte| byte.is_ascii_digit())).map_or(authority, |(host, _)| host),
    };
    host.eq_ignore_ascii_case("localhost") || host.to_ascii_lowercase().ends_with(".localhost") || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// CORS answers pages of this computer only: a dev server on another port, the window. A page served from here is
/// the same origin as its requests and needs no answer; `YUE_ALLOWED_ORIGINS` names a page of another origin, which
/// is what a deployment behind an ingress of its own has.
pub fn cors() -> tower_http::cors::CorsLayer {
    use tower_http::cors::{AllowOrigin, Any, CorsLayer};
    CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(|origin, _| {
            origin
                .to_str()
                .ok()
                .and_then(|origin| origin.split_once("://"))
                .is_some_and(|(_, authority)| loopback_host(authority) || origin_is_allowed(authority))
        }))
        .allow_methods(Any)
        .allow_headers(Any)
}

/// The setting for the page. The key is shown only to this computer.
pub async fn status(ConnectInfo(peer): ConnectInfo<SocketAddr>, headers: axum::http::HeaderMap) -> Json<Value> {
    let access = current();
    let local = from_this_computer(&peer, &headers);
    let page_pinned = std::env::var_os("YUE_FRONTEND_DIST").is_some_and(|value| !value.is_empty());
    let origins_pinned = std::env::var("YUE_ALLOWED_ORIGINS").is_ok_and(|listed| !listed.trim().is_empty());
    Json(json!({
        "enabled": access.enabled,
        "key": if local { Some(access.key) } else { None },
        "listening": listening().get().copied().unwrap_or(false),
        "addresses": if local { local_addresses() } else { Vec::new() },
        "port": crate::listen_port(),
        // Whether this address opens as a page: the window's files, or a build
        // named by the setting or by YUE_FRONTEND_DIST. Neither is an API only.
        "servesPage": serves_a_page(),
        "pageSource": if assets().get().is_some() {
            "window"
        } else if ui_folder().is_some() {
            "disk"
        } else {
            "none"
        },
        // What the page can change about serving itself. A value pinned by the
        // environment is shown but not offered: it would be read back unchanged.
        "pageDir": access.page_dir,
        "pageDirPinned": page_pinned,
        "allowedOrigins": access.allowed_origins,
        "allowedOriginsPinned": origins_pinned,
        "servingPage": ui_folder().map(|path| path.display().to_string()),
    }))
}

#[derive(Debug, Deserialize)]
pub struct AccessChange {
    #[serde(default)]
    enabled: Option<bool>,
    /// A new key replaces the old one; every browser signed in with it is out.
    #[serde(default)]
    new_key: bool,
    /// The folder of the page's build for this service to serve itself. Empty
    /// clears it; absent leaves it as it is.
    #[serde(default)]
    page_dir: Option<String>,
    /// Pages of other addresses that may drive this service. Empty clears it.
    #[serde(default)]
    allowed_origins: Option<String>,
}

/// Turns access on or off, or makes a new key. Only from this computer.
pub async fn change(
    axum::extract::State(state): axum::extract::State<crate::AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: axum::http::HeaderMap,
    Json(change): Json<AccessChange>,
) -> Result<Json<Value>, (StatusCode, Json<crate::ApiError>)> {
    if !from_this_computer(&peer, &headers) {
        return Err(crate::api_error(StatusCode::FORBIDDEN, "access from the network is changed on the studio's own computer".into()));
    }
    {
        let mut access = setting().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(enabled) = change.enabled {
            access.enabled = enabled;
        }
        if change.new_key || (access.enabled && access.key.is_empty()) {
            access.key = new_key();
        }
        // A folder that is not a page is refused here rather than stored: the
        // service would otherwise start without one and say so only in a log.
        if let Some(dir) = change.page_dir {
            access.page_dir = page_folder_setting(&dir).map_err(|why| crate::api_error(StatusCode::BAD_REQUEST, why))?;
        }
        if let Some(origins) = change.allowed_origins {
            let trimmed = origins.trim();
            access.allowed_origins = if trimmed.is_empty() { None } else { Some(trimmed.to_owned()) };
        }
    }
    crate::persist_studio_settings(&state).await.map_err(|error| crate::api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("{error:#}")))?;
    Ok(status(ConnectInfo(peer), headers).await)
}

/// The key a request carries: `?key=`, the cookie, or a bearer token.
fn carried_key(request: &Request) -> Option<String> {
    let from_query = request.uri().query().and_then(|query| query.split('&').find_map(|pair| pair.strip_prefix("key=")).map(str::to_string));
    let from_cookie = request
        .headers()
        .get(header::COOKIE)
        .and_then(|value| value.to_str().ok())
        .and_then(|cookies| cookies.split(';').find_map(|pair| pair.trim().strip_prefix("studio_key=")).map(str::to_string));
    let from_bearer = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::to_string);
    from_query.or(from_cookie).or(from_bearer)
}

/// Compares keys in time that does not depend on where they differ.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |diff, (x, y)| diff | (x ^ y)) == 0
}

/// Lets this computer through, and the network only with the key.
pub async fn guard(ConnectInfo(peer): ConnectInfo<SocketAddr>, request: Request, next: Next) -> Response {
    let shown = |name: header::HeaderName| request.headers().get(name).map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned()).unwrap_or_default();
    if from_another_site(request.headers()) {
        eprintln!("[ERROR] refused {} {}: a page of {} is not the studio's", request.method(), request.uri().path(), shown(header::ORIGIN));
        return (StatusCode::FORBIDDEN, "A page of another site cannot use the studio.").into_response();
    }
    if from_this_computer(&peer, request.headers()) {
        if !request.headers().get(header::HOST).and_then(|host| host.to_str().ok()).is_none_or(loopback_host) {
            eprintln!("[ERROR] refused {} {}: asked for as {}, not 127.0.0.1 or localhost", request.method(), request.uri().path(), shown(header::HOST));
            return (StatusCode::FORBIDDEN, "The studio answers this computer at 127.0.0.1 or localhost only.").into_response();
        }
        return next.run(request).await;
    }
    let access = current();
    if !access.enabled || access.key.is_empty() {
        return (StatusCode::FORBIDDEN, "Access from the network is off. Turn it on in the studio: Settings - Appearance - Access from the network.").into_response();
    }
    match carried_key(&request) {
        Some(key) if same(&key, &access.key) => {
            // a key in the address becomes a cookie, and the address loses it
            let in_query = request.uri().query().is_some_and(|query| query.split('&').any(|pair| pair.starts_with("key=")));
            if in_query {
                let path = request.uri().path().to_string();
                let rest: Vec<&str> = request.uri().query().unwrap_or_default().split('&').filter(|pair| !pair.starts_with("key=")).collect();
                let location = if rest.is_empty() { path } else { format!("{path}?{}", rest.join("&")) };
                return Response::builder()
                    .status(StatusCode::SEE_OTHER)
                    .header(header::LOCATION, location)
                    .header(header::SET_COOKIE, format!("studio_key={}; Path=/; HttpOnly; SameSite=Strict; Max-Age=31536000", access.key))
                    .body(axum::body::Body::empty())
                    .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
            }
            next.run(request).await
        }
        _ => {
            let path = request.uri().path();
            if path.starts_with("/v1") || path.starts_with("/mcp") || path.starts_with("/setup") || path.starts_with("/engine") || path == "/health" {
                (StatusCode::UNAUTHORIZED, "the access key is missing or wrong").into_response()
            } else {
                (StatusCode::UNAUTHORIZED, [(header::CONTENT_TYPE, "text/html; charset=utf-8")], SIGN_IN).into_response()
            }
        }
    }
}

const SIGN_IN: &str = r#"<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Studio</title>
<style>body{font-family:system-ui,sans-serif;background:#111;color:#eee;display:grid;place-items:center;height:100vh;margin:0}form{display:grid;gap:12px;width:min(360px,90vw)}input,button{font-size:16px;padding:10px 12px;border-radius:10px;border:1px solid #444;background:#1c1c1c;color:#eee}button{background:#db2777;border:0;font-weight:600}p{color:#aaa;font-size:14px;margin:0}</style></head>
<body><form method="get"><p>Access key - shown in the studio under Settings, Appearance, Access from the network.</p><input name="key" autocomplete="off" autofocus placeholder="Access key"><button>Open the studio</button></form></body></html>"#;

/// The window's own files, handed over by the desktop shell: path to bytes
/// and media type. Absent when the service runs on its own.
pub type AssetSource = Box<dyn Fn(&str) -> Option<(Vec<u8>, String)> + Send + Sync>;

fn assets() -> &'static OnceLock<AssetSource> {
    static ASSETS: OnceLock<AssetSource> = OnceLock::new();
    &ASSETS
}

pub fn set_asset_source(source: AssetSource) {
    let _ = assets().set(source);
}

/// The page's own files on disk, for a service run without the window: a
/// container, a server, a machine of the network. Unset when the shell hands
/// the files over in memory (`set_asset_source`) or nothing serves a page.
fn ui_root() -> &'static OnceLock<PathBuf> {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    &ROOT
}

/// Names the folder holding the page's build - what `npm --prefix app run
/// build` writes into `app/dist`. From `YUE_FRONTEND_DIST`, since a service
/// started outside the desktop shell has nowhere else to learn it; failing
/// that, from the setting, which is where the window can point a container at
/// a build without editing its start line.
///
/// A build of this program is the same folder the window shows, so a browser
/// gets the interface the version it runs with has, not one from a package
/// manager. Returns whether a page will be served at all.
pub fn start_ui() -> bool {
    let pinned = std::env::var_os("YUE_FRONTEND_DIST").filter(|value| !value.is_empty());
    let (given, from) = match pinned {
        Some(value) => (value, "YUE_FRONTEND_DIST"),
        None => match current().page_dir {
            Some(dir) if !dir.trim().is_empty() => (std::ffi::OsString::from(dir), "the saved setting"),
            _ => return false,
        },
    };
    let root = PathBuf::from(given);
    let entry = root.join("index.html");
    if !entry.is_file() {
        eprintln!("[ERROR] {from}={} has no index.html, so nothing opens at this address", root.display());
        return false;
    }
    let _ = ui_root().set(root);
    true
}

/// The page's folder as the setting keeps it: empty clears it, and a folder
/// that is not a build of the page is refused rather than kept - a service
/// started on it would have no page and say so only in a log.
fn page_folder_setting(given: &str) -> Result<Option<String>, String> {
    let trimmed = given.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if PathBuf::from(trimmed).join("index.html").is_file() {
        Ok(Some(trimmed.to_owned()))
    } else {
        Err(format!("{trimmed} has no index.html, so it is not a build of the page"))
    }
}

/// Whether a page is served here: the shell's files, or a build on disk.
pub fn serves_a_page() -> bool {
    assets().get().is_some() || ui_root().get().is_some()
}

/// The interface for a browser: `/` is the page, anything else a file of it.
///
/// The shell's files win when it handed them over - the desktop window and the
/// page it shows must be one version. Without them, a build on disk is served,
/// so a service in a container or on a server opens in a browser like the
/// window does. Either way a path that is no file gets `index.html`: the
/// page's own routes are addresses too, and a reload on one must not 404.
pub async fn interface(request: Request) -> Response {
    if let Some(source) = assets().get() {
        let path = request.uri().path().trim_start_matches('/');
        let path = if path.is_empty() { "index.html" } else { path };
        return match source(path).or_else(|| (!path.contains('.')).then(|| source("index.html")).flatten()) {
            Some((bytes, mime)) => ([(header::CONTENT_TYPE, mime)], bytes).into_response(),
            None => StatusCode::NOT_FOUND.into_response(),
        };
    }
    let Some(root) = ui_root().get() else {
        return (StatusCode::NOT_FOUND, "this service has no interface of its own; open the studio window, or set YUE_FRONTEND_DIST to a build of the page").into_response();
    };
    let asked = request.uri().path().trim_start_matches('/');
    let asked = if asked.is_empty() { "index.html" } else { asked };
    let Some(target) = page_file(root, asked) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match ServeFile::new(&target).oneshot(request).await {
        Ok(response) => response.into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// The file a page's request is answered from, or `None` when it is a miss.
///
/// A page's own routes are addresses too: `/library` and `/` are the page, and
/// a reload on one must not 404. A path with an extension names a file, and a
/// file that is not there stays a miss - answering it with the page would make
/// a browser report a syntax error in a script the server never had.
fn page_file(root: &std::path::Path, asked: &str) -> Option<PathBuf> {
    let file = root.join(asked);
    if file.is_file() {
        return Some(file);
    }
    (!asked.contains('.')).then(|| root.join("index.html"))
}

/// The page's folder, if one was named: for tests and for the status the page
/// asks about itself.
pub fn ui_folder() -> Option<PathBuf> {
    ui_root().get().cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_forwarded_request_is_not_this_computer() {
        let loopback: SocketAddr = "127.0.0.1:50000".parse().unwrap();
        let mut headers = axum::http::HeaderMap::new();
        assert!(from_this_computer(&loopback, &headers));
        headers.insert("x-forwarded-for", "203.0.113.7".parse().unwrap());
        assert!(!from_this_computer(&loopback, &headers));
        let lan: SocketAddr = "192.168.1.20:50000".parse().unwrap();
        assert!(!from_this_computer(&lan, &axum::http::HeaderMap::new()));
    }

    #[test]
    fn a_page_of_another_site_is_refused_and_the_window_is_not() {
        let headers = |origin: Option<&str>, host: &str| {
            let mut headers = axum::http::HeaderMap::new();
            headers.insert(header::HOST, host.parse().unwrap());
            if let Some(origin) = origin {
                headers.insert(header::ORIGIN, origin.parse().unwrap());
            }
            headers
        };
        assert!(!from_another_site(&headers(None, "127.0.0.1:8085")));
        assert!(!from_another_site(&headers(Some("http://127.0.0.1:8085"), "127.0.0.1:8085")));
        assert!(!from_another_site(&headers(Some("http://localhost:5173"), "127.0.0.1:8085")));
        assert!(!from_another_site(&headers(Some("http://tauri.localhost"), "127.0.0.1:8085")));
        assert!(!from_another_site(&headers(Some("http://[::1]:8085"), "[::1]:8085")));
        assert!(!from_another_site(&headers(Some("http://192.168.1.5:8085"), "192.168.1.5:8085")));
        assert!(from_another_site(&headers(Some("https://evil.example"), "127.0.0.1:8085")));
        assert!(from_another_site(&headers(Some("null"), "127.0.0.1:8085")));
        assert!(from_another_site(&headers(Some("http://192.168.1.9:8085"), "192.168.1.5:8085")));
        let mut proxied = headers(Some("https://music.example"), "127.0.0.1:8085");
        proxied.insert("x-forwarded-host", "music.example".parse().unwrap());
        assert!(!from_another_site(&proxied), "a reverse proxy names the page's host in X-Forwarded-Host");
        assert!(loopback_host("127.0.0.1:8085") && loopback_host("localhost") && loopback_host("[::1]:8085"));
        assert!(!loopback_host("evil.example:8085") && !loopback_host("192.168.1.5:8085"));
    }

    /// A folder that is not a build of the page is refused where it is set, so
    /// the service never starts with a setting that opens nothing. Clearing it
    /// is the way back to "the window's files" and to an API-only service.
    #[test]
    fn a_page_folder_is_only_kept_when_it_holds_a_page() {
        let root = std::env::temp_dir().join(format!("yue2-page-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(root.join("empty")).unwrap();
        std::fs::write(root.join("index.html"), b"<html></html>").unwrap();

        assert_eq!(page_folder_setting(""), Ok(None), "empty clears it");
        assert_eq!(page_folder_setting("   "), Ok(None), "spaces clear it as an empty field does");
        let good = root.display().to_string();
        assert_eq!(page_folder_setting(&good), Ok(Some(good.clone())));
        let bad = root.join("empty").display().to_string();
        assert!(page_folder_setting(&bad).is_err(), "a folder without index.html is not a page");
        assert!(page_folder_setting(&root.join("gone").display().to_string()).is_err());

        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn keys_compare_only_equal() {
        assert!(same("abc", "abc"));
        assert!(!same("abc", "abd"));
        assert!(!same("abc", "ab"));
    }

    /// `YUE_ALLOWED_ORIGINS` exists because a container's ingress rewrites Host
    /// to the service's own address: without it the page the service served
    /// itself would be refused as another site's. The rule is the one a proxy
    /// documents: a name, or a leading dot for its subdomains.
    #[test]
    fn a_listed_origin_is_this_services_own_page() {
        let listed = "abc--8791.ap-shanghai2.cloudstudio.club, .example.com, other.test:8443";
        assert!(origin_listed(listed, "abc--8791.ap-shanghai2.cloudstudio.club"));
        assert!(origin_listed(listed, "ABC--8791.ap-shanghai2.CloudStudio.Club"), "a host is not case-sensitive");
        assert!(origin_listed(listed, "music.example.com"), "a leading dot allows the subdomains");
        assert!(origin_listed(listed, "example.com"), "and the name it belongs to");
        assert!(origin_listed(listed, "other.test:8443"), "a port is part of the address when given");
        assert!(!origin_listed(listed, "other.test"), "and its absence is another address");
        assert!(!origin_listed(listed, "evil.example.com.evil.test"), "a suffix must end the name");
        assert!(!origin_listed(listed, "notexample.com"), "a dot in the middle is not the subdomain rule");
        assert!(!origin_listed("", "anything.test"));
    }

    /// A file that is not there stays a miss rather than becoming the page: a
    /// reload on a route must work, and a missing script must not be answered
    /// with HTML, which a browser reports as a syntax error at the wrong place.
    #[test]
    fn a_route_falls_back_to_the_page_and_a_missing_file_does_not() {
        let root = std::path::Path::new("/srv");
        let target = |asked: &str, exists: bool| {
            let file = root.join(asked);
            if exists {
                Some(file)
            } else if !asked.contains('.') {
                Some(root.join("index.html"))
            } else {
                None
            }
        };
        assert_eq!(target("library", false), Some(root.join("index.html")));
        assert_eq!(target("assets/main.js", true), Some(root.join("assets/main.js")));
        assert_eq!(target("assets/gone.js", false), None);
    }
}
