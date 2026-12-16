use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use tiny_http::{Header, Response, StatusCode};
use auon_driver_proto::BranchManifest;

use crate::{driver_runner, EngineError};
use super::WorkbenchShared;
pub(super) fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub(super) fn bundle_cache_key(manifest: &BranchManifest) -> String {
    let json = serde_json::to_string(manifest).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(json.as_bytes());
    let digest = hex::encode(hasher.finalize());
    digest[..16].to_string()
}

pub(super) fn get_or_build_bundle(
    shared: &WorkbenchShared,
    manifest: &BranchManifest,
) -> Result<PathBuf, EngineError> {
    let key = bundle_cache_key(manifest);
    {
        let cache = shared.bundle_cache.lock().unwrap();
        if let Some(cached_dir) = cache.get(&key) {
            if cached_dir.join("sandbox-app.js").exists() {
                return Ok(cached_dir.clone());
            }
        }
    }
    let out_dir = shared.base_cache_dir.join("wb_bundles").join(&key);
    let built = driver_runner::build_deterministic_bundle_in_dir(
        &shared.runtime_dir,
        manifest,
        &out_dir,
    )?;
    shared.bundle_cache.lock().unwrap().insert(key, built.clone());
    Ok(built)
}

pub(super) fn try_serve_public_asset(request: tiny_http::Request, project_root: &Path, url_path: &str) -> bool {
    let public_dir = project_root.join("public");
    let rel = url_path.trim_start_matches('/');
    if !rel.is_empty() && !rel.contains("..") && public_dir.exists() {
        let candidate = public_dir.join(rel);
        if let (Ok(canon_pub), Ok(canon_cand)) = (public_dir.canonicalize(), candidate.canonicalize()) {
            if canon_cand.starts_with(&canon_pub) && canon_cand.is_file() {
                let ct = guess_content_type(&canon_cand);
                serve_file(request, &canon_cand, ct);
                return true;
            }
        }
    }
    let _ = request.respond(
        Response::from_string("Not Found").with_status_code(StatusCode(404)),
    );
    false
}

pub(super) fn guess_content_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .as_deref()
    {
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("ico") => "image/x-icon",
        Some("css") => "text/css; charset=utf-8",
        Some("js") | Some("mjs") => "application/javascript; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

pub(super) fn serve_file(request: tiny_http::Request, path: &PathBuf, content_type: &str) {
    match std::fs::read(path) {
        Ok(bytes) => {
            let mut resp = Response::from_data(bytes);
            if let Ok(h) = Header::from_bytes("Content-Type", content_type) {
                resp.add_header(h);
            }
            if let Ok(h) = Header::from_bytes("Cache-Control", "no-store") {
                resp.add_header(h);
            }
            let _ = request.respond(resp);
        }
        Err(_) => {
            let _ = request.respond(
                Response::from_string(format!("Datei nicht gefunden: {}", path.display()))
                    .with_status_code(StatusCode(404)),
            );
        }
    }
}


pub(super) fn respond_json(request: tiny_http::Request, status: u16, body: String) {
    let mut resp = Response::from_string(body).with_status_code(StatusCode(status));
    if let Ok(h) = Header::from_bytes("Content-Type", "application/json; charset=utf-8") {
        resp.add_header(h);
    }
    if let Ok(h) = Header::from_bytes("Cache-Control", "no-store") {
        resp.add_header(h);
    }
    let _ = request.respond(resp);
}
