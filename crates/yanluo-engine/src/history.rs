use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use yanluo_driver_proto::{BranchExecutionResult, DriverVerificationReport};
use yanluo_ir::{CoverageReport, StorageConfig};

use crate::{EngineError, FullCheckResult};

fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn project_storage_dir(project_root: &Path, storage: &StorageConfig) -> PathBuf {
    storage.resolve_base_dir(project_root)
}

pub fn project_history_db_path(project_root: &Path, storage: &StorageConfig) -> PathBuf {
    project_storage_dir(project_root, storage).join("history.sqlite")
}

/// Creates the configured Yanluo directory (default: `.yanluo/`) along with `.gitignore` (`*`),
/// so local SQLite run data & AI logs are never accidentally committed to the Git repository.
pub fn ensure_storage_dir_gitignored(
    project_root: &Path,
    storage: &StorageConfig,
) -> Result<bool, EngineError> {
    let dir = project_storage_dir(project_root, storage);
    std::fs::create_dir_all(&dir)?;
    let gi = dir.join(".gitignore");
    if storage.auto_gitignore && !gi.exists() {
        std::fs::write(
            &gi,
            "# Local Yanluo run history (SQLite) & AI logs — do not commit!\n*\n",
        )?;
    }
    Ok(gi.exists())
}

fn read_git_context(project_root: &Path) -> (Option<String>, Option<String>) {
    let branch = Command::new("git")
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .current_dir(project_root)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty());

    let commit = Command::new("git")
        .args(["rev-parse", "--short=7", "HEAD"])
        .current_dir(project_root)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty());

    (branch, commit)
}

fn classify_branch_status(r: &BranchExecutionResult) -> &'static str {
    if !r.passed {
        return "fail";
    }
    let has_warn = r.outcome.contains('⚠')
        || r.checks.iter().any(|c| {
            c.label.starts_with('⚠')
                || c.label.starts_with("Runtime warning")
                || c.label.starts_with("No test entity")
        });
    if has_warn {
        "warn"
    } else {
        "pass"
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunSummary {
    pub id: i64,
    pub created_at_ms: i64,
    pub engine_filter: String,
    pub duration_ms: i64,
    pub passed: bool,
    pub total_checks: usize,
    pub passed_checks: usize,
    pub failed_checks: usize,
    pub warning_checks: usize,
    pub coverage_percent: Option<u8>,
    pub git_branch: Option<String>,
    pub git_commit: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegressionItem {
    pub engine: String,
    pub scenario_id: String,
    pub label: String,
    pub target_path: String,
    pub prev_status: String,
    pub curr_status: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlakyItem {
    pub engine: String,
    pub scenario_id: String,
    pub label: String,
    pub target_path: String,
    pub pass_count: usize,
    pub fail_count: usize,
    pub sample_runs: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryOverview {
    pub db_path: String,
    pub gitignored: bool,
    pub total_runs: usize,
    pub runs: Vec<RunSummary>,
    pub regressions: Vec<RegressionItem>,
    pub fixed: Vec<RegressionItem>,
    pub flaky: Vec<FlakyItem>,
    pub single_runs: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedLatestReports {
    pub run_id: i64,
    pub created_at_ms: i64,
    pub duration_ms: i64,
    pub logic_report: Option<DriverVerificationReport>,
    pub api_report: Option<DriverVerificationReport>,
    pub story_report: Option<DriverVerificationReport>,
    pub driver_report: Option<DriverVerificationReport>,
    pub browser_report: Option<DriverVerificationReport>,
    #[serde(default)]
    pub http_report: Option<DriverVerificationReport>,
    #[serde(default)]
    pub external_report: Option<DriverVerificationReport>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunDetail {
    pub summary: RunSummary,
    pub logic_report: Option<DriverVerificationReport>,
    pub api_report: Option<DriverVerificationReport>,
    pub story_report: Option<DriverVerificationReport>,
    pub driver_report: Option<DriverVerificationReport>,
    pub browser_report: Option<DriverVerificationReport>,
    #[serde(default)]
    pub http_report: Option<DriverVerificationReport>,
    #[serde(default)]
    pub external_report: Option<DriverVerificationReport>,
    pub coverage: Option<CoverageReport>,
}

pub struct HistoryStore {
    project_root: PathBuf,
    db_path: PathBuf,
    gitignored: bool,
    conn: Mutex<Connection>,
}

impl HistoryStore {
    pub fn open(project_root: &Path) -> Result<Self, EngineError> {
        Self::open_with_storage(project_root, &StorageConfig::default())
    }

    pub fn open_with_storage(
        project_root: &Path,
        storage: &StorageConfig,
    ) -> Result<Self, EngineError> {
        let gitignored = ensure_storage_dir_gitignored(project_root, storage)?;
        let db_path = project_history_db_path(project_root, storage);
        let conn = Connection::open(&db_path)
            .map_err(|e| EngineError::Driver(format!("Failed to open SQLite {}: {e}", db_path.display())))?;
        let _ = conn.busy_timeout(Duration::from_secs(5));
        conn.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS runs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                created_at_ms INTEGER NOT NULL,
                engine_filter TEXT NOT NULL,
                duration_ms INTEGER NOT NULL,
                passed INTEGER NOT NULL,
                total_checks INTEGER NOT NULL,
                passed_checks INTEGER NOT NULL,
                failed_checks INTEGER NOT NULL,
                warning_checks INTEGER NOT NULL,
                coverage_percent INTEGER,
                git_branch TEXT,
                git_commit TEXT,
                logic_report_json TEXT,
                api_report_json TEXT,
                story_report_json TEXT,
                driver_report_json TEXT,
                browser_report_json TEXT,
                http_report_json TEXT,
                external_report_json TEXT,
                coverage_json TEXT
            );

            CREATE TABLE IF NOT EXISTS check_outcomes (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                run_id INTEGER NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
                engine TEXT NOT NULL,
                scenario_id TEXT NOT NULL,
                label TEXT NOT NULL,
                target_path TEXT NOT NULL,
                status TEXT NOT NULL,
                duration_ms INTEGER NOT NULL,
                detail TEXT
            );

            CREATE INDEX IF NOT EXISTS idx_check_outcomes_run_id ON check_outcomes(run_id);
            CREATE INDEX IF NOT EXISTS idx_check_outcomes_scenario ON check_outcomes(scenario_id, run_id DESC);

            CREATE TABLE IF NOT EXISTS single_runs (
                target_key TEXT PRIMARY KEY,
                kind TEXT NOT NULL,
                updated_at_ms INTEGER NOT NULL,
                status TEXT NOT NULL,
                result_json TEXT NOT NULL
            );
            "#,
        )
        .map_err(|e| EngineError::Driver(format!("SQLite schema init failed: {e}")))?;

        // Forward-compatible migration for existing SQLite databases created before
        // `http_report_json` and `external_report_json` columns existed.
        for col in ["http_report_json", "external_report_json"] {
            let has_col: bool = conn
                .prepare("PRAGMA table_info(runs)")
                .and_then(|mut stmt| {
                    let names: Vec<String> = stmt
                        .query_map([], |row| row.get::<_, String>(1))?
                        .filter_map(Result::ok)
                        .collect();
                    Ok(names.iter().any(|n| n == col))
                })
                .unwrap_or(false);
            if !has_col {
                conn.execute(&format!("ALTER TABLE runs ADD COLUMN {col} TEXT"), [])
                    .map_err(|e| EngineError::Driver(format!("SQLite schema migration failed ({col}): {e}")))?;
            }
        }

        Ok(Self {
            project_root: project_root.to_path_buf(),
            db_path,
            gitignored,
            conn: Mutex::new(conn),
        })
    }

    fn lock_conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn record_full_run(
        &self,
        engine_filter: &str,
        duration_ms: u64,
        state: &FullCheckResult,
    ) -> Result<RunSummary, EngineError> {
        let mut outcomes: Vec<(&'static str, &BranchExecutionResult)> = Vec::new();
        if let Some(r) = &state.logic_report {
            for item in &r.results {
                outcomes.push(("logic", item));
            }
        }
        if let Some(r) = &state.api_report {
            for item in &r.results {
                outcomes.push(("api", item));
            }
        }
        if let Some(r) = &state.story_report {
            for item in &r.results {
                outcomes.push(("story", item));
            }
        }
        if let Some(r) = &state.driver_report {
            for item in &r.results {
                outcomes.push(("ui", item));
            }
        }
        if let Some(r) = &state.browser_report {
            for item in &r.results {
                let eng = if item.scenario_id.starts_with("browser_story::") {
                    "browser_story"
                } else {
                    "browser_page"
                };
                outcomes.push((eng, item));
            }
        }
        if let Some(r) = &state.http_report {
            for item in &r.results {
                outcomes.push(("http", item));
            }
        }
        if let Some(r) = &state.external_report {
            for item in &r.results {
                outcomes.push(("external", item));
            }
        }

        let total_checks = outcomes.len();
        let passed_checks = outcomes.iter().filter(|(_, r)| r.passed).count();
        let failed_checks = total_checks.saturating_sub(passed_checks);
        let warning_checks = outcomes
            .iter()
            .filter(|(_, r)| classify_branch_status(r) == "warn")
            .count();
        let passed = failed_checks == 0 && total_checks > 0;
        let coverage_percent = state.coverage.as_ref().map(|c| c.overall_percent);
        let created_at_ms = now_epoch_ms();
        let (git_branch, git_commit) = read_git_context(&self.project_root);

        let logic_json = state.logic_report.as_ref().and_then(|r| serde_json::to_string(r).ok());
        let api_json = state.api_report.as_ref().and_then(|r| serde_json::to_string(r).ok());
        let story_json = state.story_report.as_ref().and_then(|r| serde_json::to_string(r).ok());
        let driver_json = state.driver_report.as_ref().and_then(|r| serde_json::to_string(r).ok());
        let browser_json = state.browser_report.as_ref().and_then(|r| serde_json::to_string(r).ok());
        let http_json = state.http_report.as_ref().and_then(|r| serde_json::to_string(r).ok());
        let external_json = state.external_report.as_ref().and_then(|r| serde_json::to_string(r).ok());
        let coverage_json = state.coverage.as_ref().and_then(|c| serde_json::to_string(c).ok());

        let mut conn = self.lock_conn();
        let tx = conn
            .transaction()
            .map_err(|e| EngineError::Driver(format!("SQLite transaction start failed: {e}")))?;

        tx.execute(
            r#"
            INSERT INTO runs (
                created_at_ms, engine_filter, duration_ms, passed,
                total_checks, passed_checks, failed_checks, warning_checks,
                coverage_percent, git_branch, git_commit,
                logic_report_json, api_report_json, story_report_json,
                driver_report_json, browser_report_json,
                http_report_json, external_report_json, coverage_json
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)
            "#,
            params![
                created_at_ms,
                engine_filter,
                duration_ms as i64,
                if passed { 1 } else { 0 },
                total_checks as i64,
                passed_checks as i64,
                failed_checks as i64,
                warning_checks as i64,
                coverage_percent.map(|p| p as i64),
                git_branch,
                git_commit,
                logic_json,
                api_json,
                story_json,
                driver_json,
                browser_json,
                http_json,
                external_json,
                coverage_json,
            ],
        )
        .map_err(|e| EngineError::Driver(format!("SQLite INSERT runs failed: {e}")))?;

        let run_id = tx.last_insert_rowid();
        {
            let mut stmt = tx
                .prepare(
                    r#"
                    INSERT INTO check_outcomes (
                        run_id, engine, scenario_id, label, target_path, status, duration_ms, detail
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                    "#,
                )
                .map_err(|e| EngineError::Driver(format!("SQLite prepare outcomes failed: {e}")))?;

            for (eng, item) in &outcomes {
                let status = classify_branch_status(item);
                let first_fail_or_detail = item
                    .checks
                    .iter()
                    .find(|c| !c.passed)
                    .or_else(|| item.checks.first())
                    .map(|c| format!("{}: {}", c.label, c.detail))
                    .unwrap_or_else(|| item.outcome.clone());
                let _ = stmt.execute(params![
                    run_id,
                    *eng,
                    &item.scenario_id,
                    &item.component,
                    &item.observed.route,
                    status,
                    item.duration_ms as i64,
                    first_fail_or_detail,
                ]);
            }
        }

        // Keep at most the latest 50 runs so the local DB stays tiny and fast
        let _ = tx.execute(
            "DELETE FROM runs WHERE id NOT IN (SELECT id FROM runs ORDER BY id DESC LIMIT 50)",
            [],
        );

        tx.commit()
            .map_err(|e| EngineError::Driver(format!("SQLite commit failed: {e}")))?;

        Ok(RunSummary {
            id: run_id,
            created_at_ms,
            engine_filter: engine_filter.to_string(),
            duration_ms: duration_ms as i64,
            passed,
            total_checks,
            passed_checks,
            failed_checks,
            warning_checks,
            coverage_percent,
            git_branch,
            git_commit,
        })
    }

    pub fn record_single_run(
        &self,
        target_key: &str,
        kind: &str,
        status: &str,
        result_json: &serde_json::Value,
    ) -> Result<(), EngineError> {
        let serialized = serde_json::to_string(result_json)
            .map_err(|e| EngineError::Driver(format!("JSON error in single_run: {e}")))?;
        let conn = self.lock_conn();
        conn.execute(
            r#"
            INSERT INTO single_runs (target_key, kind, updated_at_ms, status, result_json)
            VALUES (?1, ?2, ?3, ?4, ?5)
            ON CONFLICT(target_key) DO UPDATE SET
                kind = excluded.kind,
                updated_at_ms = excluded.updated_at_ms,
                status = excluded.status,
                result_json = excluded.result_json
            "#,
            params![target_key, kind, now_epoch_ms(), status, serialized],
        )
        .map_err(|e| EngineError::Driver(format!("Failed to save SQLite single_run: {e}")))?;
        Ok(())
    }

    /// Hydrates the latest persisted reports on startup (filling each engine slot from the newest run that contains it).
    pub fn load_latest_reports(&self) -> Result<Option<PersistedLatestReports>, EngineError> {
        let conn = self.lock_conn();
        let mut stmt = conn
            .prepare(
                r#"
                SELECT id, created_at_ms, duration_ms,
                       logic_report_json, api_report_json, story_report_json,
                       driver_report_json, browser_report_json,
                       http_report_json, external_report_json
                FROM runs
                ORDER BY id DESC
                LIMIT 12
                "#,
            )
            .map_err(|e| EngineError::Driver(format!("SQLite load_latest_reports failed: {e}")))?;

        let mut rows = stmt
            .query([])
            .map_err(|e| EngineError::Driver(format!("SQLite query failed: {e}")))?;

        let mut out: Option<PersistedLatestReports> = None;
        while let Some(row) = rows
            .next()
            .map_err(|e| EngineError::Driver(format!("SQLite row error: {e}")))?
        {
            let run_id: i64 = row.get(0).unwrap_or(0);
            let created_at_ms: i64 = row.get(1).unwrap_or(0);
            let duration_ms: i64 = row.get(2).unwrap_or(0);
            let logic_j: Option<String> = row.get(3).ok().flatten();
            let api_j: Option<String> = row.get(4).ok().flatten();
            let story_j: Option<String> = row.get(5).ok().flatten();
            let driver_j: Option<String> = row.get(6).ok().flatten();
            let browser_j: Option<String> = row.get(7).ok().flatten();
            let http_j: Option<String> = row.get(8).ok().flatten();
            let external_j: Option<String> = row.get(9).ok().flatten();

            let acc = out.get_or_insert(PersistedLatestReports {
                run_id,
                created_at_ms,
                duration_ms,
                logic_report: None,
                api_report: None,
                story_report: None,
                driver_report: None,
                browser_report: None,
                http_report: None,
                external_report: None,
            });
            if acc.logic_report.is_none() {
                acc.logic_report = logic_j.and_then(|s| serde_json::from_str(&s).ok());
            }
            if acc.api_report.is_none() {
                acc.api_report = api_j.and_then(|s| serde_json::from_str(&s).ok());
            }
            if acc.story_report.is_none() {
                acc.story_report = story_j.and_then(|s| serde_json::from_str(&s).ok());
            }
            if acc.driver_report.is_none() {
                acc.driver_report = driver_j.and_then(|s| serde_json::from_str(&s).ok());
            }
            if acc.browser_report.is_none() {
                acc.browser_report = browser_j.and_then(|s| serde_json::from_str(&s).ok());
            }
            if acc.http_report.is_none() {
                acc.http_report = http_j.and_then(|s| serde_json::from_str(&s).ok());
            }
            if acc.external_report.is_none() {
                acc.external_report = external_j.and_then(|s| serde_json::from_str(&s).ok());
            }

            if acc.logic_report.is_some()
                && acc.api_report.is_some()
                && acc.driver_report.is_some()
                && acc.browser_report.is_some()
                && acc.http_report.is_some()
                && acc.external_report.is_some()
            {
                break;
            }
        }
        Ok(out)
    }

    pub fn load_single_runs(&self) -> Result<serde_json::Map<String, serde_json::Value>, EngineError> {
        let mut map = serde_json::Map::new();
        for (key, _kind, _ts, val) in self.load_single_runs_with_meta()? {
            map.insert(key, val);
        }
        Ok(map)
    }

    pub fn load_single_runs_with_meta(
        &self,
    ) -> Result<Vec<(String, String, i64, serde_json::Value)>, EngineError> {
        let conn = self.lock_conn();
        let mut stmt = conn
            .prepare("SELECT target_key, kind, updated_at_ms, result_json FROM single_runs ORDER BY updated_at_ms ASC LIMIT 200")
            .map_err(|e| EngineError::Driver(format!("SQLite single_runs query failed: {e}")))?;
        let mut rows = stmt
            .query([])
            .map_err(|e| EngineError::Driver(format!("SQLite query failed: {e}")))?;
        let mut out = Vec::new();
        while let Some(row) = rows
            .next()
            .map_err(|e| EngineError::Driver(format!("SQLite row error: {e}")))?
        {
            let key: String = row.get(0).unwrap_or_default();
            let kind: String = row.get(1).unwrap_or_default();
            let updated_at_ms: i64 = row.get(2).unwrap_or(0);
            let raw: String = row.get(3).unwrap_or_default();
            if !key.is_empty() {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                    out.push((key, kind, updated_at_ms, val));
                }
            }
        }
        Ok(out)
    }

    pub fn list_runs(&self, limit: usize) -> Result<HistoryOverview, EngineError> {
        let single_runs = self.load_single_runs().unwrap_or_default();
        let conn = self.lock_conn();

        let total_runs: usize = conn
            .query_row("SELECT COUNT(*) FROM runs", [], |r| r.get::<_, i64>(0))
            .unwrap_or(0) as usize;

        let mut stmt = conn
            .prepare(
                r#"
                SELECT id, created_at_ms, engine_filter, duration_ms, passed,
                       total_checks, passed_checks, failed_checks, warning_checks,
                       coverage_percent, git_branch, git_commit
                FROM runs
                ORDER BY id DESC
                LIMIT ?1
                "#,
            )
            .map_err(|e| EngineError::Driver(format!("SQLite list_runs failed: {e}")))?;

        let runs: Vec<RunSummary> = stmt
            .query_map(params![limit as i64], |row| {
                Ok(RunSummary {
                    id: row.get(0)?,
                    created_at_ms: row.get(1)?,
                    engine_filter: row.get(2)?,
                    duration_ms: row.get(3)?,
                    passed: row.get::<_, i64>(4)? != 0,
                    total_checks: row.get::<_, i64>(5)? as usize,
                    passed_checks: row.get::<_, i64>(6)? as usize,
                    failed_checks: row.get::<_, i64>(7)? as usize,
                    warning_checks: row.get::<_, i64>(8)? as usize,
                    coverage_percent: row.get::<_, Option<i64>>(9)?.map(|v| v as u8),
                    git_branch: row.get(10)?,
                    git_commit: row.get(11)?,
                })
            })
            .map_err(|e| EngineError::Driver(format!("SQLite query_map failed: {e}")))?
            .filter_map(Result::ok)
            .collect();

        // Compute regressions & fixed between latest run and previous run
        let mut regressions = Vec::new();
        let mut fixed = Vec::new();
        if runs.len() >= 2 {
            let curr_id = runs[0].id;
            let prev_id = runs[1].id;
            let curr_map = load_outcomes_map(&conn, curr_id);
            let prev_map = load_outcomes_map(&conn, prev_id);

            for (key, curr) in &curr_map {
                if let Some(prev) = prev_map.get(key) {
                    let prev_ok = prev.status != "fail";
                    let curr_ok = curr.status != "fail";
                    if prev_ok && !curr_ok {
                        regressions.push(RegressionItem {
                            engine: curr.engine.clone(),
                            scenario_id: curr.scenario_id.clone(),
                            label: curr.label.clone(),
                            target_path: curr.target_path.clone(),
                            prev_status: prev.status.clone(),
                            curr_status: curr.status.clone(),
                            detail: curr.detail.clone(),
                        });
                    } else if !prev_ok && curr_ok {
                        fixed.push(RegressionItem {
                            engine: curr.engine.clone(),
                            scenario_id: curr.scenario_id.clone(),
                            label: curr.label.clone(),
                            target_path: curr.target_path.clone(),
                            prev_status: prev.status.clone(),
                            curr_status: curr.status.clone(),
                            detail: curr.detail.clone(),
                        });
                    }
                }
            }
        }

        // Compute flakiness over the last 10 runs (checks that both passed and failed across recent runs)
        let mut flaky = Vec::new();
        if runs.len() >= 3 {
            let recent_ids: Vec<i64> = runs.iter().take(10).map(|r| r.id).collect();
            let min_id = *recent_ids.iter().min().unwrap_or(&0);
            let mut acc: BTreeMap<(String, String), (String, String, usize, usize)> = BTreeMap::new();
            if let Ok(mut fstmt) = conn.prepare(
                "SELECT engine, scenario_id, label, target_path, status FROM check_outcomes WHERE run_id >= ?1",
            ) {
                if let Ok(mut frows) = fstmt.query(params![min_id]) {
                    while let Ok(Some(row)) = frows.next() {
                        let eng: String = row.get(0).unwrap_or_default();
                        let sid: String = row.get(1).unwrap_or_default();
                        let lbl: String = row.get(2).unwrap_or_default();
                        let tp: String = row.get(3).unwrap_or_default();
                        let st: String = row.get(4).unwrap_or_default();
                        let e = acc.entry((eng, sid)).or_insert((lbl, tp, 0, 0));
                        if st == "fail" {
                            e.3 += 1;
                        } else {
                            e.2 += 1;
                        }
                    }
                }
            }
            for ((engine, scenario_id), (label, target_path, pass_count, fail_count)) in acc {
                if pass_count > 0 && fail_count > 0 {
                    flaky.push(FlakyItem {
                        engine,
                        scenario_id,
                        label,
                        target_path,
                        pass_count,
                        fail_count,
                        sample_runs: pass_count + fail_count,
                    });
                }
            }
            flaky.sort_by(|a, b| b.fail_count.cmp(&a.fail_count).then_with(|| a.label.cmp(&b.label)));
        }

        Ok(HistoryOverview {
            db_path: self.db_path.to_string_lossy().to_string(),
            gitignored: self.gitignored,
            total_runs,
            runs,
            regressions,
            fixed,
            flaky,
            single_runs,
        })
    }

    pub fn load_run_by_id(&self, run_id: i64) -> Result<Option<RunDetail>, EngineError> {
        let conn = self.lock_conn();
        let row_opt = conn
            .query_row(
                r#"
                SELECT id, created_at_ms, engine_filter, duration_ms, passed,
                       total_checks, passed_checks, failed_checks, warning_checks,
                       coverage_percent, git_branch, git_commit,
                       logic_report_json, api_report_json, story_report_json,
                       driver_report_json, browser_report_json,
                       http_report_json, external_report_json, coverage_json
                FROM runs
                WHERE id = ?1
                "#,
                params![run_id],
                |row| {
                    let summary = RunSummary {
                        id: row.get(0)?,
                        created_at_ms: row.get(1)?,
                        engine_filter: row.get(2)?,
                        duration_ms: row.get(3)?,
                        passed: row.get::<_, i64>(4)? != 0,
                        total_checks: row.get::<_, i64>(5)? as usize,
                        passed_checks: row.get::<_, i64>(6)? as usize,
                        failed_checks: row.get::<_, i64>(7)? as usize,
                        warning_checks: row.get::<_, i64>(8)? as usize,
                        coverage_percent: row.get::<_, Option<i64>>(9)?.map(|v| v as u8),
                        git_branch: row.get(10)?,
                        git_commit: row.get(11)?,
                    };
                    let logic_j: Option<String> = row.get(12)?;
                    let api_j: Option<String> = row.get(13)?;
                    let story_j: Option<String> = row.get(14)?;
                    let driver_j: Option<String> = row.get(15)?;
                    let browser_j: Option<String> = row.get(16)?;
                    let http_j: Option<String> = row.get(17)?;
                    let external_j: Option<String> = row.get(18)?;
                    let cov_j: Option<String> = row.get(19)?;
                    Ok(RunDetail {
                        summary,
                        logic_report: logic_j.and_then(|s| serde_json::from_str(&s).ok()),
                        api_report: api_j.and_then(|s| serde_json::from_str(&s).ok()),
                        story_report: story_j.and_then(|s| serde_json::from_str(&s).ok()),
                        driver_report: driver_j.and_then(|s| serde_json::from_str(&s).ok()),
                        browser_report: browser_j.and_then(|s| serde_json::from_str(&s).ok()),
                        http_report: http_j.and_then(|s| serde_json::from_str(&s).ok()),
                        external_report: external_j.and_then(|s| serde_json::from_str(&s).ok()),
                        coverage: cov_j.and_then(|s| serde_json::from_str(&s).ok()),
                    })
                },
            )
            .optional()
            .map_err(|e| EngineError::Driver(format!("SQLite load_run_by_id failed: {e}")))?;

        Ok(row_opt)
    }

    pub fn clear_all(&self) -> Result<(), EngineError> {
        let conn = self.lock_conn();
        conn.execute_batch("DELETE FROM check_outcomes; DELETE FROM runs; DELETE FROM single_runs;")
            .map_err(|e| EngineError::Driver(format!("SQLite clear failed: {e}")))?;
        Ok(())
    }
}

struct OutcomeRow {
    engine: String,
    scenario_id: String,
    label: String,
    target_path: String,
    status: String,
    detail: String,
}

fn load_outcomes_map(conn: &Connection, run_id: i64) -> HashMap<(String, String), OutcomeRow> {
    let mut map = HashMap::new();
    let Ok(mut stmt) = conn.prepare(
        "SELECT engine, scenario_id, label, target_path, status, COALESCE(detail, '') FROM check_outcomes WHERE run_id = ?1",
    ) else {
        return map;
    };
    let Ok(mut rows) = stmt.query(params![run_id]) else {
        return map;
    };
    while let Ok(Some(row)) = rows.next() {
        let engine: String = row.get(0).unwrap_or_default();
        let scenario_id: String = row.get(1).unwrap_or_default();
        let label: String = row.get(2).unwrap_or_default();
        let target_path: String = row.get(3).unwrap_or_default();
        let status: String = row.get(4).unwrap_or_default();
        let detail: String = row.get(5).unwrap_or_default();
        map.insert(
            (engine.clone(), scenario_id.clone()),
            OutcomeRow {
                engine,
                scenario_id,
                label,
                target_path,
                status,
                detail,
            },
        );
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;
    use yanluo_driver_proto::{ObservedUiState, OracleCheck};

    fn make_branch(id: &str, comp: &str, passed: bool, warn: bool) -> BranchExecutionResult {
        BranchExecutionResult {
            scenario_id: id.to_string(),
            flow_id: String::new(),
            component: comp.to_string(),
            outcome: if warn { "Chromium (guest · ⚠ Next.js warning)".into() } else { "Chromium (guest)".into() },
            passed,
            blame: if passed { None } else { Some(yanluo_ir::BlameLayer::BrowserDefect) },
            duration_ms: 420,
            checks: vec![OracleCheck {
                label: if warn { "Runtime warning (Next.js)".into() } else { "HTTP 200".into() },
                passed,
                detail: if passed { "OK".into() } else { "HTTP 500".into() },
            }],
            observed: ObservedUiState {
                route: "app/page.tsx".into(),
                ..Default::default()
            },
            trace: vec![],
        }
    }

    #[test]
    fn sqlite_history_creates_gitignore_persists_runs_and_detects_regressions_and_flakiness() {
        let tmp = std::env::temp_dir().join(format!("yanluo_hist_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let store = HistoryStore::open(&tmp).unwrap();
        let gi = tmp.join(".yanluo").join(".gitignore");
        assert!(gi.exists());
        assert!(std::fs::read_to_string(&gi).unwrap().contains('*'));

        let base_spec = yanluo_ir::ProjectSpec {
            project_name: "demo".into(),
            root_dir: tmp.to_string_lossy().to_string(),
            types: BTreeMap::new(),
            states: vec![],
            functions: vec![],
            ui_components: vec![],
            pages: vec![],
            stylesheets: vec![],
            api_routes: vec![],
            http_contracts: vec![],
            env_vars: vec![],
            stories: vec![],
            logic_cases: vec![],
            runtime: None,
            skipped_files: vec![],
        };
        let base_manifest = crate::manifest::build_manifest(&base_spec);
        let base_model = yanluo_model_checker::check_project(&base_spec);
        let base_snap = yanluo_ir::ContractSnapshot::from_spec(&base_spec);
        let mk_state = |b_results: Vec<BranchExecutionResult>| {
            let passed_b = b_results.iter().filter(|r| r.passed).count();
            let total_b = b_results.len();
            FullCheckResult {
                spec: base_spec.clone(),
                model_report: base_model.clone(),
                snapshot: base_snap.clone(),
                snapshot_diff: None,
                manifest: base_manifest.clone(),
                config: yanluo_ir::YanluoProjectConfig::default(),
                active_env: BTreeMap::new(),
                driver_report: None,
                logic_report: None,
                story_report: None,
                api_report: None,
                http_report: None,
                browser_report: Some(DriverVerificationReport {
                    driver: "browser-chromium-driver".into(),
                    passed: passed_b == total_b,
                    total_branches: total_b,
                    passed_branches: passed_b,
                    failed_branches: total_b - passed_b,
                    results: b_results,
                }),
                external_report: None,
                coverage: None,
                overall_passed: passed_b == total_b,
                primary_blame: None,
            }
        };

        // Run 1: both pass (one with warning)
        let s1 = mk_state(vec![
            make_branch("browser::/en::guest", "/en", true, true),
            make_branch("browser::/en/blog::guest", "/en/blog", true, false),
        ]);
        let r1 = store.record_full_run("all", 1200, &s1).unwrap();
        assert!(r1.passed);
        assert_eq!(r1.warning_checks, 1);

        // Run 2: /en/blog regresses to fail
        let s2 = mk_state(vec![
            make_branch("browser::/en::guest", "/en", true, false),
            make_branch("browser::/en/blog::guest", "/en/blog", false, false),
        ]);
        let r2 = store.record_full_run("all", 1300, &s2).unwrap();
        assert!(!r2.passed);
        assert_eq!(r2.failed_checks, 1);

        let ov = store.list_runs(10).unwrap();
        assert_eq!(ov.total_runs, 2);
        assert_eq!(ov.regressions.len(), 1);
        assert_eq!(ov.regressions[0].scenario_id, "browser::/en/blog::guest");

        // Run 3: /en/blog passes again -> fixed + flaky!
        let s3 = mk_state(vec![
            make_branch("browser::/en::guest", "/en", true, false),
            make_branch("browser::/en/blog::guest", "/en/blog", true, false),
        ]);
        store.record_full_run("all", 1100, &s3).unwrap();

        let ov3 = store.list_runs(10).unwrap();
        assert_eq!(ov3.fixed.len(), 1);
        assert_eq!(ov3.flaky.len(), 1);
        assert_eq!(ov3.flaky[0].scenario_id, "browser::/en/blog::guest");

        // Hydrate latest reports from fresh HistoryStore instance (simulating Workbench restart!)
        let store2 = HistoryStore::open(&tmp).unwrap();
        let latest = store2.load_latest_reports().unwrap().expect("latest hydrated");
        assert_eq!(latest.browser_report.unwrap().passed_branches, 2);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn sqlite_migrates_legacy_schema_and_persists_http_and_external_reports() {
        let tmp = std::env::temp_dir().join(format!("yanluo_hist_mig_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join(".yanluo")).unwrap();

        // Create legacy DB WITHOUT http_report_json and external_report_json columns
        let db_path = tmp.join(".yanluo").join("history.sqlite");
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                r#"
                CREATE TABLE runs (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    created_at_ms INTEGER NOT NULL,
                    engine_filter TEXT NOT NULL,
                    duration_ms INTEGER NOT NULL,
                    passed INTEGER NOT NULL,
                    total_checks INTEGER NOT NULL,
                    passed_checks INTEGER NOT NULL,
                    failed_checks INTEGER NOT NULL,
                    warning_checks INTEGER NOT NULL,
                    coverage_percent INTEGER,
                    git_branch TEXT,
                    git_commit TEXT,
                    logic_report_json TEXT,
                    api_report_json TEXT,
                    story_report_json TEXT,
                    driver_report_json TEXT,
                    browser_report_json TEXT,
                    coverage_json TEXT
                );
                "#,
            )
            .unwrap();
        }

        // Opening via HistoryStore must auto-migrate the missing columns
        let store = HistoryStore::open(&tmp).unwrap();
        let base_spec = yanluo_ir::ProjectSpec {
            project_name: "mig-demo".into(),
            root_dir: tmp.to_string_lossy().to_string(),
            types: BTreeMap::new(),
            states: vec![],
            functions: vec![],
            ui_components: vec![],
            pages: vec![],
            stylesheets: vec![],
            api_routes: vec![],
            http_contracts: vec![],
            env_vars: vec![],
            stories: vec![],
            logic_cases: vec![],
            runtime: None,
            skipped_files: vec![],
        };
        let state = FullCheckResult {
            manifest: crate::manifest::build_manifest(&base_spec),
            model_report: yanluo_model_checker::check_project(&base_spec),
            snapshot: yanluo_ir::ContractSnapshot::from_spec(&base_spec),
            snapshot_diff: None,
            config: yanluo_ir::YanluoProjectConfig::default(),
            active_env: BTreeMap::new(),
            spec: base_spec,
            driver_report: None,
            logic_report: None,
            story_report: None,
            api_report: None,
            http_report: Some(DriverVerificationReport {
                driver: "rust-http-driver".into(),
                passed: true,
                total_branches: 1,
                passed_branches: 1,
                failed_branches: 0,
                results: vec![make_branch("http::health::ok", "GET /health", true, false)],
            }),
            browser_report: None,
            external_report: Some(DriverVerificationReport {
                driver: "external-rpc".into(),
                passed: false,
                total_branches: 1,
                passed_branches: 0,
                failed_branches: 1,
                results: vec![make_branch("ext::sim::fail", "UnitySim", false, false)],
            }),
            coverage: None,
            overall_passed: false,
            primary_blame: Some(yanluo_ir::BlameLayer::RuntimeBug),
        };

        let summary = store.record_full_run("all", 250, &state).unwrap();
        assert_eq!(summary.total_checks, 2);
        assert_eq!(summary.failed_checks, 1);

        let latest = store.load_latest_reports().unwrap().expect("hydrated");
        assert_eq!(latest.http_report.as_ref().unwrap().driver, "rust-http-driver");
        assert_eq!(latest.external_report.as_ref().unwrap().driver, "external-rpc");

        let detail = store.load_run_by_id(summary.id).unwrap().expect("run detail");
        assert!(detail.http_report.is_some());
        assert!(detail.external_report.is_some());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
