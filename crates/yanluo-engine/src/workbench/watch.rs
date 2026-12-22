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

fn diff_snapshots(prev: &HashMap<String, u128>, next: &HashMap<String, u128>) -> Vec<String> {
    let mut changed = Vec::new();
    for (k, v) in next {
        match prev.get(k) {
            Some(old_v) if old_v == v => {}
            _ => changed.push(k.clone()),
        }
    }
    for k in prev.keys() {
        if !next.contains_key(k) {
            changed.push(k.clone());
        }
    }
    changed.sort();
    changed
}

fn classify_watch_batch(
    runtime_id: &str,
    changed_files: &[String],
    spec: &yanluo_ir::ProjectSpec,
) -> (yanluo_analyzer::runtimes::WatchImpact, TargetedVerifyRequest) {
    let mut matched_pages: Vec<&yanluo_ir::PageRoute> = Vec::new();
    let mut non_page_impacts: Vec<yanluo_analyzer::runtimes::WatchImpact> = Vec::new();
    let mut categories: Vec<String> = Vec::new();

    for file in changed_files {
        let norm = file.replace('\\', "/").to_lowercase();
        if let Some(pg) = spec
            .pages
            .iter()
            .find(|p| p.file_path.replace('\\', "/").to_lowercase() == norm)
        {
            if !matched_pages.iter().any(|existing| existing.file_path == pg.file_path) {
                matched_pages.push(pg);
            }
            if !categories.iter().any(|c| c == "browser") {
                categories.push("browser".to_string());
            }
        } else {
            let imp = yanluo_analyzer::runtimes::classify_watch_change(runtime_id, file);
            if !categories.iter().any(|c| c == &imp.engine_filter) {
                categories.push(imp.engine_filter.clone());
            }
            non_page_impacts.push(imp);
        }
    }

    let has_all = categories.iter().any(|c| c == "all");
    let has_mixed = categories.len() > 1;

    if has_all || has_mixed {
        let cats_label = categories.join(" + ");
        let impact = yanluo_analyzer::runtimes::WatchImpact {
            rule: if has_all && !has_mixed {
                non_page_impacts
                    .first()
                    .map(|i| i.rule.clone())
                    .unwrap_or_else(|| "Configuration changed".to_string())
            } else {
                format!("Mixed changes ({} files)", changed_files.len())
            },
            engine_filter: "all".to_string(),
            reason: if has_mixed {
                format!(
                    "{} files changed across multiple categories ({cats_label}) -> run all active engines",
                    changed_files.len()
                )
            } else {
                non_page_impacts
                    .first()
                    .map(|i| i.reason.clone())
                    .unwrap_or_else(|| "Configuration updated -> run all active engines".to_string())
            },
        };
        let req = TargetedVerifyRequest {
            engine_filter: Some("all".to_string()),
            history_label: Some("watch:all".to_string()),
            ..Default::default()
        };
        return (impact, req);
    }

    // All changed files were matched pages -> targeted browser verification for those pages + their co-located stories
    if !matched_pages.is_empty() && non_page_impacts.is_empty() {
        let mut only_routes: Vec<String> = Vec::new();
        let mut story_ids: Vec<String> = Vec::new();
        for pg in &matched_pages {
            only_routes.push(pg.file_path.clone());
            let norm_pg = pg.file_path.replace('\\', "/").to_lowercase();
            for s in &spec.stories {
                let matches_file = s
                    .target_file
                    .as_deref()
                    .map(|f| f.replace('\\', "/").to_lowercase() == norm_pg)
                    .unwrap_or(false);
                if matches_file && !story_ids.iter().any(|id| id == &s.id) {
                    story_ids.push(s.id.clone());
                }
            }
        }
        let story_note = if story_ids.is_empty() {
            String::new()
        } else {
            format!(" + {} co-located @story", story_ids.len())
        };
        let route_summary = if matched_pages.len() == 1 {
            matched_pages[0].route.clone()
        } else {
            format!("{} routes", matched_pages.len())
        };
        let primary_impact = yanluo_analyzer::runtimes::classify_watch_change(
            runtime_id,
            &changed_files[0],
        );
        let impact = yanluo_analyzer::runtimes::WatchImpact {
            rule: primary_impact.rule,
            engine_filter: format!("browser-route:{route_summary}"),
            reason: format!(
                "Targeted watch run: only route {route_summary}{story_note} in Chromium (~3s)"
            ),
        };
        let req = TargetedVerifyRequest {
            engine_filter: Some("browser".to_string()),
            only_browser_routes: only_routes,
            only_browser_story_ids: story_ids,
            merge_browser_results: true,
            history_label: Some(format!("watch:{route_summary}")),
        };
        return (impact, req);
    }

    let mut impact = non_page_impacts
        .into_iter()
        .next()
        .unwrap_or_else(|| yanluo_analyzer::runtimes::classify_watch_change(runtime_id, &changed_files[0]));
    if changed_files.len() > 1 {
        impact.reason = format!("{} ({} files changed)", impact.reason, changed_files.len());
    }
    let req = TargetedVerifyRequest {
        engine_filter: Some(impact.engine_filter.clone()),
        history_label: Some(format!("watch:{}", impact.engine_filter)),
        ..Default::default()
    };
    (impact, req)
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

            let initial_changes = diff_snapshots(prev, &current);
            if initial_changes.is_empty() {
                continue;
            }

            // Debounce burst saves (e.g. IDE format-on-save) and diff `settled` against `prev`
            // so files modified during the debounce window are never missed.
            std::thread::sleep(std::time::Duration::from_millis(450));
            let settled = scan_watched_files(
                &shared.project_root,
                &watch_paths,
                &ignore_patterns,
                &extensions,
            );
            let changed_files = diff_snapshots(prev, &settled);
            {
                let mut w = lock_or_recover(&shared.watch);
                w.watched_files = settled.len();
            }
            baseline = Some(settled);

            if changed_files.is_empty() {
                continue;
            }

            let primary_file = changed_files[0].clone();

            // Clear sandbox bundle cache so next view picks up fresh code
            lock_or_recover(&shared.bundle_cache).clear();

            // Classify ALL changed files and upgrade to "all" if mixed categories changed
            let (impact, targeted_req) = {
                let st = read_or_recover(&shared.state);
                classify_watch_batch(&runtime_id, &changed_files, &st.spec)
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
                        file: if changed_files.len() == 1 {
                            primary_file
                        } else {
                            format!("{primary_file} (+{} more)", changed_files.len() - 1)
                        },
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn empty_spec() -> yanluo_ir::ProjectSpec {
        yanluo_ir::ProjectSpec {
            project_name: "watch-demo".into(),
            root_dir: ".".into(),
            types: BTreeMap::new(),
            states: vec![],
            functions: vec![],
            ui_components: vec![],
            pages: vec![yanluo_ir::PageRoute {
                route: "/tasks".into(),
                file_path: "app/tasks/page.tsx".into(),
                component_name: Some("TasksPage".into()),
                imported_components: vec![],
                dynamic_imports: vec![],
                dynamic_params: vec![],
                is_async_rsc: false,
                is_client: true,
            }],
            stylesheets: vec![],
            api_routes: vec![],
            http_contracts: vec![],
            env_vars: vec![],
            stories: vec![],
            logic_cases: vec![],
            runtime: None,
            skipped_files: vec![],
        }
    }

    #[test]
    fn diff_snapshots_captures_changes_added_during_debounce() {
        let mut prev = HashMap::new();
        prev.insert("src/a.ts".to_string(), 100);
        prev.insert("src/b.ts".to_string(), 100);

        let mut settled = prev.clone();
        settled.insert("src/a.ts".to_string(), 200);
        settled.insert("src/c.ts".to_string(), 250); // created during debounce
        settled.remove("src/b.ts"); // deleted during debounce

        let changed = diff_snapshots(&prev, &settled);
        assert_eq!(changed, vec!["src/a.ts", "src/b.ts", "src/c.ts"]);
    }

    #[test]
    fn classify_watch_batch_upgrades_mixed_categories_to_all() {
        let spec = empty_spec();
        let files = vec![
            "app/api/tasks/route.ts".to_string(),
            "components/TaskForm.tsx".to_string(),
        ];
        let (impact, req) = classify_watch_batch("nextjs-app-router", &files, &spec);
        assert_eq!(impact.engine_filter, "all");
        assert_eq!(req.engine_filter.as_deref(), Some("all"));

        // Single matched page stays targeted browser route
        let page_only = vec!["app/tasks/page.tsx".to_string()];
        let (p_impact, p_req) = classify_watch_batch("nextjs-app-router", &page_only, &spec);
        assert_eq!(p_req.engine_filter.as_deref(), Some("browser"));
        assert_eq!(p_req.only_browser_routes, vec!["app/tasks/page.tsx"]);
        assert!(p_req.merge_browser_results);
        assert!(p_impact.engine_filter.starts_with("browser-route:"));
    }
}

