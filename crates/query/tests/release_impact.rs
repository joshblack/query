use std::collections::BTreeSet;

use anyhow::Result;
use query::{Pagination, Project, TargetResolution};

fn project() -> Result<Project> {
    Project::open(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/release-impact"
    ))
}

#[test]
fn export_impact_scopes_versions_and_entrypoints_and_reports_coverage() -> Result<()> {
    let project = project()?;
    let first = project.list_package_export_impact(
        "@fixture/ui",
        "1.0.0",
        "./controls",
        "Button",
        None,
        false,
        Pagination::default(),
    )?;
    assert!(matches!(
        first.target.resolution,
        TargetResolution::Resolved
    ));
    assert!(!first.coverage.complete);
    assert!(
        first
            .coverage
            .files_skipped
            .iter()
            .any(|module| module.path.ends_with("packages/v1/broken.tsx"))
    );
    let paths: BTreeSet<_> = first
        .sites
        .rows
        .iter()
        .map(|site| site.path.as_str())
        .collect();
    assert!(paths.contains("packages/v1/base.tsx"));
    assert!(paths.contains("packages/v1/view.tsx"));
    assert!(paths.contains("packages/v1/app.tsx"));
    assert!(!paths.iter().any(|path| path.contains("packages/v2")));
    assert!(!paths.iter().any(|path| path.ends_with("nested.tsx")));
    assert!(first.trace_sites.rows.iter().any(|site| {
        site.path == "packages/v1/base.tsx"
            && site.local_name == "LocalButton"
            && site.imported == "Button"
    }));
    assert!(first.trace_sites.rows.iter().any(|site| {
        site.path == "packages/v1/base.tsx"
            && site.exported.as_deref() == Some("PublicButton")
            && matches!(site.evidence, query::PackageExportTraceEvidence::Reexport)
    }));
    assert!(first.trace_sites.rows.iter().any(|site| {
        site.path == "packages/v1/view.tsx"
            && site.local_name == "PublicButton"
            && site.trace.iter().any(|step| step == "packages/v1/base.tsx")
    }));
    assert!(first.sites.rows.iter().any(|site| {
        site.path == "packages/v1/app.tsx"
            && site.local_name == "Wrapper"
            && site.trace.iter().any(|step| step.binding == "Wrapper")
    }));
    assert_eq!(
        first
            .sites
            .rows
            .iter()
            .filter(|site| {
                site.path == "packages/v1/base.tsx" && site.local_name == "LocalButton"
            })
            .count(),
        2
    );
    assert_eq!(first.sites.total_rows, 4);
    let page = project.list_package_export_impact(
        "@fixture/ui",
        "1.0.0",
        "./controls",
        "Button",
        None,
        false,
        Pagination::new(0, Some(1)),
    )?;
    assert_eq!(page.sites.rows.len(), 1);
    assert_eq!(page.sites.total_rows, 4);

    let second = project.list_package_export_impact(
        "@fixture/ui",
        "2.0.0",
        "./controls",
        "Button",
        None,
        false,
        Pagination::default(),
    )?;
    assert!(
        second
            .sites
            .rows
            .iter()
            .all(|site| site.path.contains("packages/v2"))
    );
    Ok(())
}

#[test]
fn export_resolution_distinguishes_unused_missing_and_strict_results() -> Result<()> {
    let project = project()?;
    let unused = project.list_package_export_impact(
        "@fixture/ui",
        "1.0.0",
        "./controls",
        "KnownUnused",
        None,
        false,
        Pagination::default(),
    )?;
    assert!(matches!(
        unused.target.resolution,
        TargetResolution::Resolved
    ));
    assert!(unused.components.rows.is_empty());

    let missing = project.list_package_export_impact(
        "@fixture/ui",
        "1.0.0",
        "./controls",
        "Typo",
        None,
        false,
        Pagination::default(),
    )?;
    assert!(matches!(
        missing.target.resolution,
        TargetResolution::MissingExport
    ));
    assert!(
        project
            .list_package_export_impact(
                "@fixture/ui",
                "1.0.0",
                "./controls",
                "Typo",
                None,
                true,
                Pagination::default(),
            )
            .is_err()
    );

    assert!(
        project
            .list_package_export_impact(
                "@fixture/ui",
                "1.0.0",
                "./controls",
                "Button",
                None,
                true,
                Pagination::default(),
            )
            .is_err()
    );
    Ok(())
}

#[test]
fn export_lookup_lists_package_versions_subpaths_aliases_and_workspace_definitions() -> Result<()> {
    let project = project()?;
    let package_candidates = project.list_component_export_candidates(
        Some("@fixture/ui"),
        None,
        "Button",
        Pagination::default(),
    )?;
    assert_eq!(package_candidates.total_rows, 3);
    let versions: BTreeSet<_> = package_candidates
        .rows
        .iter()
        .filter_map(|candidate| candidate.version.as_deref())
        .collect();
    assert_eq!(versions, BTreeSet::from(["1.0.0", "2.0.0"]));
    assert!(
        package_candidates
            .rows
            .iter()
            .any(|candidate| candidate.subpath == "./nested")
    );

    let workspace = project.lookup_workspace("packages/v1")?.id;
    let workspace_candidates = project.list_component_export_candidates(
        None,
        Some(&workspace),
        "PublicButton",
        Pagination::default(),
    )?;
    assert_eq!(workspace_candidates.total_rows, 1);
    assert_eq!(
        workspace_candidates.rows[0].defining_selector.as_deref(),
        Some("packages/v1/button.tsx#Button")
    );
    Ok(())
}

#[test]
fn export_lookup_resolves_star_exports_from_installed_manifests() -> Result<()> {
    let project = Project::open(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/package-export-candidate-star"
    ))?;

    let package_candidates = project.list_component_export_candidates(
        Some("@fixture/ui"),
        None,
        "Button",
        Pagination::default(),
    )?;
    assert_eq!(package_candidates.total_rows, 1);
    assert_eq!(package_candidates.rows[0].version.as_deref(), Some("1.2.3"));
    assert_eq!(
        package_candidates.rows[0].defining_selector.as_deref(),
        Some("node_modules/@fixture/ui/button.js#Button")
    );

    let workspace = project.lookup_workspace("packages/ui")?.id;
    let workspace_candidates = project.list_component_export_candidates(
        None,
        Some(&workspace),
        "Button",
        Pagination::default(),
    )?;
    assert_eq!(workspace_candidates.total_rows, 1);
    assert_eq!(
        workspace_candidates.rows[0].defining_selector.as_deref(),
        Some("packages/ui/button.js#Button")
    );

    let impact = project.list_package_export_impact(
        "@fixture/ui",
        "1.2.3",
        ".",
        "Button",
        None,
        true,
        Pagination::default(),
    )?;
    assert!(matches!(
        impact.target.resolution,
        TargetResolution::Resolved
    ));
    Ok(())
}

#[test]
fn export_impact_isolates_bindings_with_different_versions_in_one_file() -> Result<()> {
    let project = Project::open(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/release-impact-sites"
    ))?;
    let report = |version| {
        project.list_package_export_impact(
            "@fixture/ui",
            version,
            "./controls",
            "Button",
            None,
            true,
            Pagination::default(),
        )
    };
    let first = report("1.0.0")?;
    assert_eq!(first.sites.total_rows, 5);
    assert!(first.sites.rows.iter().all(|site| {
        site.path == "mixed.tsx"
            && matches!(site.local_name.as_str(), "OldButton" | "Button" | "Wrapper")
    }));
    assert!(first.trace_sites.rows.iter().any(|site| {
        site.path == "mixed.tsx" && site.local_name == "OldUI" && site.imported == "Button"
    }));
    let second = report("2.0.0")?;
    assert_eq!(second.sites.total_rows, 2);
    assert!(second.sites.rows.iter().all(|site| {
        site.path == "mixed.tsx" && site.local_name == "NewButton" && site.degree == 1
    }));
    assert!(second.trace_sites.rows.iter().any(|site| {
        site.path == "mixed.tsx" && site.local_name == "NewUI" && site.imported == "NewButton"
    }));
    Ok(())
}

#[test]
fn export_impact_keeps_distinct_spreads_and_wrapper_sites() -> Result<()> {
    let project = Project::open(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/release-impact-sites"
    ))?;
    let report = project.list_package_export_impact(
        "@fixture/ui",
        "1.0.0",
        "./controls",
        "Button",
        Some("size"),
        true,
        Pagination::default(),
    )?;
    assert_eq!(report.sites.total_rows, 4);
    assert_eq!(report.components.total_rows, 2);
    assert!(report.components.rows.iter().all(|component| {
        component.degree == 1 && matches!(component.evidence, query::ImpactEvidence::ExplicitProp)
    }));
    assert!(report.sites.rows.iter().any(|site| {
        site.binding == "Mixed"
            && site.local_name == "OldButton"
            && site.degree == 1
            && matches!(site.evidence, query::ImpactEvidence::PossibleSpread)
    }));
    assert!(report.sites.rows.iter().any(|site| {
        site.binding == "Mixed"
            && site.local_name == "Wrapper"
            && site.degree == 2
            && matches!(site.evidence, query::ImpactEvidence::Downstream)
    }));
    let spans: BTreeSet<_> = report
        .sites
        .rows
        .iter()
        .map(|site| {
            (
                &site.path,
                site.span.start.line,
                site.span.start.column,
                site.span.end.line,
                site.span.end.column,
            )
        })
        .collect();
    assert_eq!(spans.len(), report.sites.total_rows);
    Ok(())
}
