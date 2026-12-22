use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use super::http_util::{lock_or_recover, now_epoch_ms, read_or_recover};
use super::verify::{start_background_verification_targeted, TargetedVerifyRequest};
use super::WorkbenchShared;
#[derive(Debug, Clone, Serialize)]
pub(super) struct WatchEvent {
    pub(super) at_ms: u64,
    pub(super) file: String,
    pub(super) rule: String,
    pub(super) engine_filter: String,
    pub(super) reason: String,
}

#[derive(Debug, Clone, Serialize, Default)]
pub(super) struct WatchState {
    pub(super) enabled: bool,
    pub(super) runtime_id: String,
    pub(super) runtime_name: String,
    pub(super) watch_paths: Vec<String>,
    pub(super) ignore_patterns: Vec<String>,
    pub(super) extensions: Vec<String>,
    pub(super) strategy_description: String,
    pub(super) watched_files: usize,
    pub(super) last_change_at_ms: Option<u64>,
    pub(super) trigger_count: u64,
    pub(super) events: Vec<WatchEvent>,
}

pub(super) fn build_watch_state_from_runtime(rt: Option<&yanluo_ir::RuntimeInfo>, enabled: bool) -> WatchState {
    if let Some(info) = rt {
        let w = info.watch.clone().unwrap_or(yanluo_ir::RuntimeWatchConfig {
            watch_paths: vec!["src".into(), "app".into(), "components".into(), "lib".into()],
            ignore_patterns: vec!["node_modules".into(), ".next".into(), ".git".into(), "dist".into()],
            extensions: vec![".ts".into(), ".tsx".into(), ".js".into(), ".jsx".into()],
            strategy_description: "Standard file watching".into(),
        });
        WatchState {
            enabled,
            runtime_id: info.id.clone(),
            runtime_name: info.name.clone(),
            watch_paths: w.watch_paths,
            ignore_patterns: w.ignore_patterns,
            extensions: w.extensions,
            strategy_description: w.strategy_description,
            watched_files: 0,
            last_change_at_ms: None,
            trigger_count: 0,
            events: Vec::new(),
        }
    } else {
        WatchState {
            enabled,
            runtime_id: "generic-ts".into(),
            runtime_name: "TypeScript / React".into(),
            watch_paths: vec!["src".into(), "components".into(), "lib".into()],
            ignore_patterns: vec!["node_modules".into(), ".git".into(), "dist".into()],
            extensions: vec![".ts".into(), ".tsx".into(), ".js".into(), ".jsx".into()],
            strategy_description: "Watches project source code".into(),
            watched_files: 0,
            last_change_at_ms: None,
            trigger_count: 0,
            events: Vec::new(),
        }
    }
}

pub(super) fn scan_watched_files(
    root: &Path,
    watch_paths: &[String],
    ignore_patterns: &[String],
    extensions: &[String],
) -> HashMap<String, u128> {
    let mut map = HashMap::new();
    let mut stack: Vec<PathBuf> = Vec::new();
    for wp in watch_paths {
        let p = root.join(wp);
        if p.exists() {
            stack.push(p);
        }
    }
    // Also watch top-level yanluo.config.json, next.config.*, pyproject.toml, composer.json
    for top_file in [
        "yanluo.config.json",
        "next.config.ts",
        "next.config.mjs",
        "next.config.js",
        "pyproject.toml",
        "composer.json",
    ] {
        let p = root.join(top_file);
        if p.is_file() {
            if let Ok(md) = std::fs::metadata(&p) {
                if let Ok(mt) = md.modified() {
                    let ms = mt.duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
                    map.insert(top_file.to_string(), ms);
                }
            }
        }
    }

    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let rel = path
                .strip_prefix(root)
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            if rel.is_empty() {
                continue;
            }
            if ignore_patterns.iter().any(|ig| {
                let ig_norm = ig.trim_matches('/');
                rel == ig_norm
                    || rel.starts_with(&format!("{ig_norm}/"))
                    || rel.contains(&format!("/{ig_norm}/"))
                    || rel.ends_with(&format!("/{ig_norm}"))
            }) {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
            } else if path.is_file() {
                let ext_ok = extensions.is_empty()
                    || extensions.iter().any(|ext| rel.ends_with(ext.as_str()));
                if !ext_ok {
                    continue;
                }
                if let Ok(md) = entry.metadata() {
                    if let Ok(mt) = md.modified() {
                        let ms = mt.duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
                        map.insert(rel, ms);
                    }
                }
            }
        }
    }
    map
}

pub(super) fn spawn_runtime_watcher_thread(shared: Arc<WorkbenchShared>) {
    std::thread::spawn(move || {
        let mut baseline: Option<HashMap<String, u128>> = None;
        loop {
            std::thread::sleep(std::time::Duration::from_millis(700));
            let (enabled, runtime_id, watch_paths, ignore_patterns, extensions) = {
                let w = lock_or_recover(&shared.watch);
                (
                    w.enabled,
                    w.runtime_id.clone(),
                    w.watch_paths.clone(),
                    w.ignore_patterns.clone(),
                    w.extensions.clone(),
                )
            };
            if !enabled {
                baseline = None;
                continue;
            }
            let current = scan_watched_files(
                &shared.project_root,
                &watch_paths,
                &ignore_patterns,
                &extensions,
            );
            {
                let mut w = lock_or_recover(&shared.watch);
                w.watched_files = current.len();
            }
            let Some(prev) = baseline.as_ref() else {
                baseline = Some(current);
                continue;
            };

            let mut changed_files: Vec<String> = Vec::new();
            for (k, v) in &current {
                match prev.get(k) {
                    Some(old_v) if old_v == v => {}
                    _ => changed_files.push(k.clone()),
                }
            }
            for k in prev.keys() {
                if !current.contains_key(k) {
                    changed_files.push(k.clone());
                }
            }
            if changed_files.is_empty() {
                continue;
            }

            // Debounce burst saves (e.g. IDE format-on-save)
            std::thread::sleep(std::time::Duration::from_millis(450));
            let settled = scan_watched_files(
                &shared.project_root,
                &watch_paths,
                &ignore_patterns,
                &extensions,
            );
            baseline = Some(settled);

            changed_files.sort();
            let primary_file = changed_files[0].clone();
            let mut impact = yanluo_analyzer::runtimes::classify_watch_change(&runtime_id, &primary_file);

            // Clear sandbox bundle cache so next view picks up fresh code
            lock_or_recover(&shared.bundle_cache).clear();

            // Targeted Watch-Mode: if a Next.js page.tsx changed, run ONLY that route + its co-located @story in Chromium (~3s)!
            let targeted_req = {
                let st = read_or_recover(&shared.state);
                let norm_primary = primary_file.replace('\\', "/").to_lowercase();
                let matched_page = st
                    .spec
                    .pages
                    .iter()
                    .find(|p| p.file_path.replace('\\', "/").to_lowercase() == norm_primary);
                if let Some(pg) = matched_page {
                    let story_ids: Vec<String> = st
                        .spec
                        .stories
                        .iter()
                        .filter(|s| {
                            s.target_file
                                .as_deref()
                                .map(|f| f.replace('\\', "/").to_lowercase() == norm_primary)
                                .unwrap_or(false)
                        })
                        .map(|s| s.id.clone())
                        .collect();
                    let story_note = if story_ids.is_empty() {
                        String::new()
                    } else {
                        format!(" + {} co-located @story", story_ids.len())
                    };
                    impact.engine_filter = format!("browser-route:{}", pg.route);
                    impact.reason = format!(
                        "Targeted watch run: only route {}{} in Chromium (~3s)",
                        pg.route, story_note
                    );
                    TargetedVerifyRequest {
                        engine_filter: Some("browser".to_string()),
                        only_browser_routes: vec![pg.file_path.clone()],
                        only_browser_story_ids: story_ids,
                        merge_browser_results: true,
                        history_label: Some(format!("watch:{}", pg.route)),
                    }
                } else {
                    TargetedVerifyRequest {
                        engine_filter: Some(impact.engine_filter.clone()),
                        history_label: Some(format!("watch:{}", impact.engine_filter)),
                        ..Default::default()
                    }
                }
            };

            {
                let mut w = lock_or_recover(&shared.watch);
                let now = now_epoch_ms();
                w.last_change_at_ms = Some(now);
                w.trigger_count += 1;
                w.events.insert(
                    0,
                    WatchEvent {
                        at_ms: now,
                        file: primary_file,
                        rule: impact.rule.clone(),
                        engine_filter: impact.engine_filter.clone(),
                        reason: impact.reason.clone(),
                    },
                );
                if w.events.len() > 20 {
                    w.events.truncate(20);
                }
            }

            // Trigger targeted runtime-aware background verification!
            let _ = start_background_verification_targeted(&shared, targeted_req);
        }
    });
}

