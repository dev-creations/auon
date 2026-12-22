use yanluo_driver_proto::BranchManifest;

use crate::{driver_runner, EngineError};
use super::http_util::{lock_or_recover, read_or_recover, validate_target_base_url};
use super::WorkbenchShared;
#[derive(Debug, Clone)]
pub(super) struct LiveAuthSession {
    pub(super) account_id: String,
    pub(super) plugin: String,
    pub(super) cookie: String,
    pub(super) headers: serde_json::Map<String, serde_json::Value>,
    pub(super) email: String,
    pub(super) name: String,
    pub(super) app_role: String,
    pub(super) base_url: String,
}

pub(super) fn is_account_env_ready(shared: &WorkbenchShared, account_id: &str) -> bool {
    let status = read_or_recover(&shared.account_env_status);
    status
        .get("accounts")
        .and_then(|v| v.as_array())
        .and_then(|arr| {
            arr.iter()
                .find(|a| a.get("id").and_then(|s| s.as_str()) == Some(account_id))
        })
        .and_then(|a| a.get("env_ready").and_then(|b| b.as_bool()))
        .unwrap_or(false)
}

pub(super) fn serialize_live_sessions_headers(shared: &WorkbenchShared) -> Option<String> {
    let map = lock_or_recover(&shared.live_sessions);
    if map.is_empty() {
        return None;
    }
    let mut out = serde_json::Map::new();
    for (id, sess) in map.iter() {
        let mut hdrs = sess.headers.clone();
        if !sess.cookie.is_empty() && !hdrs.contains_key("cookie") {
            hdrs.insert("cookie".to_string(), serde_json::Value::String(sess.cookie.clone()));
        }
        out.insert(id.clone(), serde_json::json!({ "headers": hdrs }));
    }
    Some(serde_json::Value::Object(out).to_string())
}

pub(super) fn live_auth_status_json(shared: &WorkbenchShared) -> serde_json::Value {
    let sess_map = lock_or_recover(&shared.live_sessions);
    let env_status = read_or_recover(&shared.account_env_status).clone();
    let mut sessions_json = serde_json::Map::new();
    for (id, s) in sess_map.iter() {
        sessions_json.insert(
            id.clone(),
            serde_json::json!({
                "logged_in": true,
                "account_id": s.account_id,
                "plugin": s.plugin,
                "email": s.email,
                "name": s.name,
                "app_role": s.app_role,
                "base_url": s.base_url,
            }),
        );
    }
    let enriched_accounts: Vec<serde_json::Value> = env_status
        .get("accounts")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|mut acc| {
            let id = acc
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if let Some(obj) = acc.as_object_mut() {
                if let Some(s) = sess_map.get(&id) {
                    obj.insert("logged_in".to_string(), serde_json::json!(true));
                    obj.insert("session_email".to_string(), serde_json::json!(s.email));
                    obj.insert("session_app_role".to_string(), serde_json::json!(s.app_role));
                    obj.insert("session_plugin".to_string(), serde_json::json!(s.plugin));
                } else {
                    obj.insert("logged_in".to_string(), serde_json::json!(false));
                }
            }
            acc
        })
        .collect();

    serde_json::json!({
        "accounts": enriched_accounts,
        "sessions": sessions_json,
        "auth_plugins": env_status.get("auth_plugins").cloned().unwrap_or_else(|| serde_json::json!([])),
        "active_auth_plugin": env_status.get("active_auth_plugin").cloned().unwrap_or_else(|| serde_json::json!("cookie-login")),
    })
}

pub(super) fn perform_live_login(
    shared: &WorkbenchShared,
    manifest: &BranchManifest,
    req_body: &str,
) -> Result<serde_json::Value, EngineError> {
    let mut parsed = serde_json::from_str::<serde_json::Value>(req_body)
        .unwrap_or_else(|_| serde_json::json!({}));
    let cfg = read_or_recover(&shared.state).config.clone();
    let fallback_base_url = if !cfg.plugins.auth.base_url.trim().is_empty() {
        cfg.plugins.auth.base_url.as_str()
    } else {
        "http://localhost:3000"
    };
    let raw_base_url = parsed
        .get("base_url")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(fallback_base_url);
    let base_url = validate_target_base_url(raw_base_url, &cfg).map_err(EngineError::Server)?;
    if let Some(obj) = parsed.as_object_mut() {
        obj.insert(
            "base_url".to_string(),
            serde_json::Value::String(base_url.clone()),
        );
    } else {
        parsed = serde_json::json!({ "base_url": base_url });
    }
    let validated_body = parsed.to_string();
    let res = driver_runner::live_login_api(
        &shared.project_root,
        &shared.runtime_dir,
        manifest,
        &validated_body,
    )?;
    if res.get("ok").and_then(|v| v.as_bool()) == Some(true) {
        let account_id = res
            .get("account_id")
            .or_else(|| res.get("role"))
            .and_then(|v| v.as_str())
            .unwrap_or("user")
            .to_string();
        let plugin = res
            .get("plugin")
            .and_then(|v| v.as_str())
            .unwrap_or("cookie-login")
            .to_string();
        let cookie = res
            .get("cookie")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let headers = res
            .get("headers")
            .and_then(|v| v.as_object())
            .cloned()
            .unwrap_or_default();
        let email = res
            .pointer("/user/email")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let name = res
            .pointer("/user/name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let app_role = res
            .pointer("/user/appRole")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if !cookie.is_empty() || !headers.is_empty() {
            lock_or_recover(&shared.live_sessions).insert(
                account_id.clone(),
                LiveAuthSession {
                    account_id: account_id.clone(),
                    plugin,
                    cookie,
                    headers,
                    email: email.clone(),
                    name: name.clone(),
                    app_role: app_role.clone(),
                    base_url,
                },
            );
        }
        return Ok(serde_json::json!({
            "ok": true,
            "account_id": account_id,
            "user": { "email": email, "name": name, "appRole": app_role },
            "live_auth": live_auth_status_json(shared),
        }));
    }
    Ok(res)
}

