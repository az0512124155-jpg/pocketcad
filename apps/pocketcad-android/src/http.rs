//! HTTP for the AI chat on Android. The same rules as the desktop's (`apps/solidcraft`): HTTPS
//! only where the user configured it, no redirects (a key must not follow one elsewhere), at most
//! 16 MB back. The certificates are bundled (webpki roots), so no Java setup is needed.

use std::sync::Arc;
use std::time::Duration;

use solidcraft_ui_egui::agent_chat::backend::HttpRequest;

fn send(r: &HttpRequest) -> Result<ureq::http::Response<ureq::Body>, String> {
    let tls = ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::WebPki)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(tls)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(r.timeout_s.clamp(1, 3600))))
        .timeout_connect(Some(Duration::from_secs(10)))
        .user_agent("PocketCAD")
        .max_redirects(0)
        .build()
        .into();
    if r.method == "POST" {
        let mut req = agent.post(&r.url);
        for (k, v) in &r.headers {
            req = req.header(k, v);
        }
        req.send(r.body.as_deref().unwrap_or_default())
    } else {
        let mut req = agent.get(&r.url);
        for (k, v) in &r.headers {
            req = req.header(k, v);
        }
        req.call()
    }
    .map_err(|e| e.to_string())
}

/// The chat's request: status and body. shortcut: the answer arrives whole, not as a stream;
/// add the streaming function (as the desktop has) when long answers feel slow on the device.
pub fn agent_http(r: &HttpRequest) -> Result<(u16, Vec<u8>), String> {
    let mut response = send(r)?;
    let status = response.status().as_u16();
    let body = response.body_mut().with_config().limit(16 << 20).read_to_vec().map_err(|e| e.to_string())?;
    Ok((status, body))
}
