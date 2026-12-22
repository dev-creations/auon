pub mod jsdoc;
pub mod native_comments;
pub mod runtimes;
pub mod ts_extract;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use thiserror::Error;
use walkdir::WalkDir;

use yanluo_ir::{EnvVarSpec, ProjectSpec, SkippedFile};

#[derive(Debug, Error)]
pub enum AnalyzeError {
    #[error("Project path not found: {0}")]
    MissingPath(String),
    #[error("I/O error while reading {path}: {source}")]
    Io {
        path: String,
        source: std::io::Error,
    },
    #[error("Parse error in {file}: {message}")]
    Parse { file: String, message: String },
}

pub fn analyze_project(root: &Path) -> Result<ProjectSpec, AnalyzeError> {
    analyze_project_with_overlays(root, &[])
}

pub fn analyze_project_with_overlays(
    root: &Path,
    overlays: &[PathBuf],
) -> Result<ProjectSpec, AnalyzeError> {
    analyze_project_with_runtime(root, overlays, &runtimes::RuntimeOptions::default())
}

pub fn analyze_project_with_runtime(
    root: &Path,
    overlays: &[PathBuf],
    runtime_opts: &runtimes::RuntimeOptions,
) -> Result<ProjectSpec, AnalyzeError> {
    if !root.exists() {
        return Err(AnalyzeError::MissingPath(root.display().to_string()));
    }

    let root_canon = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let (runtime_plugin, mut runtime_info) = runtimes::resolve_runtime(&root_canon, runtime_opts);
    let root_display = root_canon.display().to_string();
    let root_clean = root_display
        .strip_prefix(r"\\?\")
        .unwrap_or(&root_display)
        .to_string();
    let project_name = root_canon
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("project")
        .to_string();

    let excluded_dirs = load_excluded_dirs(&root_canon);

    let mut spec = ProjectSpec {
        project_name,
        root_dir: root_clean,
        types: BTreeMap::new(),
        states: Vec::new(),
        functions: Vec::new(),
        ui_components: Vec::new(),
        pages: Vec::new(),
        stylesheets: Vec::new(),
        api_routes: Vec::new(),
        http_contracts: Vec::new(),
        env_vars: Vec::new(),
        stories: Vec::new(),
        logic_cases: Vec::new(),
        runtime: None,
        skipped_files: Vec::new(),
    };

    let mut env_usage: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    let mut files = Vec::new();
    for entry in WalkDir::new(&root_canon)
        .into_iter()
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            let name = e.file_name().to_string_lossy();
            if e.file_type().is_dir() {
                if name.starts_with('.') {
                    return false;
                }
                if is_ignored_dir(&name) {
                    return false;
                }
                if let Ok(rel) = e.path().strip_prefix(&root_canon) {
                    let rel_str = rel.to_string_lossy().replace('\\', "/");
                    if excluded_dirs.contains(&rel_str) || excluded_dirs.contains(name.as_ref()) {
                        return false;
                    }
                }
            }
            true
        })
        .flatten()
    {
        if entry.file_type().is_file() {
            files.push(entry.into_path());
        }
    }
    files.sort();

    for path in files {
        let rel = path
            .strip_prefix(&root_canon)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");

        if rel.ends_with(".css")
            && (rel.starts_with("src/")
                || rel.starts_with("app/")
                || rel.starts_with("web/src/")
                || rel.starts_with("frontend/src/"))
        {
            spec.stylesheets.push(rel.clone());
            continue;
        }

        if !(rel.ends_with(".ts") || rel.ends_with(".tsx")) || is_skipped_ts_file(&rel) {
            continue;
        }

        let source = match std::fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) => {
                spec.skipped_files.push(SkippedFile {
                    file: rel,
                    reason: format!("I/O error: {e}"),
                });
                continue;
            }
        };

        collect_process_env_refs(&rel, &source, &mut env_usage);

        if let Err(err) = ts_extract::analyze_file_with_runtime(
            &rel,
            &source,
            &mut spec,
            runtime_plugin.as_ref(),
            runtime_opts,
        ) {
            spec.skipped_files.push(SkippedFile {
                file: rel,
                reason: err.to_string(),
            });
        }
    }

    // Apply any explicit non-invasive contract overlay files
    for overlay_path in overlays {
        if !overlay_path.exists() {
            return Err(AnalyzeError::MissingPath(overlay_path.display().to_string()));
        }
        let rel = overlay_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("overlay.ts")
            .to_string();
        let source = std::fs::read_to_string(overlay_path).map_err(|e| AnalyzeError::Io {
            path: overlay_path.display().to_string(),
            source: e,
        })?;
        ts_extract::analyze_overlay_file(&rel, &source, &mut spec)?;
    }

    // Resolve component props that referenced named TypeDefs declared in other files
    ts_extract::resolve_component_props(&mut spec);

    // Build discovered .env variable inventory (code references + safe non-secret defaults from .env files)
    spec.env_vars = build_env_var_specs(&root_canon, &env_usage);

    // Run runtime-specific project discovery (e.g. Python FastAPI/Django or PHP Laravel routes)
    runtime_plugin.discover_project(&root_canon, &mut spec, runtime_opts);

    // Enrich detected runtime plugin stats
    runtime_plugin.enrich_stats(&mut runtime_info, &spec, runtime_opts);
    spec.runtime = Some(runtime_info);

    Ok(spec)
}

fn collect_process_env_refs(rel_path: &str, source: &str, usage: &mut BTreeMap<String, BTreeSet<String>>) {
    let bytes = source.as_bytes();
    let needle = b"process.env.";
    let mut i = 0;
    while i + needle.len() < bytes.len() {
        if &bytes[i..i + needle.len()] == needle {
            let start = i + needle.len();
            let mut end = start;
            while end < bytes.len()
                && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_')
            {
                end += 1;
            }
            if end > start {
                let name = &source[start..end];
                if name.chars().any(|c| c.is_ascii_uppercase()) {
                    usage
                        .entry(name.to_string())
                        .or_default()
                        .insert(rel_path.to_string());
                }
            }
            i = end;
        } else {
            i += 1;
        }
    }
}

fn is_secret_env_name(name: &str) -> bool {
    let u = name.to_uppercase();
    u.contains("SECRET")
        || u.contains("PASSWORD")
        || u.contains("PASSWD")
        || u.contains("TOKEN")
        || u.contains("PRIVATE")
        || u.contains("DATABASE_URL")
        || u.starts_with("DB_")
        || u.contains("REDIS_URL")
        || u.contains("API_KEY")
        || u.contains("STRIPE_")
        || u.contains("SENTRY_AUTH")
        || u.contains("WEBHOOK")
        || u.contains("DSN")
        || u.contains("COOKIE")
        || u.contains("SESSION")
        || u.contains("CREDENTIAL")
        || u.contains("MONGO")
        || u.contains("POSTGRES")
        || u.contains("MYSQL")
        || u.contains("AMQP")
        || u.contains("SMTP")
        || u.contains("SIGNING")
        || u.contains("SALT")
        || u.contains("BEARER")
        || u.contains("OAUTH")
        || u.contains("AUTH")
        || u.ends_with("_KEY")
}

fn is_safe_default_env_name(name: &str) -> bool {
    let u = name.to_uppercase();
    !is_secret_env_name(&u)
        && (u.starts_with("NEXT_PUBLIC_")
            || u.starts_with("FEATURE_")
            || u == "NODE_ENV"
            || u == "APP_ENV"
            || u == "VERCEL_ENV"
            || u.ends_with("_ENABLED")
            || u.ends_with("_URL"))
}

fn build_env_var_specs(
    root: &Path,
    usage: &BTreeMap<String, BTreeSet<String>>,
) -> Vec<EnvVarSpec> {
    let mut env_file_defaults: BTreeMap<String, Option<String>> = BTreeMap::new();
    for fname in [".env.example", ".env.local", ".env"] {
        let p = root.join(fname);
        let Ok(raw) = std::fs::read_to_string(&p) else {
            continue;
        };
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                let key = k.trim().to_string();
                if key.is_empty() {
                    continue;
                }
                let raw_val = v.trim();
                let unquoted = if (raw_val.starts_with('"') && raw_val.ends_with('"') && raw_val.len() >= 2)
                    || (raw_val.starts_with('\'') && raw_val.ends_with('\'') && raw_val.len() >= 2)
                {
                    &raw_val[1..raw_val.len() - 1]
                } else {
                    raw_val.split(" #").next().unwrap_or(raw_val).trim()
                };
                let val = unquoted.to_string();
                let looks_like_cred_url = val.contains("://") && (val.contains('@') || val.contains('?'));
                if is_safe_default_env_name(&key) && !looks_like_cred_url {
                    env_file_defaults.insert(key, if val.is_empty() { None } else { Some(val) });
                } else {
                    // Record key presence, but NEVER copy secret values from .env into Workbench state!
                    env_file_defaults.entry(key).or_insert(None);
                }
            }
        }
    }

    let mut all_names: BTreeSet<String> = usage.keys().cloned().collect();
    for k in env_file_defaults.keys() {
        if is_safe_default_env_name(k) {
            all_names.insert(k.clone());
        }
    }

    let mut specs = Vec::new();
    for name in all_names {
        let is_public = name.starts_with("NEXT_PUBLIC_");
        let is_feature_flag = name.starts_with("FEATURE_") || name.ends_with("_ENABLED");
        let is_secret = is_secret_env_name(&name);
        let default_value = env_file_defaults
            .get(&name)
            .cloned()
            .flatten()
            .or_else(|| {
                if name == "NODE_ENV" {
                    Some("development".to_string())
                } else if is_feature_flag {
                    Some("true".to_string())
                } else {
                    None
                }
            });
        let used_in = usage
            .get(&name)
            .map(|s| s.iter().take(6).cloned().collect())
            .unwrap_or_default();
        specs.push(EnvVarSpec {
            name,
            is_public,
            is_feature_flag,
            is_secret,
            default_value,
            used_in,
        });
    }

    // Sort: Feature flags first, then NEXT_PUBLIC_*, then non-secret, then secrets
    specs.sort_by(|a, b| {
        let rank = |e: &EnvVarSpec| -> u8 {
            if e.is_feature_flag {
                0
            } else if e.is_public {
                1
            } else if !e.is_secret {
                2
            } else {
                3
            }
        };
        rank(a).cmp(&rank(b)).then_with(|| a.name.cmp(&b.name))
    });
    specs
}

fn is_ignored_dir(name: &str) -> bool {
    matches!(
        name,
        "node_modules"
            | "target"
            | "coverage"
            | "dist"
            | "build"
            | "out"
            | "generated"
            | "playwright"
            | "playwright-report"
            | "test-results"
            | "__tests__"
            | "__mocks__"
            | "storybook-static"
            | "docker"
            | "nginx"
            | "prisma"
            | "public"
            | "scripts"
            | "load-tests"
            | "_build"
            | "deps"
            | "vendor"
            | ".elixir_ls"
            | "e2e"
    )
}

fn is_skipped_ts_file(rel: &str) -> bool {
    rel.ends_with(".d.ts")
        || rel.ends_with(".test.ts")
        || rel.ends_with(".test.tsx")
        || rel.ends_with(".spec.ts")
        || rel.ends_with(".spec.tsx")
        || (rel.ends_with(".stories.ts") && !rel.ends_with("yanluo.stories.ts"))
        || rel.ends_with(".stories.tsx")
        || rel.contains("/generated/")
}

fn load_excluded_dirs(root: &Path) -> BTreeSet<String> {
    let mut excluded = BTreeSet::new();
    let tsconfig = root.join("tsconfig.json");
    let Ok(raw) = std::fs::read_to_string(tsconfig) else {
        return excluded;
    };
    let stripped = strip_json_comments(&raw);
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&stripped) {
        if let Some(arr) = val.get("exclude").and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(s) = item.as_str() {
                    let clean = s
                        .trim()
                        .trim_start_matches("./")
                        .trim_end_matches("/**")
                        .trim_end_matches("/*")
                        .trim_end_matches('/');
                    if !clean.is_empty() && !clean.contains('*') {
                        excluded.insert(clean.to_string());
                    }
                }
            }
        }
    }
    excluded
}

fn strip_json_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    let mut in_string = false;
    while i < chars.len() {
        if in_string {
            out.push(chars[i]);
            if chars[i] == '\\' && i + 1 < chars.len() {
                i += 1;
                out.push(chars[i]);
            } else if chars[i] == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if chars[i] == '"' {
            in_string = true;
            out.push(chars[i]);
            i += 1;
            continue;
        }
        if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i += 2;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}
