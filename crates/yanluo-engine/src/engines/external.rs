use yanluo_driver_proto::rpc::{run_scenarios_with_driver, StdioJsonRpcDriver};
use yanluo_driver_proto::BranchManifest;
use yanluo_ir::{YanluoProjectConfig, BlameLayer, ProjectSpec};

use crate::{DriverSelection, EngineError, RunOptions};

use super::{EngineOutput, EngineRunContext, VerificationEnginePlugin};

/// Modular run tool for arbitrary external JSON-RPC 2.0 drivers (`--driver external --external-driver "..."`).
pub struct ExternalRpcEnginePlugin;

impl VerificationEnginePlugin for ExternalRpcEnginePlugin {
    fn id(&self) -> &'static str {
        "external-rpc"
    }

    fn kind(&self) -> &'static str {
        "external"
    }

    fn label(&self) -> &'static str {
        "External JSON-RPC Driver"
    }

    fn is_selected(&self, opts: &RunOptions, _config: &YanluoProjectConfig) -> bool {
        opts.driver == DriverSelection::External
    }

    fn estimate_units(
        &self,
        _spec: &ProjectSpec,
        manifest: &BranchManifest,
        _opts: &RunOptions,
        _config: &YanluoProjectConfig,
    ) -> usize {
        manifest.scenarios.len()
    }

    fn run(&self, ctx: &EngineRunContext<'_>) -> Result<EngineOutput, EngineError> {
        let cmd_str = ctx.opts.external_driver_cmd.as_deref().ok_or_else(|| {
            EngineError::Driver(
                "--driver external requires --external-driver \"<command>\"".to_string(),
            )
        })?;
        let parts = crate::split_command_line(cmd_str);
        if parts.is_empty() {
            return Err(EngineError::Driver("Empty --external-driver command".into()));
        }
        let mut drv = StdioJsonRpcDriver::spawn(&parts[0], &parts[1..])
            .map_err(EngineError::Driver)?;
        let rep = run_scenarios_with_driver(
            &mut drv,
            &ctx.manifest.scenarios,
            ctx.opts.base_url.as_deref(),
            BlameLayer::RuntimeBug,
        )
        .map_err(EngineError::Driver)?;
        Ok(EngineOutput {
            external_report: Some(rep),
            ..Default::default()
        })
    }
}
