pub mod auon_core;
pub mod browser;
pub mod external;
pub mod http_api;

use std::path::Path;

use auon_driver_proto::{BranchManifest, DriverVerificationReport};
use auon_ir::{AuonProjectConfig, ProjectSpec};

use crate::{driver_runner, DriverSelection, EngineError, FullCheckResult, RunOptions};

/// Kontext, der jedem modularen Verification-Engine-Plugin beim Ausführen übergeben wird.
pub struct EngineRunContext<'a> {
    pub project_root: &'a Path,
    pub runtime_dir: &'a Path,
    pub manifest: &'a BranchManifest,
    pub spec: &'a ProjectSpec,
    pub config: &'a AuonProjectConfig,
    pub opts: &'a RunOptions,
    pub on_progress: Option<driver_runner::ProgressCallback<'a>>,
}

/// Einheitliches Ergebnis-Delta eines einzelnen Engine-Plugins.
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

/// Modulare Schnittstelle für jedes Run-Tool / Engine-Plugin (Auon Core, HTTP/API, Multi-Browser, External RPC, ...).
/// Neue Run-Tools werden durch Implementieren dieses Traits und Registrieren in `EngineRegistry` angebunden.
pub trait VerificationEnginePlugin: Send + Sync {
    fn id(&self) -> &'static str;
    fn kind(&self) -> &'static str;
    fn label(&self) -> &'static str;

    /// Entscheidet anhand von `RunOptions` (`driver`, `engine_filter`) und `auon.config.json`, ob diese Engine läuft.
    fn is_selected(&self, opts: &RunOptions, config: &AuonProjectConfig) -> bool;

    /// Schätzt die Anzahl der Prüfungen vorab für die Fortschrittsanzeige.
    fn estimate_units(&self, spec: &ProjectSpec, manifest: &BranchManifest, opts: &RunOptions, config: &AuonProjectConfig) -> usize;

    /// Führt die Verifikation dieser Engine aus und liefert ihren Report.
    fn run(&self, ctx: &EngineRunContext<'_>) -> Result<EngineOutput, EngineError>;
}

/// Zentrale Registry aller verfügbaren Engine-Plugins.
pub struct EngineRegistry {
    plugins: Vec<Box<dyn VerificationEnginePlugin>>,
}

impl EngineRegistry {
    pub fn default_registry() -> Self {
        Self {
            plugins: vec![
                Box::new(auon_core::AuonCoreEnginePlugin),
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

    /// Führt alle selektierten Engine-Plugins parallel aus und wendet ihre Ergebnisse auf `FullCheckResult` an.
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
                        .map_err(|_| EngineError::Driver("Engine-Plugin-Thread abgestürzt".into()))
                        .and_then(|r| r)
                })
                .collect()
        });

        for out in outputs {
            out?.apply_to(result);
        }

        // Native Rust HTTP-Contract-Verifier if DriverSelection::Http or All with explicit @http + base_url
        if matches!(opts.driver, DriverSelection::Http | DriverSelection::All)
            && !result.spec.http_contracts.is_empty()
            && result.http_report.is_none()
        {
            if let Some(base_url) = opts.base_url.as_deref() {
                let hr = auon_driver_http::verify_http_contracts(&result.spec, base_url)
                    .map_err(|e| EngineError::Driver(e.to_string()))?;
                result.http_report = Some(hr);
            }
        }

        Ok(())
    }
}
