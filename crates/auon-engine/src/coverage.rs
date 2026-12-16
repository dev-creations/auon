use std::collections::{BTreeMap, HashSet};

use auon_driver_proto::DriverVerificationReport;
use auon_ir::{
    CoverageDimension, CoverageGap, CoverageReport, DomainCoverageRow, ProjectSpec, UiComponentSpec,
};

fn pct(covered: usize, total: usize) -> u8 {
    if total == 0 {
        return 100;
    }
    ((covered * 100) / total).min(100) as u8
}

fn derive_domain(path_or_route: &str) -> &'static str {
    let p = path_or_route.replace('\\', "/").to_lowercase();
    let checks: [(&str, &[&str]); 11] = [
        ("Admin", &["/admin", "admin/"]),
        ("Auth", &["/login", "/register", "/auth", "(auth)", "password", "sign-in", "signup"]),
        ("Dashboard", &["/dashboard", "dashboard"]),
        ("Decks", &["/decks", "deck"]),
        ("Goals", &["/goals", "goal"]),
        ("Practice & SRS", &["/practice", "/training", "/review", "srs", "flashcard", "quiz"]),
        ("Dictionary", &["/dictionary", "vocable", "hanzi", "pinyin"]),
        ("Blog & Resources", &["/grammar", "/resources", "/blog", "/courses"]),
        ("Pricing & Billing", &["/pricing", "/subscription", "plan-selector", "stripe"]),
        ("Profile & Account", &["/profile", "/settings", "account"]),
        ("Newsletter & Feedback", &["newsletter", "feedback", "report-content"]),
    ];
    for (label, patterns) in checks {
        if patterns.iter().any(|kw| p.contains(kw)) {
            return label;
        }
    }
    "App / Sonstige"
}

fn is_interactive_component(c: &UiComponentSpec) -> bool {
    if !c.is_client || !c.is_exported {
        return false;
    }
    if !c.actions.is_empty() {
        return true;
    }
    let ex = &c.extracted_ui;
    !ex.inputs.is_empty()
        || !ex.fetch_calls.is_empty()
        || !ex.triggers.is_empty()
        || !ex.called_functions.is_empty()
}

fn has_network_or_form(c: &UiComponentSpec) -> bool {
    let ex = &c.extracted_ui;
    !ex.fetch_calls.is_empty() || !ex.inputs.is_empty()
}

pub fn compute_coverage(
    spec: &ProjectSpec,
    logic_report: Option<&DriverVerificationReport>,
    api_report: Option<&DriverVerificationReport>,
    story_report: Option<&DriverVerificationReport>,
    driver_report: Option<&DriverVerificationReport>,
    browser_report: Option<&DriverVerificationReport>,
) -> CoverageReport {
    let mut gaps: Vec<CoverageGap> = Vec::new();

    // Index verified results
    let browser_passed_files: HashSet<String> = browser_report
        .map(|r| {
            r.results
                .iter()
                .filter(|b| b.passed && !b.scenario_id.starts_with("browser_story::"))
                .map(|b| b.observed.route.to_lowercase())
                .collect()
        })
        .unwrap_or_default();
    let browser_warn_files: HashSet<String> = browser_report
        .map(|r| {
            r.results
                .iter()
                .filter(|b| {
                    b.passed
                        && (b.outcome.contains("Liste leer")
                            || b.checks.iter().any(|c| c.label.contains("Keine Test-Entität")))
                })
                .map(|b| b.observed.route.to_lowercase())
                .collect()
        })
        .unwrap_or_default();
    let api_passed_files: HashSet<String> = api_report
        .map(|r| {
            r.results
                .iter()
                .filter(|b| b.passed)
                .map(|b| b.observed.route.to_lowercase())
                .collect()
        })
        .unwrap_or_default();
    let story_targets_page: HashSet<String> = spec
        .stories
        .iter()
        .filter(|s| s.target_kind == "page")
        .map(|s| s.target.to_lowercase())
        .collect();
    let story_targets_comp: HashSet<String> = spec
        .stories
        .iter()
        .filter(|s| s.target_kind == "component")
        .map(|s| s.target.to_lowercase())
        .collect();
    let http_contract_paths: HashSet<String> = spec
        .http_contracts
        .iter()
        .map(|h| h.path.to_lowercase())
        .collect();

    // Domain aggregator
    #[derive(Default)]
    struct DomAcc {
        pages_covered: usize,
        pages_total: usize,
        apis_covered: usize,
        apis_total: usize,
        inter_covered: usize,
        inter_total: usize,
        stories: usize,
    }
    let mut domains_map: BTreeMap<String, DomAcc> = BTreeMap::new();

    // 1. Pages coverage (exclude catchall)
    let concrete_pages: Vec<_> = spec
        .pages
        .iter()
        .filter(|p| !p.route.contains("[..."))
        .collect();
    let mut pages_covered = 0usize;
    let mut pages_with_story = 0usize;
    let mut pages_browser_verified = 0usize;

    for p in &concrete_pages {
        let dom = derive_domain(&format!("{} {}", p.route, p.file_path)).to_string();
        let acc = domains_map.entry(dom.clone()).or_default();
        acc.pages_total += 1;

        let has_story = story_targets_page.contains(&p.route.to_lowercase());
        let has_browser = browser_passed_files.contains(&p.file_path.to_lowercase());
        let is_warn = browser_warn_files.contains(&p.file_path.to_lowercase());
        if has_story {
            pages_with_story += 1;
        }
        if has_browser {
            pages_browser_verified += 1;
        }
        if has_story || (has_browser && !is_warn) {
            pages_covered += 1;
            acc.pages_covered += 1;
        }

        if is_warn {
            gaps.push(CoverageGap {
                priority: "high".to_string(),
                category: "browser".to_string(),
                domain: dom,
                title: format!("Page {} ohne echte Test-Entität", p.route),
                path: p.file_path.clone(),
                reason: "Eltern-Liste enthält aktuell 0 Datensätze (⚠ WARN / 404 auf Fallback-ID).".to_string(),
                recommendation: "Test-Datensatz anlegen oder feste ID über `route_params` in `auon.config.json` hinterlegen.".to_string(),
                action_kind: Some("browser_page".to_string()),
                action_target: Some(p.file_path.clone()),
            });
        } else if !has_story && !has_browser {
            let is_important = p.route.contains("/admin")
                || p.route.contains("/dashboard")
                || p.route.contains("/decks")
                || p.route.contains("/practice")
                || p.route.contains("/pricing");
            gaps.push(CoverageGap {
                priority: if is_important { "medium" } else { "low" }.to_string(),
                category: "page".to_string(),
                domain: dom,
                title: format!("Page {} noch ungeprüft", p.route),
                path: p.file_path.clone(),
                reason: "Weder ein `@story`-Vertrag noch ein abgeschlossener Chromium-E2E-Check vorhanden.".to_string(),
                recommendation: "Chromium-Suite starten oder einen `@story`-Flow für diese Seite definieren.".to_string(),
                action_kind: Some("browser_page".to_string()),
                action_target: Some(p.file_path.clone()),
            });
        }
    }

    // 2. API Routes coverage
    let mut apis_covered = 0usize;
    let mut apis_with_contract = 0usize;
    for a in &spec.api_routes {
        let dom = derive_domain(&a.route).to_string();
        let acc = domains_map.entry(dom.clone()).or_default();
        acc.apis_total += 1;

        let has_contract = http_contract_paths.contains(&a.route.to_lowercase());
        let has_verified = api_passed_files.contains(&a.file_path.to_lowercase());
        if has_contract {
            apis_with_contract += 1;
        }
        if has_contract || has_verified {
            apis_covered += 1;
            acc.apis_covered += 1;
        }

        if !has_contract && a.requires_auth {
            gaps.push(CoverageGap {
                priority: "high".to_string(),
                category: "api".to_string(),
                domain: dom,
                title: format!("Auth-API {} ohne expliziten @http-Vertrag", a.route),
                path: a.file_path.clone(),
                reason: format!(
                    "Geschützte API ({}) wird nur generisch auf Auth-Guard geprüft; Antwort-Schema/Business-Felder sind nicht per @http abgesichert.",
                    a.methods.join("/")
                ),
                recommendation: "Ergänze `@http` JSDoc-Vertrag in `route.ts` oder prüfe die Route im API-Inspector.".to_string(),
                action_kind: Some("api".to_string()),
                action_target: Some(a.file_path.clone()),
            });
        } else if !has_contract && !has_verified {
            gaps.push(CoverageGap {
                priority: "medium".to_string(),
                category: "api".to_string(),
                domain: dom,
                title: format!("API {} noch ohne Laufzeit-Check", a.route),
                path: a.file_path.clone(),
                reason: "Weder `@http`-Vertrag noch abgeschlossener HTTP/API-Check im aktuellen Lauf.".to_string(),
                recommendation: "Starte `▶ HTTP / API` oder öffne den API-Inspector für einen Live-Check.".to_string(),
                action_kind: Some("api".to_string()),
                action_target: Some(a.file_path.clone()),
            });
        }
    }

    // 3. Interactive UI Components coverage
    let interactive_comps: Vec<_> = spec
        .ui_components
        .iter()
        .filter(|c| is_interactive_component(c))
        .collect();
    let mut inter_covered = 0usize;

    for c in &interactive_comps {
        let dom = derive_domain(&c.module_path).to_string();
        let acc = domains_map.entry(dom.clone()).or_default();
        acc.inter_total += 1;

        let has_action = !c.actions.is_empty();
        let has_story = story_targets_comp.contains(&c.name.to_lowercase());
        if has_action || has_story {
            inter_covered += 1;
            acc.inter_covered += 1;
        } else if has_network_or_form(c) {
            let has_fetch = !c.extracted_ui.fetch_calls.is_empty();
            gaps.push(CoverageGap {
                priority: if has_fetch { "high" } else { "medium" }.to_string(),
                category: "component".to_string(),
                domain: dom,
                title: format!("<{} /> ohne @ui.action / @story", c.name),
                path: c.module_path.clone(),
                reason: if has_fetch {
                    "Interaktive Client-Komponente mit `fetch()`-Aufrufen, aber ohne UI-Vertrag oder User Story.".to_string()
                } else {
                    "Formular-/Eingabe-Komponente ohne `@ui.action`-Vertrag oder `@story`-Flow.".to_string()
                },
                recommendation: "Komponente in der Sandbox öffnen und `@ui.action` oder `@story` ergänzen.".to_string(),
                action_kind: Some("component".to_string()),
                action_target: Some(format!("{}::{}", c.name, c.module_path)),
            });
        }
    }

    // 4. Stories (real Chromium E2E) & Business Logic
    for st in &spec.stories {
        let dom = derive_domain(&format!("{} {}", st.feature, st.target)).to_string();
        domains_map.entry(dom).or_default().stories += 1;
    }

    let logic_total = spec.logic_cases.len();
    let logic_passed = logic_report.map(|r| r.passed_branches).unwrap_or(0);
    let browser_story_results: Vec<_> = browser_report
        .map(|r| {
            r.results
                .iter()
                .filter(|b| b.scenario_id.starts_with("browser_story::"))
                .collect()
        })
        .unwrap_or_default();
    let stories_total = spec.stories.len();
    let stories_passed = if !browser_story_results.is_empty() {
        browser_story_results.iter().filter(|b| b.passed).count()
    } else {
        story_report.map(|r| r.passed_branches).unwrap_or(0)
    };
    let has_story_run = !browser_story_results.is_empty() || story_report.is_some();
    let ui_total = driver_report.map(|r| r.total_branches).unwrap_or_else(|| {
        spec.ui_components
            .iter()
            .flat_map(|c| c.actions.iter())
            .map(|a| a.branches.len())
            .sum()
    });
    let ui_passed = driver_report.map(|r| r.passed_branches).unwrap_or(0);

    // Flag core domains that have pages but zero co-located real Browser @story contracts
    for (dom, acc) in &domains_map {
        if acc.pages_total > 0 && acc.stories == 0 && dom != "App / Sonstige" {
            let sample_page = concrete_pages
                .iter()
                .find(|p| derive_domain(&format!("{} {}", p.route, p.file_path)) == dom.as_str());
            gaps.push(CoverageGap {
                priority: "medium".to_string(),
                category: "story".to_string(),
                domain: dom.clone(),
                title: format!("Domain „{dom}“ ohne echte Browser-@story"),
                path: sample_page
                    .map(|p| p.file_path.clone())
                    .unwrap_or_else(|| dom.clone()),
                reason: format!(
                    "Die Domain enthält {} Pages, aber noch keine co-locatete `@story` für einen echten Chromium-End-to-End-Flow.",
                    acc.pages_total
                ),
                recommendation: "Ergänze einen `/** @story ... */`-Block direkt an der zentralen `page.tsx` dieser Domain.".to_string(),
                action_kind: sample_page.map(|_| "browser_page".to_string()),
                action_target: sample_page.map(|p| p.file_path.clone()),
            });
        }
    }

    let dimensions = vec![
        CoverageDimension {
            id: "pages".to_string(),
            label: "Pages (Browser E2E & Stories)".to_string(),
            covered: pages_covered,
            total: concrete_pages.len(),
            percent: pct(pages_covered, concrete_pages.len()),
            verified_passed: pages_browser_verified,
            detail: format!(
                "{pages_browser_verified}/{} in Chromium geprüft · {pages_with_story} mit @story",
                concrete_pages.len()
            ),
        },
        CoverageDimension {
            id: "apis".to_string(),
            label: "API-Routen (Live & @http)".to_string(),
            covered: apis_covered,
            total: spec.api_routes.len(),
            percent: pct(apis_covered, spec.api_routes.len()),
            verified_passed: api_passed_files.len(),
            detail: format!(
                "{}/{} geprüft · {apis_with_contract} mit explizitem @http-Vertrag",
                api_passed_files.len(),
                spec.api_routes.len()
            ),
        },
        CoverageDimension {
            id: "interactive".to_string(),
            label: "Interaktive Komponenten".to_string(),
            covered: inter_covered,
            total: interactive_comps.len(),
            percent: pct(inter_covered, interactive_comps.len()),
            verified_passed: ui_passed,
            detail: format!(
                "{inter_covered}/{} Client-Komponenten mit @ui.action oder @story · {ui_passed}/{ui_total} UI-Branches",
                interactive_comps.len()
            ),
        },
        CoverageDimension {
            id: "stories".to_string(),
            label: "E2E User Stories (Chromium)".to_string(),
            covered: if has_story_run { stories_passed } else { 0 },
            total: stories_total,
            percent: if stories_total == 0 {
                0
            } else if has_story_run {
                pct(stories_passed, stories_total)
            } else {
                0
            },
            verified_passed: stories_passed,
            detail: if stories_total == 0 {
                "Noch keine co-locateten @story-Verträge an Pages definiert".to_string()
            } else if has_story_run {
                format!("{stories_passed}/{stories_total} echte Chromium-E2E-Stories bestanden")
            } else {
                format!("{stories_total} co-locatete Stories bereit · noch nicht in Chromium geprüft")
            },
        },
        CoverageDimension {
            id: "logic".to_string(),
            label: "Business-Logik (@case)".to_string(),
            covered: if logic_report.is_some() { logic_passed } else { logic_total },
            total: logic_total,
            percent: pct(
                if logic_report.is_some() { logic_passed } else { logic_total },
                logic_total,
            ),
            verified_passed: logic_passed,
            detail: format!("{logic_passed}/{logic_total} deterministische Domänen-Regeln bestanden"),
        },
    ];

    let overall_percent = if dimensions.is_empty() {
        0
    } else {
        let sum: usize = dimensions.iter().map(|d| d.percent as usize).sum();
        (sum / dimensions.len()).min(100) as u8
    };

    let mut domains: Vec<DomainCoverageRow> = domains_map
        .into_iter()
        .map(|(domain, acc)| {
            let cov = acc.pages_covered + acc.apis_covered + acc.inter_covered;
            let tot = acc.pages_total + acc.apis_total + acc.inter_total;
            DomainCoverageRow {
                domain,
                pages_covered: acc.pages_covered,
                pages_total: acc.pages_total,
                apis_covered: acc.apis_covered,
                apis_total: acc.apis_total,
                interactive_covered: acc.inter_covered,
                interactive_total: acc.inter_total,
                stories_count: acc.stories,
                overall_percent: pct(cov, tot),
            }
        })
        .collect();
    domains.sort_by(|a, b| a.overall_percent.cmp(&b.overall_percent).then_with(|| a.domain.cmp(&b.domain)));

    // Sort gaps: high -> medium -> low, then by domain & title
    gaps.sort_by(|a, b| {
        let rank = |p: &str| match p {
            "high" => 0,
            "medium" => 1,
            _ => 2,
        };
        rank(&a.priority)
            .cmp(&rank(&b.priority))
            .then_with(|| a.domain.cmp(&b.domain))
            .then_with(|| a.title.cmp(&b.title))
    });

    let high_gap_count = gaps.iter().filter(|g| g.priority == "high").count();
    let medium_gap_count = gaps.iter().filter(|g| g.priority == "medium").count();
    let low_gap_count = gaps.iter().filter(|g| g.priority == "low").count();

    CoverageReport {
        overall_percent,
        dimensions,
        domains,
        gaps,
        high_gap_count,
        medium_gap_count,
        low_gap_count,
    }
}
