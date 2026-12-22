use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::Instant;

const MAX_RPC_LINE_BYTES: usize = 16 * 1024 * 1024; // 16 MiB

use yanluo_ir::{routes_match, BlameLayer, UiExpectedEffect};

use crate::{
    BranchExecutionResult, DriverCapabilities, DriverVerificationReport, ExecutableBranchScenario,
    ObservedUiState, OracleCheck, TraceEvent,
};

pub const PROTOCOL_VERSION: &str = "yanluo-driver-v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    pub id: u64,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: String,
    pub id: u64,
    #[serde(default)]
    pub result: Option<Value>,
    #[serde(default)]
    pub error: Option<JsonRpcError>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcError {
    pub code: i32,
    pub message: String,
    #[serde(default)]
    pub data: Option<Value>,
}

/// Runtime event in the unified `yanluo-driver-v1` format (used by `driver.trace_batch`,
/// `yanluo-driver-runtime`, and the Next.js Trace SDK).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeTraceEvent {
    pub flow_id: String,
    pub timestamp_ms: u64,
    /// `"action_start"` | `"effect_call"` | `"effect_result"` | `"state_snapshot"` | `"error"`
    pub kind: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub outcome: Option<String>,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    #[serde(default)]
    pub status_code: Option<u16>,
    #[serde(default)]
    pub state: Map<String, Value>,
    #[serde(default)]
    pub assumption_violated: Option<String>,
}

/// Unified Rust trait for all active drivers (Code-UI, HTTP, Browser, Unity, Custom).
pub trait VerificationDriver {
    fn capabilities(&mut self) -> Result<DriverCapabilities, String>;
    fn reset(&mut self, route: &str, flow_id: &str, base_url: Option<&str>) -> Result<(), String>;
    fn perform(&mut self, scenario: &ExecutableBranchScenario) -> Result<Vec<TraceEvent>, String>;
    fn observe(&mut self) -> Result<ObservedUiState, String>;
    fn list_branches(&mut self) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }
    fn shutdown(&mut self) {}
}

/// Out-of-process JSON-RPC 2.0 client over `stdin`/`stdout` for arbitrary external drivers
/// (e.g. Playwright browser driver, Unity C# bridge, custom CLI drivers).
pub struct StdioJsonRpcDriver {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl StdioJsonRpcDriver {
    pub fn spawn(program: &str, args: &[String]) -> Result<Self, String> {
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to start external driver `{program}`: {e}"))?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Failed to open driver stdin".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Failed to open driver stdout".to_string())?;
        // Drain stderr continuously in a background thread so noisy drivers never deadlock on a full pipe buffer.
        if let Some(mut stderr) = child.stderr.take() {
            std::thread::spawn(move || {
                let mut sink = [0u8; 4096];
                while let Ok(n) = stderr.read(&mut sink) {
                    if n == 0 {
                        break;
                    }
                }
            });
        }

        Ok(Self {
            child,
            stdin,
            stdout: BufReader::new(stdout),
            next_id: 1,
        })
    }

    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next_id;
        self.next_id += 1;
        let req = JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id,
            method: method.to_string(),
            params,
        };
        let line = serde_json::to_string(&req).map_err(|e| format!("JSON serialization error: {e}"))?;
        writeln!(self.stdin, "{line}")
            .map_err(|e| format!("Failed to send request `{method}` to driver: {e}"))?;
        self.stdin
            .flush()
            .map_err(|e| format!("Failed to flush driver stdin: {e}"))?;

        let mut resp_bytes = Vec::new();
        let bytes = (&mut self.stdout)
            .take((MAX_RPC_LINE_BYTES as u64).saturating_add(1))
            .read_until(b'\n', &mut resp_bytes)
            .map_err(|e| format!("Failed to read driver response for `{method}`: {e}"))?;
        if bytes == 0 {
            return Err(format!(
                "External driver terminated unexpectedly during `{method}`"
            ));
        }
        if resp_bytes.len() > MAX_RPC_LINE_BYTES {
            return Err(format!(
                "External driver response for `{method}` exceeded {MAX_RPC_LINE_BYTES} bytes"
            ));
        }
        let resp_line = String::from_utf8(resp_bytes)
            .map_err(|e| format!("Driver response for `{method}` is not valid UTF-8: {e}"))?;
        let resp: JsonRpcResponse = serde_json::from_str(resp_line.trim()).map_err(|e| {
            format!(
                "Invalid JSON-RPC response for `{method}` ({e}): {}",
                resp_line.trim()
            )
        })?;
        if let Some(err) = resp.error {
            return Err(format!("Driver error ({}): {}", err.code, err.message));
        }
        Ok(resp.result.unwrap_or(Value::Null))
    }
}

impl Drop for StdioJsonRpcDriver {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl VerificationDriver for StdioJsonRpcDriver {
    fn capabilities(&mut self) -> Result<DriverCapabilities, String> {
        let val = self.call("driver.capabilities", json!({}))?;
        serde_json::from_value(val).map_err(|e| format!("Invalid DriverCapabilities: {e}"))
    }

    fn reset(&mut self, route: &str, flow_id: &str, base_url: Option<&str>) -> Result<(), String> {
        let _ = self.call(
            "driver.reset",
            json!({
                "route": route,
                "flow_id": flow_id,
                "base_url": base_url,
            }),
        )?;
        Ok(())
    }

    fn perform(&mut self, scenario: &ExecutableBranchScenario) -> Result<Vec<TraceEvent>, String> {
        let val = self.call("driver.perform", json!({ "scenario": scenario }))?;
        if let Some(trace_val) = val.get("trace") {
            let trace: Vec<TraceEvent> =
                serde_json::from_value(trace_val.clone()).unwrap_or_default();
            return Ok(trace);
        }
        Ok(Vec::new())
    }

    fn observe(&mut self) -> Result<ObservedUiState, String> {
        let val = self.call("driver.observe", json!({}))?;
        serde_json::from_value(val).map_err(|e| format!("Invalid ObservedUiState: {e}"))
    }

    fn list_branches(&mut self) -> Result<Vec<String>, String> {
        let val = self.call("driver.list_branches", json!({}))?;
        if let Some(arr) = val.get("branches") {
            return serde_json::from_value(arr.clone()).unwrap_or_else(|_| Ok(Vec::new()));
        }
        Ok(Vec::new())
    }

    fn shutdown(&mut self) {
        let _ = self.call("driver.shutdown", json!({}));
    }
}

/// Runs the same `SpecIR` scenarios against any `yanluo-driver-v1` driver
/// (e.g. browser driver, Unity bridge, or custom driver) and evaluates all oracles uniformly.
pub fn run_scenarios_with_driver(
    driver: &mut dyn VerificationDriver,
    scenarios: &[ExecutableBranchScenario],
    base_url: Option<&str>,
    blame_on_fail: BlameLayer,
) -> Result<DriverVerificationReport, String> {
    let caps = driver.capabilities()?;
    let mut results = Vec::new();

    for scenario in scenarios {
        let started = Instant::now();
        let flow_id = if scenario.flow_id.is_empty() {
            format!("flow_{}", scenario.id)
        } else {
            scenario.flow_id.clone()
        };

        driver.reset(&scenario.route, &flow_id, base_url)?;
        let trace = driver.perform(scenario)?;
        let observed = driver.observe()?;
        let checks = evaluate_observed_state(scenario, &observed);
        let passed = checks.iter().all(|c| c.passed);

        results.push(BranchExecutionResult {
            scenario_id: scenario.id.clone(),
            flow_id,
            component: scenario.component.clone(),
            outcome: scenario.outcome.clone(),
            passed,
            blame: if passed { None } else { Some(blame_on_fail) },
            duration_ms: started.elapsed().as_millis() as u64,
            observed,
            checks,
            trace,
        });
    }

    driver.shutdown();

    let passed_branches = results.iter().filter(|r| r.passed).count();
    let total_branches = results.len();
    Ok(DriverVerificationReport {
        driver: caps.driver_name,
        passed: passed_branches == total_branches,
        total_branches,
        passed_branches,
        failed_branches: total_branches - passed_branches,
        results,
    })
}

pub fn evaluate_observed_state(
    scenario: &ExecutableBranchScenario,
    observed: &ObservedUiState,
) -> Vec<OracleCheck> {
    let mut checks = Vec::new();

    if let Some(err) = &observed.uncaught_error {
        checks.push(OracleCheck {
            label: "no_uncaught_error".into(),
            passed: false,
            detail: format!("Uncaught runtime error: {err}"),
        });
    } else {
        checks.push(OracleCheck {
            label: "no_uncaught_error".into(),
            passed: true,
            detail: "No uncaught runtime error".into(),
        });
    }

    checks.push(OracleCheck {
        label: "no_stuck_submitting".into(),
        passed: !observed.final_submitting,
        detail: if observed.final_submitting {
            "Submitting state remained stuck after completion".into()
        } else {
            "Submitting state cleanly reset".into()
        },
    });

    for eff in &scenario.expectations {
        match eff {
            UiExpectedEffect::Route { path } => {
                let ok = routes_match(path, &observed.route);
                checks.push(OracleCheck {
                    label: format!("route \"{path}\""),
                    passed: ok,
                    detail: if ok {
                        format!("Route is \"{}\"", observed.route)
                    } else {
                        format!("Expected \"{path}\", observed \"{}\"", observed.route)
                    },
                });
            }
            UiExpectedEffect::ShowSlot {
                slot,
                contains_field,
            } => {
                let slot_text = if slot == "error" {
                    observed
                        .error_text
                        .as_deref()
                        .or_else(|| observed.slots.get(slot).map(|s| s.as_str()))
                } else {
                    observed.slots.get(slot).map(|s| s.as_str())
                };
                match (slot_text, contains_field) {
                    (None, _) | (Some(""), _) => checks.push(OracleCheck {
                        label: match contains_field {
                            Some(f) => format!("show {slot}({f})"),
                            None => format!("show {slot}"),
                        },
                        passed: false,
                        detail: format!("UI slot \"{slot}\" was not rendered"),
                    }),
                    (Some(txt), Some(field)) => {
                        let expected_str = scenario
                            .injected_payload
                            .as_ref()
                            .and_then(|p| p.get(field))
                            .and_then(|v| v.as_str())
                            .unwrap_or(field.as_str());
                        let ok = txt.contains(expected_str);
                        checks.push(OracleCheck {
                            label: format!("show {slot}({field})"),
                            passed: ok,
                            detail: if ok {
                                format!("Slot \"{slot}\" contains \"{expected_str}\"")
                            } else {
                                format!(
                                    "Slot \"{slot}\" shows \"{txt}\", but does not contain \"{expected_str}\""
                                )
                            },
                        });
                    }
                    (Some(txt), None) => checks.push(OracleCheck {
                        label: format!("show {slot}"),
                        passed: true,
                        detail: format!("Slot \"{slot}\" visible: \"{txt}\""),
                    }),
                }
            }
            UiExpectedEffect::ShowText { text } => {
                let body = observed.body_text.as_deref().unwrap_or("");
                let ok = body.contains(text.as_str());
                checks.push(OracleCheck {
                    label: format!("show text(\"{text}\")"),
                    passed: ok,
                    detail: if ok {
                        format!("Text \"{text}\" found in DOM")
                    } else {
                        format!("Text \"{text}\" not found in DOM")
                    },
                });
            }
            UiExpectedEffect::HideSlot { slot } => {
                let present = observed
                    .slots
                    .get(slot)
                    .map(|s| !s.is_empty())
                    .unwrap_or(false);
                checks.push(OracleCheck {
                    label: format!("hide {slot}"),
                    passed: !present,
                    detail: if !present {
                        format!("Slot \"{slot}\" is hidden")
                    } else {
                        format!("Slot \"{slot}\" is unexpectedly visible")
                    },
                });
            }
            UiExpectedEffect::NotCalled { function } => {
                let called = observed.called_effects.iter().any(|c| c == function);
                checks.push(OracleCheck {
                    label: format!("!{function}"),
                    passed: !called,
                    detail: if !called {
                        format!("Effect \"{function}\" was not called")
                    } else {
                        format!("Effect \"{function}\" was unexpectedly called")
                    },
                });
            }
            UiExpectedEffect::Called { function } => {
                let called = observed.called_effects.iter().any(|c| c == function);
                checks.push(OracleCheck {
                    label: format!("call {function}"),
                    passed: called,
                    detail: if called {
                        format!("Effect \"{function}\" was called")
                    } else {
                        format!("Effect \"{function}\" was not called")
                    },
                });
            }
            UiExpectedEffect::Raw { .. } => {}
        }
    }

    checks
}
