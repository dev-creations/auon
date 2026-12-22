pub mod yanluo_core;
pub mod browser;
pub mod external;
pub mod http_api;

use std::path::Path;

use yanluo_driver_proto::{BranchManifest, DriverVerificationReport};
use yanluo_ir::{YanluoProjectConfig, ProjectSpec};

use crate::{driver_runner, DriverSelection, EngineError, FullCheckResult, RunOptions};

/// Context passed to each modular verification engine plugin when executing.
pub struct EngineRunContext<'a> {
    pub project_root: &'a Path,
    pub runtime_dir: &'a Path,
    pub manifest: &'a BranchManifest,
    pub spec: &'a ProjectSpec,
    pub config: &'a YanluoProjectConfig,
    pub opts: &'a RunOptions,
    pub on_progress: Option<driver_runner::ProgressCallback<'a>>,
}

/// Unified result delta produced by a single engine plugin.
#[derive(Debug, Default)]
pub struct EngineOutput {
    pub logic_report: Option<DriverVerificationReport>,
    pub driver_report: Option<DriverVerificationReport>,
    pub api_report: Option<DriverVerificationReport>,
    pub http_report: Option<DriverVerificationReport>,
    pub browser_report: Option<DriverVerificationReport>,
    pub external_report: Option<DriverVerificationReport>,
}

impl EngineOutput {
    pub fn apply_to(self, target: &mut FullCheckResult) {
        if self.logic_report.is_some() {
            target.logic_report = self.logic_report;
        }
        if self.driver_report.is_some() {
            target.driver_report = self.driver_report;
        }
        if self.api_report.is_some() {
            target.api_report = self.api_report;
        }
        if self.http_report.is_some() {
            target.http_report = self.http_report;
        }
        if self.browser_report.is_some() {
            target.browser_report = self.browser_report;
        }
        if self.external_report.is_some() {
            target.external_report = self.external_report;
        }
    }
}

/// Modular interface for every run tool / engine plugin (Yanluo Core, HTTP/API, Multi-Browser, External RPC, ...).
/// New run tools are integrated by implementing this trait and registering them in `EngineRegistry`.
pub trait VerificationEnginePlugin: Send + Sync {
    fn id(&self) -> &'static str;
    fn kind(&self) -> &'static str;
    fn label(&self) -> &'static str;

    /// Decides whether this engine runs based on `RunOptions` (`driver`, `engine_filter`) and `yanluo.config.json`.
    fn is_selected(&self, opts: &RunOptions, config: &YanluoProjectConfig) -> bool;

    /// Estimates the number of check units up front for progress reporting.
    fn estimate_units(&self, spec: &ProjectSpec, manifest: &BranchManifest, opts: &RunOptions, config: &YanluoProjectConfig) -> usize;

    /// Runs this engine's verification and returns its report.
    fn run(&self, ctx: &EngineRunContext<'_>) -> Result<EngineOutput, EngineError>;
}

/// Central registry of all available engine plugins.
pub struct EngineRegistry {
    plugins: Vec<Box<dyn VerificationEnginePlugin>>,
}

impl EngineRegistry {
    pub fn default_registry() -> Self {
        Self {
            plugins: vec![
                Box::new(yanluo_core::YanluoCoreEnginePlugin),
                Box::new(http_api::HttpApiEnginePlugin),
                Box::new(browser::BrowserEnginePlugin),
                Box::new(external::ExternalRpcEnginePlugin),
            ],
        }
    }

    pub fn register(&mut self, plugin: Box<dyn VerificationEnginePlugin>) {
        self.plugins.push(plugin);
    }

    pub fn plugins(&self) -> &[Box<dyn VerificationEnginePlugin>] {
        &self.plugins
    }

    /// Runs all selected engine plugins in parallel and applies their outputs to `FullCheckResult`.
    pub fn run_selected_parallel(
        &self,
        project_root: &Path,
        runtime_dir: &Path,
        opts: &RunOptions,
        on_progress: Option<driver_runner::ProgressCallback<'_>>,
        result: &mut FullCheckResult,
    ) -> Result<(), EngineError> {
        let selected: Vec<&dyn VerificationEnginePlugin> = self
            .plugins
            .iter()
            .map(|p| p.as_ref())
            .filter(|p| p.is_selected(opts, &result.config))
            .collect();

        let manifest_ref = &result.manifest;
        let spec_ref = &result.spec;
        let config_ref = &result.config;

        let outputs: Vec<Result<EngineOutput, EngineError>> = std::thread::scope(|s| {
            let mut handles = Vec::with_capacity(selected.len());
            for plugin in selected {
                handles.push(s.spawn(move || {
                    let ctx = EngineRunContext {
                        project_root,
                        runtime_dir,
                        manifest: manifest_ref,
                        spec: spec_ref,
                        config: config_ref,
                        opts,
                        on_progress,
                    };
                    plugin.run(&ctx)
                }));
            }
            handles
                .into_iter()
                .map(|h| {
                    h.join()
                        .map_err(|_| EngineError::Driver("Engine plugin thread panicked".into()))
                        .and_then(|r| r)
                })
                .collect()
        });

        for out in outputs {
            out?.apply_to(result);
        }

        // Native Rust HTTP-Contract-Verifier if DriverSelection::Http or All with explicit @http + base_url
        let http_allowed = matches!(
            opts.engine_filter.as_deref(),
            None | Some("all") | Some("http-api")
        );
        if http_allowed
            && matches!(opts.driver, DriverSelection::Http | DriverSelection::All)
            && !result.spec.http_contracts.is_empty()
            && result.http_report.is_none()
        {
            if let Some(base_url) = opts.base_url.as_deref() {
                let hr = yanluo_driver_http::verify_http_contracts(&result.spec, base_url)
                    .map_err(|e| EngineError::Driver(e.to_string()))?;
                result.http_report = Some(hr);
            }
        }

        Ok(())
    }
}
