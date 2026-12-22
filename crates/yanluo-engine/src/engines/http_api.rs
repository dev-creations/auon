use yanluo_driver_proto::BranchManifest;
use yanluo_ir::{YanluoProjectConfig, ProjectSpec};

use crate::{driver_runner, DriverSelection, EngineError, RunOptions};

use super::{EngineOutput, EngineRunContext, VerificationEnginePlugin};

/// Modular run tool for HTTP / API route verification (live HTTP or in-process) including auth accounts.
pub struct HttpApiEnginePlugin;

impl VerificationEnginePlugin for HttpApiEnginePlugin {
    fn id(&self) -> &'static str {
        "http-api"
    }

    fn kind(&self) -> &'static str {
        "http-api"
    }

    fn label(&self) -> &'static str {
        "HTTP / API Engine"
    }

    fn is_selected(&self, opts: &RunOptions, config: &YanluoProjectConfig) -> bool {
        if !matches!(
            opts.driver,
            DriverSelection::CodeUi | DriverSelection::Http | DriverSelection::All
        ) {
            return false;
        }
        let filter = opts.engine_filter.as_deref().unwrap_or("all");
        match filter {
            "http-api" => true,
            "yanluo-core" | "browser" | "browser-e2e" => false,
            _ => config
                .plugins
                .engines
                .iter()
                .find(|e| e.kind == "http-api" || e.id == "http-api")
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
        manifest.http_contracts.iter().map(|h| h.cases.len()).sum::<usize>()
            + manifest.api_routes.iter().map(|r| r.methods.len()).sum::<usize>()
    }

    fn run(&self, ctx: &EngineRunContext<'_>) -> Result<EngineOutput, EngineError> {
        if ctx.manifest.api_routes.is_empty() && ctx.manifest.http_contracts.is_empty() {
            return Ok(EngineOutput::default());
        }
        if ctx.opts.driver == DriverSelection::Http {
            let base_url = ctx.opts.base_url.as_deref().ok_or_else(|| {
                EngineError::Driver("HTTP driver requires `--base-url http://...`".to_string())
            })?;
            if !ctx.spec.http_contracts.is_empty() {
                let hr = yanluo_driver_http::verify_http_contracts(ctx.spec, base_url)
                    .map_err(|e| EngineError::Driver(e.to_string()))?;
                return Ok(EngineOutput {
                    http_report: Some(hr),
                    ..Default::default()
                });
            }
        }
        let rep = driver_runner::run_api_verification_with_options(
            ctx.project_root,
            ctx.runtime_dir,
            ctx.manifest,
            ctx.opts.live_sessions_json.as_deref(),
            ctx.on_progress,
        )?;
        Ok(EngineOutput {
            api_report: Some(rep),
            ..Default::default()
        })
    }
}
