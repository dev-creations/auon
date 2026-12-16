use auon_driver_proto::BranchManifest;
use auon_ir::{AuonProjectConfig, ProjectSpec};

use crate::{driver_runner, DriverSelection, EngineError, RunOptions};

use super::{EngineOutput, EngineRunContext, VerificationEnginePlugin};

/// Modulares Run-Tool für echte Multi-Browser-E2E-Verifikation (Chromium, Firefox, WebKit/Safari)
/// inkl. aller Pages, co-located `@story` Flows & garantiertem `@cleanup`.
pub struct BrowserEnginePlugin;

impl VerificationEnginePlugin for BrowserEnginePlugin {
    fn id(&self) -> &'static str {
        "browser-e2e"
    }

    fn kind(&self) -> &'static str {
        "browser"
    }

    fn label(&self) -> &'static str {
        "Browser Engine (Playwright)"
    }

    fn is_selected(&self, opts: &RunOptions, config: &AuonProjectConfig) -> bool {
        let filter = opts.engine_filter.as_deref().unwrap_or("all");
        let driver_allows = matches!(opts.driver, DriverSelection::Browser | DriverSelection::All);
        match filter {
            "browser" | "browser-e2e" => true,
            "auon-core" | "http-api" => false,
            _ => {
                driver_allows
                    && config
                        .plugins
                        .engines
                        .iter()
                        .find(|e| e.kind == "browser")
                        .map(|e| e.enabled)
                        .unwrap_or(true)
            }
        }
    }

    fn estimate_units(
        &self,
        spec: &ProjectSpec,
        _manifest: &BranchManifest,
        opts: &RunOptions,
        config: &AuonProjectConfig,
    ) -> usize {
        let cfg = config.plugins.engines.iter().find(|e| e.kind == "browser");
        let browser_count = cfg.map(|e| e.browsers.len().max(1)).unwrap_or(1);
        let has_targeted =
            !opts.only_browser_routes.is_empty() || !opts.only_browser_story_ids.is_empty();
        let base_targets = if has_targeted {
            opts.only_browser_routes.len() + opts.only_browser_story_ids.len()
        } else {
            let scope = cfg.and_then(|e| e.scope.as_deref()).unwrap_or("all_pages");
            let include_stories = cfg.and_then(|e| e.include_stories).unwrap_or(true);
            let page_cnt = spec.pages.iter().filter(|p| !p.route.contains("[...")).count();
            let pages_est = if scope == "smoke" { page_cnt.min(10) } else { page_cnt };
            let stories_est = if include_stories {
                spec.stories.iter().filter(|s| s.target_kind == "page").count()
            } else {
                0
            };
            pages_est + stories_est
        };
        base_targets * browser_count
    }

    fn run(&self, ctx: &EngineRunContext<'_>) -> Result<EngineOutput, EngineError> {
        let has_targeted = !ctx.opts.only_browser_routes.is_empty()
            || !ctx.opts.only_browser_story_ids.is_empty();

        // Pure `DriverSelection::Browser` with explicit `--base-url` and `@ui.action` scenarios
        // (and no targeted page/story filter) uses the JSON-RPC Playwright driver (`browser-driver.mjs`).
        if ctx.opts.driver == DriverSelection::Browser
            && ctx.opts.engine_filter.is_none()
            && !has_targeted
            && !ctx.manifest.scenarios.is_empty()
        {
            let base_url = ctx.opts.base_url.as_deref().ok_or_else(|| {
                EngineError::Driver("Browser-Driver benötigt `--base-url http://...`".to_string())
            })?;
            let browser_script = driver_runner::resolve_browser_driver_script(ctx.runtime_dir);
            if !browser_script.exists() {
                return Err(EngineError::Driver(format!(
                    "Browser-Driver nicht gefunden: {}",
                    browser_script.display()
                )));
            }
            let args = vec![
                browser_script.to_string_lossy().to_string(),
                "--project".to_string(),
                ctx.spec.root_dir.clone(),
            ];
            let mut drv = auon_driver_proto::rpc::StdioJsonRpcDriver::spawn("node", &args)
                .map_err(EngineError::Driver)?;
            let rep = auon_driver_proto::rpc::run_scenarios_with_driver(
                &mut drv,
                &ctx.manifest.scenarios,
                Some(base_url),
                auon_ir::BlameLayer::BrowserDefect,
            )
            .map_err(EngineError::Driver)?;
            return Ok(EngineOutput {
                browser_report: Some(rep),
                ..Default::default()
            });
        }

        if ctx.manifest.routes.is_empty() && ctx.manifest.stories.is_empty() {
            return Ok(EngineOutput::default());
        }

        let rep = driver_runner::run_browser_suite_filtered_with_progress(
            ctx.project_root,
            ctx.runtime_dir,
            ctx.manifest,
            ctx.opts.live_sessions_json.as_deref(),
            &ctx.opts.only_browser_routes,
            &ctx.opts.only_browser_story_ids,
            ctx.on_progress,
        )?;
        Ok(EngineOutput {
            browser_report: Some(rep),
            ..Default::default()
        })
    }
}
