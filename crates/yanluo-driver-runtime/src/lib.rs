use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::Path;
use thiserror::Error;

use yanluo_driver_proto::rpc::RuntimeTraceEvent;
use yanluo_ir::{BlameLayer, InvariantKind, ProjectSpec};
use yanluo_model_checker::expr::eval_invariant_on_json;

#[derive(Debug, Error)]
pub enum RuntimeVerifyError {
    #[error("I/O error while reading trace file: {0}")]
    Io(#[from] std::io::Error),
    #[error("Invalid JSONL trace line {line}: {message}")]
    Parse { line: usize, message: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeVerificationReport {
    pub driver: String,
    pub passed: bool,
    pub total_flows: usize,
    pub passed_flows: usize,
    pub environment_drifts: usize,
    pub runtime_bugs: usize,
    pub primary_blame: Option<BlameLayer>,
    pub findings: Vec<RuntimeFinding>,
    pub repro_scenarios: Vec<MinimalReproScenario>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeFinding {
    pub flow_id: String,
    pub blame: BlameLayer,
    pub code: String,
    pub message: String,
    pub timestamp_ms: u64,
}

/// Automatically extracted minimal repro scenario for every detected `RUNTIME_BUG` (M4).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MinimalReproScenario {
    pub flow_id: String,
    pub violated_invariant: String,
    pub steps: Vec<ReproStep>,
    pub failing_state: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReproStep {
    pub at_ms: u64,
    pub kind: String,
    pub name: Option<String>,
    pub outcome: Option<String>,
    pub duration_ms: Option<u64>,
}

/// Parses a JSONL file (one `RuntimeTraceEvent` line per event) and verifies all flows.
pub fn verify_trace_file(
    spec: &ProjectSpec,
    trace_path: &Path,
) -> Result<RuntimeVerificationReport, RuntimeVerifyError> {
    let raw = std::fs::read_to_string(trace_path)?;
    let events = parse_jsonl_traces(&raw)?;
    Ok(verify_runtime_traces(spec, &events))
}

pub fn parse_jsonl_traces(jsonl: &str) -> Result<Vec<RuntimeTraceEvent>, RuntimeVerifyError> {
    let mut events = Vec::new();
    for (idx, line) in jsonl.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let ev: RuntimeTraceEvent =
            serde_json::from_str(trimmed).map_err(|e| RuntimeVerifyError::Parse {
                line: idx + 1,
                message: e.to_string(),
            })?;
        events.push(ev);
    }
    Ok(events)
}

/// Correlates parallel runtime traces by `flow_id`, checks `within` time budgets,
/// external `@assumes`/outcome contracts (`ENVIRONMENT_DRIFT`), as well as `@always` & `@eventually` invariants
/// (`RUNTIME_BUG` including automatic minimal repro export).
pub fn verify_runtime_traces(
    spec: &ProjectSpec,
    events: &[RuntimeTraceEvent],
) -> RuntimeVerificationReport {
    let mut by_flow: BTreeMap<String, Vec<&RuntimeTraceEvent>> = BTreeMap::new();
    for ev in events {
        by_flow.entry(ev.flow_id.clone()).or_default().push(ev);
    }
    for list in by_flow.values_mut() {
        list.sort_by_key(|e| e.timestamp_ms);
    }

    let mut findings = Vec::new();
    let mut repro_scenarios = Vec::new();
    let mut passed_flows = 0usize;
    let mut env_drift_flows = 0usize;
    let mut runtime_bug_flows = 0usize;

    let all_invariants: Vec<&yanluo_ir::InvariantRule> = spec
        .states
        .iter()
        .flat_map(|s| s.invariants.iter())
        .collect();

    for (flow_id, flow_events) in &by_flow {
        let mut flow_has_drift = false;
        let mut flow_has_bug = false;
        let mut first_drift_ts: Option<u64> = None;

        // 1. Check external effect assumptions, timeouts (`within`), and declared outcomes -> ENVIRONMENT_DRIFT
        for ev in flow_events {
            if let Some(viol) = &ev.assumption_violated {
                flow_has_drift = true;
                first_drift_ts.get_or_insert(ev.timestamp_ms);
                findings.push(RuntimeFinding {
                    flow_id: flow_id.clone(),
                    blame: BlameLayer::EnvironmentDrift,
                    code: "YANLUO_RT_ASSUME".into(),
                    message: format!("External runtime assumption violated: {viol}"),
                    timestamp_ms: ev.timestamp_ms,
                });
            }

            if ev.kind == "effect_result" {
                if let Some(eff_name) = &ev.name {
                    if let Some(func) = spec.find_function(eff_name) {
                        if let Some(ret) = &func.returns {
                            // Latency budget check
                            if let (Some(budget), Some(actual)) = (ret.within_ms, ev.duration_ms) {
                                if actual > budget {
                                    flow_has_drift = true;
                                    first_drift_ts.get_or_insert(ev.timestamp_ms);
                                    findings.push(RuntimeFinding {
                                        flow_id: flow_id.clone(),
                                        blame: BlameLayer::EnvironmentDrift,
                                        code: "YANLUO_RT_TIMEOUT".into(),
                                        message: format!(
                                            "Effect `{eff_name}` exceeded time budget: {actual}ms > {budget}ms"
                                        ),
                                        timestamp_ms: ev.timestamp_ms,
                                    });
                                }
                            }
                            // Undeclared outcome check
                            if let Some(out) = &ev.outcome {
                                if !ret.outcomes.is_empty()
                                    && !ret.outcomes.iter().any(|o| o.name == *out)
                                {
                                    flow_has_drift = true;
                                    first_drift_ts.get_or_insert(ev.timestamp_ms);
                                    findings.push(RuntimeFinding {
                                        flow_id: flow_id.clone(),
                                        blame: BlameLayer::EnvironmentDrift,
                                        code: "YANLUO_RT_OUTCOME".into(),
                                        message: format!(
                                            "Effect `{eff_name}` returned undeclared outcome `{out}`"
                                        ),
                                        timestamp_ms: ev.timestamp_ms,
                                    });
                                }
                            }
                        }
                    } else if let Some(hc) = spec.http_contracts.iter().find(|h| &h.name == eff_name || &h.path == eff_name) {
                        if let (Some(budget), Some(actual)) = (hc.within_ms, ev.duration_ms) {
                            if actual > budget {
                                flow_has_drift = true;
                                first_drift_ts.get_or_insert(ev.timestamp_ms);
                                findings.push(RuntimeFinding {
                                    flow_id: flow_id.clone(),
                                    blame: BlameLayer::EnvironmentDrift,
                                    code: "YANLUO_RT_TIMEOUT".into(),
                                    message: format!(
                                        "HTTP effect `{eff_name}` exceeded time budget: {actual}ms > {budget}ms"
                                    ),
                                    timestamp_ms: ev.timestamp_ms,
                                });
                            }
                        }
                    }
                }
            }
        }

        // 2. Check @always invariants across every state_snapshot
        let snapshots: Vec<&RuntimeTraceEvent> = flow_events
            .iter()
            .copied()
            .filter(|e| e.kind == "state_snapshot" || !e.state.is_empty())
            .collect();

        for inv in &all_invariants {
            match inv.kind {
                InvariantKind::Always => {
                    for snap in &snapshots {
                        if let Some(false) = eval_invariant_on_json(&inv.expression, &snap.state) {
                            let caused_by_drift = first_drift_ts
                                .map(|dt| dt <= snap.timestamp_ms)
                                .unwrap_or(false);
                            let blame = if caused_by_drift {
                                flow_has_drift = true;
                                BlameLayer::EnvironmentDrift
                            } else {
                                flow_has_bug = true;
                                BlameLayer::RuntimeBug
                            };
                            findings.push(RuntimeFinding {
                                flow_id: flow_id.clone(),
                                blame,
                                code: "YANLUO_RT_ALWAYS".into(),
                                message: format!(
                                    "@always invariant `{}` violated at t={}ms (state: {:?})",
                                    inv.expression, snap.timestamp_ms, snap.state
                                ),
                                timestamp_ms: snap.timestamp_ms,
                            });
                            if blame == BlameLayer::RuntimeBug {
                                repro_scenarios.push(build_repro(
                                    flow_id,
                                    &inv.expression,
                                    flow_events,
                                    &snap.state,
                                ));
                            }
                            break;
                        }
                    }
                }
                InvariantKind::Eventually => {
                    if let Some((trigger_expr, target_expr)) = split_eventually(&inv.expression) {
                        let budget = inv.within_ms.unwrap_or(5000);
                        for (idx, snap) in snapshots.iter().enumerate() {
                            if let Some(true) = eval_invariant_on_json(trigger_expr, &snap.state) {
                                let t_start = snap.timestamp_ms;
                                let satisfied = snapshots[idx + 1..].iter().any(|later| {
                                    later.timestamp_ms <= t_start + budget
                                        && eval_invariant_on_json(target_expr, &later.state)
                                            == Some(true)
                                });
                                if !satisfied {
                                    let caused_by_drift = first_drift_ts.is_some();
                                    let blame = if caused_by_drift {
                                        flow_has_drift = true;
                                        BlameLayer::EnvironmentDrift
                                    } else {
                                        flow_has_bug = true;
                                        BlameLayer::RuntimeBug
                                    };
                                    findings.push(RuntimeFinding {
                                        flow_id: flow_id.clone(),
                                        blame,
                                        code: "YANLUO_RT_EVENTUALLY".into(),
                                        message: format!(
                                            "@eventually invariant `{}` not satisfied within {}ms from t={}ms",
                                            inv.expression, budget, t_start
                                        ),
                                        timestamp_ms: t_start,
                                    });
                                    if blame == BlameLayer::RuntimeBug {
                                        repro_scenarios.push(build_repro(
                                            flow_id,
                                            &inv.expression,
                                            flow_events,
                                            &snap.state,
                                        ));
                                    }
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }

        if flow_has_bug {
            runtime_bug_flows += 1;
        } else if flow_has_drift {
            env_drift_flows += 1;
        } else {
            passed_flows += 1;
        }
    }

    let primary_blame = if runtime_bug_flows > 0 {
        Some(BlameLayer::RuntimeBug)
    } else if env_drift_flows > 0 {
        Some(BlameLayer::EnvironmentDrift)
    } else {
        None
    };

    RuntimeVerificationReport {
        driver: "rust-runtime-trace-driver".into(),
        passed: findings.is_empty(),
        total_flows: by_flow.len(),
        passed_flows,
        environment_drifts: env_drift_flows,
        runtime_bugs: runtime_bug_flows,
        primary_blame,
        findings,
        repro_scenarios,
    }
}

fn split_eventually(expr: &str) -> Option<(&str, &str)> {
    let (left, right) = expr.split_once("=>")?;
    Some((left.trim(), right.trim()))
}

fn build_repro(
    flow_id: &str,
    invariant: &str,
    flow_events: &[&RuntimeTraceEvent],
    failing_state: &Map<String, Value>,
) -> MinimalReproScenario {
    let steps = flow_events
        .iter()
        .filter(|e| e.kind == "action_start" || e.kind == "effect_call" || e.kind == "effect_result")
        .map(|e| ReproStep {
            at_ms: e.timestamp_ms,
            kind: e.kind.clone(),
            name: e.name.clone(),
            outcome: e.outcome.clone(),
            duration_ms: e.duration_ms,
        })
        .collect();
    MinimalReproScenario {
        flow_id: flow_id.to_string(),
        violated_invariant: invariant.to_string(),
        steps,
        failing_state: failing_state.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yanluo_ir::*;

    fn sample_spec() -> ProjectSpec {
        let loc = SourceLocation {
            file: "session.ts".into(),
            line: 1,
            col: 1,
        };
        ProjectSpec {
            project_name: "rt-demo".into(),
            root_dir: ".".into(),
            types: BTreeMap::new(),
            states: vec![StateContract {
                name: "Session".into(),
                doc: None,
                fields: vec![
                    FieldDef { name: "route".into(), ty: "string".into(), optional: false },
                    FieldDef { name: "user".into(), ty: "string | null".into(), optional: false },
                    FieldDef { name: "submitting".into(), ty: "boolean".into(), optional: false },
                ],
                invariants: vec![
                    InvariantRule {
                        kind: InvariantKind::Always,
                        expression: r#"route == "/dashboard" => user != null"#.into(),
                        within_ms: None,
                        location: loc.clone(),
                    },
                    InvariantRule {
                        kind: InvariantKind::Eventually,
                        expression: "submitting => within 5s !submitting".into(),
                        within_ms: Some(5000),
                        location: loc.clone(),
                    },
                ],
                location: loc.clone(),
            }],
            functions: vec![FunctionContract {
                name: "registerUser".into(),
                doc: None,
                module_path: "src/lib/auth.ts".into(),
                is_async: true,
                is_stub: false,
                is_server_action: false,
                is_default_export: false,
                member_target: None,
                params: vec![],
                return_type: None,
                throws: vec![],
                returns: Some(ReturnContract {
                    is_async: true,
                    within_ms: Some(2000),
                    outcomes: vec![
                        OutcomeSpec { name: "ok".into(), fields: vec![], detail: None },
                        OutcomeSpec { name: "email_taken".into(), fields: vec![], detail: None },
                    ],
                }),
                assumes: vec![],
                location: loc,
            }],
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
        }
    }

    #[test]
    fn distinguishes_environment_drift_from_runtime_bug_and_exports_repro() {
        let spec = sample_spec();
        let jsonl = r#"
{"flow_id":"flow_ok","timestamp_ms":10,"kind":"action_start","name":"submit"}
{"flow_id":"flow_ok","timestamp_ms":20,"kind":"state_snapshot","state":{"route":"/register","user":null,"submitting":true}}
{"flow_id":"flow_ok","timestamp_ms":120,"kind":"effect_result","name":"registerUser","outcome":"ok","duration_ms":100}
{"flow_id":"flow_ok","timestamp_ms":130,"kind":"state_snapshot","state":{"route":"/dashboard","user":"u_1","submitting":false}}

{"flow_id":"flow_drift","timestamp_ms":10,"kind":"action_start","name":"submit"}
{"flow_id":"flow_drift","timestamp_ms":2500,"kind":"effect_result","name":"registerUser","outcome":"ok","duration_ms":2490}
{"flow_id":"flow_drift","timestamp_ms":2510,"kind":"state_snapshot","state":{"route":"/dashboard","user":"u_2","submitting":false}}

{"flow_id":"flow_bug","timestamp_ms":10,"kind":"action_start","name":"submit"}
{"flow_id":"flow_bug","timestamp_ms":20,"kind":"state_snapshot","state":{"route":"/register","user":null,"submitting":true}}
{"flow_id":"flow_bug","timestamp_ms":90,"kind":"effect_result","name":"registerUser","outcome":"email_taken","duration_ms":70}
{"flow_id":"flow_bug","timestamp_ms":100,"kind":"state_snapshot","state":{"route":"/dashboard","user":null,"submitting":false}}
"#;
        let events = parse_jsonl_traces(jsonl).unwrap();
        let report = verify_runtime_traces(&spec, &events);
        assert_eq!(report.total_flows, 3);
        assert_eq!(report.passed_flows, 1);
        assert_eq!(report.environment_drifts, 1);
        assert_eq!(report.runtime_bugs, 1);
        assert_eq!(report.primary_blame, Some(BlameLayer::RuntimeBug));
        assert_eq!(report.repro_scenarios.len(), 1);
        assert_eq!(report.repro_scenarios[0].flow_id, "flow_bug");
    }
}
