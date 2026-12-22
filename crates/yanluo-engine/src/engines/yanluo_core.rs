use yanluo_driver_proto::BranchManifest;
use yanluo_ir::{YanluoProjectConfig, ProjectSpec};

use crate::{driver_runner, DriverSelection, EngineError, RunOptions};

use super::{EngineOutput, EngineRunContext, VerificationEnginePlugin};

/// Modular run tool for Yanluo Core:
/// deterministic `@case` business logic + isolated `@ui.action` sandbox branch & race verification.
pub struct YanluoCoreEnginePlugin;

impl VerificationEnginePlugin for YanluoCoreEnginePlugin {
    fn id(&self) -> &'static str {
        "yanluo-core"
    }

    fn kind(&self) -> &'static str {
        "yanluo-core"
    }

    fn label(&self) -> &'static str {
        "Yanluo Core"
    }

    fn is_selected(&self, opts: &RunOptions, config: &YanluoProjectConfig) -> bool {
        if !matches!(opts.driver, DriverSelection::CodeUi | DriverSelection::All) {
            return false;
        }
        let filter = opts.engine_filter.as_deref().unwrap_or("all");
        match filter {
            "yanluo-core" => true,
            "http-api" | "browser" | "browser-e2e" => false,
            _ => config
                .plugins
                .engines
                .iter()
                .find(|e| e.kind == "yanluo-core" || e.id == "yanluo-core")
                .map(|e| e.enabled)
                .unwrap_or(true),
        }
    }

    fn estimate_units(
        &self,
        _spec: &ProjectSpec,
        manifest: &BranchManifest,
        _opts: &RunOptions,
        _config: &YanluoProjectConfig,
    ) -> usize {
        manifest.logic_cases.len() + manifest.scenarios.len()
    }

    fn run(&self, ctx: &EngineRunContext<'_>) -> Result<EngineOutput, EngineError> {
        let has_ui = !ctx.manifest.scenarios.is_empty();
        let has_logic = !ctx.manifest.logic_cases.is_empty();

        let (ui_res, logic_res) = std::thread::scope(|s| {
            let h_ui = if has_ui {
                Some(s.spawn(|| {
                    driver_runner::run_headless_verification_with_progress(
                        ctx.project_root,
                        ctx.runtime_dir,
                        ctx.manifest,
                        ctx.on_progress,
                    )
                }))
            } else {
                None
            };
            let h_logic = if has_logic {
                Some(s.spawn(|| {
                    driver_runner::run_logic_verification_with_progress(
                        ctx.project_root,
                        ctx.runtime_dir,
                        ctx.manifest,
                        ctx.on_progress,
                    )
                }))
            } else {
                None
            };

            let r_ui = h_ui.map(|h| {
                h.join()
                    .map_err(|_| EngineError::Driver("UI verifier thread panicked".into()))
                    .and_then(|r| r)
            });
            let r_logic = h_logic.map(|h| {
                h.join()
                    .map_err(|_| EngineError::Driver("Logic verifier thread panicked".into()))
                    .and_then(|r| r)
            });
            (r_ui, r_logic)
        });

        Ok(EngineOutput {
            driver_report: match ui_res {
                Some(Ok(rep)) => Some(rep),
                Some(Err(err)) => return Err(err),
                None => None,
            },
            logic_report: match logic_res {
                Some(Ok(rep)) => Some(rep),
                Some(Err(err)) => return Err(err),
                None => None,
            },
            ..Default::default()
        })
    }
}
