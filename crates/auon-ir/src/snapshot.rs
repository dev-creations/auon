use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

use crate::types::{ProjectSpec, TypeKind, UiExpectedEffect};

/// Normalisierter, refactoring-stabiler Contract-Snapshot (ohne Zeilennummern oder Dateipfade).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContractSnapshot {
    pub schema_version: u32,
    pub hash: String,
    pub types: BTreeMap<String, CanonicalType>,
    pub states: BTreeMap<String, CanonicalState>,
    pub functions: BTreeMap<String, CanonicalFunction>,
    pub ui_actions: BTreeMap<String, CanonicalUiAction>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub http_contracts: BTreeMap<String, CanonicalHttpContract>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub stories: BTreeMap<String, CanonicalStory>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub logic_cases: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CanonicalStory {
    pub title: String,
    pub target_kind: String,
    pub target: String,
    pub env_overrides: BTreeMap<String, String>,
    pub step_count: usize,
    pub steps_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CanonicalHttpContract {
    pub method: String,
    pub path: String,
    pub within_ms: Option<u64>,
    pub cases: BTreeMap<String, u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CanonicalType {
    pub kind: TypeKind,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CanonicalState {
    pub fields: BTreeMap<String, String>,
    pub invariants: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CanonicalFunction {
    pub is_async: bool,
    pub params: Vec<String>,
    pub return_type: Option<String>,
    pub throws: Vec<String>,
    pub within_ms: Option<u64>,
    pub outcomes: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CanonicalUiAction {
    pub component: String,
    pub trigger: String,
    pub target_function: Option<String>,
    pub branches: BTreeMap<String, Vec<UiExpectedEffect>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SnapshotDiff {
    pub identical: bool,
    pub previous_hash: String,
    pub current_hash: String,
    pub changes: Vec<SnapshotChange>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SnapshotChange {
    pub kind: String,
    pub target: String,
    pub detail: String,
}

impl ContractSnapshot {
    pub fn from_spec(spec: &ProjectSpec) -> Self {
        let mut types = BTreeMap::new();
        for (name, def) in &spec.types {
            types.insert(name.clone(), CanonicalType { kind: def.kind.clone() });
        }

        let mut states = BTreeMap::new();
        for st in &spec.states {
            let mut fields = BTreeMap::new();
            for f in &st.fields {
                fields.insert(f.name.clone(), f.ty.clone());
            }
            let mut invariants: Vec<String> = st
                .invariants
                .iter()
                .map(|inv| {
                    let prefix = match inv.kind {
                        crate::InvariantKind::Always => "always",
                        crate::InvariantKind::Eventually => "eventually",
                    };
                    format!("{prefix}: {}", inv.expression)
                })
                .collect();
            invariants.sort();
            states.insert(st.name.clone(), CanonicalState { fields, invariants });
        }

        let mut functions = BTreeMap::new();
        for func in &spec.functions {
            let params: Vec<String> = func
                .params
                .iter()
                .map(|p| match &p.constraint {
                    Some(c) => format!("{}:{} [{}]", p.name, p.ts_type, c),
                    None => format!("{}:{}", p.name, p.ts_type),
                })
                .collect();

            let mut throws: Vec<String> = func
                .throws
                .iter()
                .map(|t| match &t.error_type {
                    Some(et) => format!("{{{et}}} {}", t.condition),
                    None => t.condition.clone(),
                })
                .collect();
            throws.sort();

            let mut outcomes = BTreeMap::new();
            let mut within_ms = None;
            if let Some(ret) = &func.returns {
                within_ms = ret.within_ms;
                for o in &ret.outcomes {
                    let mut fields = o.fields.clone();
                    fields.sort();
                    outcomes.insert(o.name.clone(), fields);
                }
            }

            functions.insert(
                func.name.clone(),
                CanonicalFunction {
                    is_async: func.is_async,
                    params,
                    return_type: func.return_type.clone(),
                    throws,
                    within_ms,
                    outcomes,
                },
            );
        }

        let mut ui_actions = BTreeMap::new();
        for comp in &spec.ui_components {
            for act in &comp.actions {
                let key = format!("{}::{}", comp.name, act.trigger);
                let mut branches = BTreeMap::new();
                for br in &act.branches {
                    branches.insert(br.outcome.clone(), br.effects.clone());
                }
                ui_actions.insert(
                    key,
                    CanonicalUiAction {
                        component: comp.name.clone(),
                        trigger: act.trigger.clone(),
                        target_function: act.target_function.clone(),
                        branches,
                    },
                );
            }
        }

        let mut http_contracts = BTreeMap::new();
        for hc in &spec.http_contracts {
            let key = format!("{} {}", hc.method, hc.path);
            let mut cases = BTreeMap::new();
            for c in &hc.cases {
                cases.insert(c.name.clone(), c.expected_status);
            }
            http_contracts.insert(
                key,
                CanonicalHttpContract {
                    method: hc.method.clone(),
                    path: hc.path.clone(),
                    within_ms: hc.within_ms,
                    cases,
                },
            );
        }

        let mut stories = BTreeMap::new();
        for st in &spec.stories {
            stories.insert(
                st.id.clone(),
                CanonicalStory {
                    title: st.title.clone(),
                    target_kind: st.target_kind.clone(),
                    target: st.target.clone(),
                    env_overrides: st.env_overrides.clone(),
                    step_count: st.steps.len(),
                    steps_json: serde_json::to_string(&st.steps).unwrap_or_default(),
                },
            );
        }

        let mut logic_cases = BTreeMap::new();
        for lc in &spec.logic_cases {
            let key = format!("{}::{}", lc.function_name, lc.case_name);
            let val = format!(
                "({}) => {}",
                lc.args_json,
                lc.expected_json
                    .as_deref()
                    .map(|s| s.to_string())
                    .or_else(|| lc.expected_throws.as_ref().map(|t| format!("throws({t})")))
                    .unwrap_or_default()
            );
            logic_cases.insert(key, val);
        }

        let mut snapshot = Self {
            schema_version: 1,
            hash: String::new(),
            types,
            states,
            functions,
            ui_actions,
            http_contracts,
            stories,
            logic_cases,
        };
        snapshot.hash = snapshot.compute_hash();
        snapshot
    }

    fn compute_hash(&self) -> String {
        let mut clone = self.clone();
        clone.hash.clear();
        let canonical = serde_json::to_string(&clone).unwrap_or_default();
        let mut hasher = Sha256::new();
        hasher.update(canonical.as_bytes());
        hex::encode(hasher.finalize())
    }

    pub fn diff(&self, current: &Self) -> SnapshotDiff {
        if self.hash == current.hash {
            return SnapshotDiff {
                identical: true,
                previous_hash: self.hash.clone(),
                current_hash: current.hash.clone(),
                changes: Vec::new(),
            };
        }

        let mut changes = Vec::new();

        for (k, old_fn) in &self.functions {
            match current.functions.get(k) {
                None => changes.push(SnapshotChange {
                    kind: "removed_function".into(),
                    target: k.clone(),
                    detail: format!("Funktions-Contract `{k}` wurde entfernt"),
                }),
                Some(new_fn) if old_fn != new_fn => {
                    for outcome in old_fn.outcomes.keys() {
                        if !new_fn.outcomes.contains_key(outcome) {
                            changes.push(SnapshotChange {
                                kind: "removed_outcome".into(),
                                target: format!("{k}.{outcome}"),
                                detail: format!("Outcome `{outcome}` aus `{k}` entfernt"),
                            });
                        }
                    }
                    for outcome in new_fn.outcomes.keys() {
                        if !old_fn.outcomes.contains_key(outcome) {
                            changes.push(SnapshotChange {
                                kind: "added_outcome".into(),
                                target: format!("{k}.{outcome}"),
                                detail: format!("Neues Outcome `{outcome}` zu `{k}` hinzugefügt"),
                            });
                        }
                    }
                    if old_fn.throws != new_fn.throws {
                        changes.push(SnapshotChange {
                            kind: "changed_throws".into(),
                            target: k.clone(),
                            detail: format!(
                                "@throws in `{k}` geändert ({:?} -> {:?})",
                                old_fn.throws, new_fn.throws
                            ),
                        });
                    }
                    if old_fn.within_ms != new_fn.within_ms {
                        changes.push(SnapshotChange {
                            kind: "changed_timeout".into(),
                            target: k.clone(),
                            detail: format!(
                                "Zeitbudget in `{k}` geändert ({:?}ms -> {:?}ms)",
                                old_fn.within_ms, new_fn.within_ms
                            ),
                        });
                    }
                }
                _ => {}
            }
        }
        for k in current.functions.keys() {
            if !self.functions.contains_key(k) {
                changes.push(SnapshotChange {
                    kind: "added_function".into(),
                    target: k.clone(),
                    detail: format!("Neuer Funktions-Contract `{k}` hinzugefügt"),
                });
            }
        }

        for (k, old_act) in &self.ui_actions {
            match current.ui_actions.get(k) {
                None => changes.push(SnapshotChange {
                    kind: "removed_ui_action".into(),
                    target: k.clone(),
                    detail: format!("UI-Action `{k}` entfernt"),
                }),
                Some(new_act) if old_act != new_act => {
                    for (br, old_eff) in &old_act.branches {
                        match new_act.branches.get(br) {
                            None => changes.push(SnapshotChange {
                                kind: "removed_ui_branch".into(),
                                target: format!("{k}::{br}"),
                                detail: format!("UI-Branch `{br}` in `{k}` entfernt"),
                            }),
                            Some(new_eff) if old_eff != new_eff => changes.push(SnapshotChange {
                                kind: "changed_ui_branch".into(),
                                target: format!("{k}::{br}"),
                                detail: format!("Erwartetes UI-Verhalten für `{k}::{br}` geändert"),
                            }),
                            _ => {}
                        }
                    }
                    for br in new_act.branches.keys() {
                        if !old_act.branches.contains_key(br) {
                            changes.push(SnapshotChange {
                                kind: "added_ui_branch".into(),
                                target: format!("{k}::{br}"),
                                detail: format!("Neuer UI-Branch `{br}` in `{k}` hinzugefügt"),
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        for k in current.ui_actions.keys() {
            if !self.ui_actions.contains_key(k) {
                changes.push(SnapshotChange {
                    kind: "added_ui_action".into(),
                    target: k.clone(),
                    detail: format!("Neue UI-Action `{k}` hinzugefügt"),
                });
            }
        }

        for (k, old_st) in &self.states {
            match current.states.get(k) {
                None => changes.push(SnapshotChange {
                    kind: "removed_state".into(),
                    target: k.clone(),
                    detail: format!("State-Contract `{k}` entfernt"),
                }),
                Some(new_st) if old_st != new_st => changes.push(SnapshotChange {
                    kind: "changed_state".into(),
                    target: k.clone(),
                    detail: format!("State/Invarianten in `{k}` geändert"),
                }),
                _ => {}
            }
        }
        for k in current.states.keys() {
            if !self.states.contains_key(k) {
                changes.push(SnapshotChange {
                    kind: "added_state".into(),
                    target: k.clone(),
                    detail: format!("Neuer State-Contract `{k}` hinzugefügt"),
                });
            }
        }

        for (k, old_hc) in &self.http_contracts {
            match current.http_contracts.get(k) {
                None => changes.push(SnapshotChange {
                    kind: "removed_http_contract".into(),
                    target: k.clone(),
                    detail: format!("HTTP-Contract `{k}` entfernt"),
                }),
                Some(new_hc) if old_hc != new_hc => changes.push(SnapshotChange {
                    kind: "changed_http_contract".into(),
                    target: k.clone(),
                    detail: format!("HTTP-Contract `{k}` geändert"),
                }),
                _ => {}
            }
        }
        for k in current.http_contracts.keys() {
            if !self.http_contracts.contains_key(k) {
                changes.push(SnapshotChange {
                    kind: "added_http_contract".into(),
                    target: k.clone(),
                    detail: format!("Neuer HTTP-Contract `{k}` hinzugefügt"),
                });
            }
        }

        if changes.is_empty() {
            changes.push(SnapshotChange {
                kind: "changed_types".into(),
                target: "types".into(),
                detail: "Typ-Definitionen haben sich geändert".into(),
            });
        }

        SnapshotDiff {
            identical: false,
            previous_hash: self.hash.clone(),
            current_hash: current.hash.clone(),
            changes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::SourceLocation;
    use crate::types::*;

    fn sample_spec(line: usize, include_email_taken: bool) -> ProjectSpec {
        let mut outcomes = vec![
            OutcomeSpec { name: "ok".into(), fields: vec!["userId".into()], detail: None },
            OutcomeSpec { name: "weak_password".into(), fields: vec!["reason".into()], detail: None },
        ];
        if include_email_taken {
            outcomes.push(OutcomeSpec { name: "email_taken".into(), fields: vec![], detail: None });
        }
        ProjectSpec {
            project_name: "demo".into(),
            root_dir: "/tmp/a".into(),
            types: BTreeMap::new(),
            states: vec![],
            functions: vec![FunctionContract {
                name: "registerUser".into(),
                doc: Some("doc".into()),
                module_path: "src/lib/auth.ts".into(),
                is_async: true,
                is_stub: false,
                is_server_action: false,
                is_default_export: false,
                member_target: None,
                params: vec![],
                return_type: Some("RegisterResult".into()),
                throws: vec![ThrowSpec { error_type: None, condition: "password.length < 8".into() }],
                returns: Some(ReturnContract { is_async: true, within_ms: Some(2000), outcomes }),
                assumes: vec![],
                location: SourceLocation { file: "src/lib/auth.ts".into(), line, col: 1 },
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
    fn snapshot_ignores_line_numbers_and_root_dir() {
        let mut s1 = sample_spec(10, true);
        let mut s2 = sample_spec(99, true);
        s1.root_dir = "C:/a".into();
        s2.root_dir = "D:/b".into();
        let snap1 = ContractSnapshot::from_spec(&s1);
        let snap2 = ContractSnapshot::from_spec(&s2);
        assert_eq!(snap1.hash, snap2.hash);
        assert!(snap1.diff(&snap2).identical);
    }

    #[test]
    fn snapshot_detects_removed_outcome() {
        let snap1 = ContractSnapshot::from_spec(&sample_spec(10, true));
        let snap2 = ContractSnapshot::from_spec(&sample_spec(10, false));
        let diff = snap1.diff(&snap2);
        assert!(!diff.identical);
        assert!(diff.changes.iter().any(|c| c.kind == "removed_outcome" && c.target == "registerUser.email_taken"));
    }
}
