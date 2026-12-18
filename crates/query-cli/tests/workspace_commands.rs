use std::{
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use anyhow::{Context, Result, ensure};
use query::{EntrypointId, ListPage, Pagination, Project, WorkspaceId};
use serde::Serialize;
use serde_json::{Value, json};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../query/tests/fixtures")
        .join(name)
}

fn query(root: &Path, args: &[&str]) -> Result<Value> {
    Ok(serde_json::from_slice(&query_stdout(root, args)?)?)
}

fn query_stdout(root: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new(env!("CARGO_BIN_EXE_query"))
        .arg("--root")
        .arg(root)
        .args(args)
        .output()?;
    ensure!(
        output.status.success(),
        "query {}: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(output.stdout)
}

#[test]
fn component_reuse_keeps_lazy_targets_and_non_jsx_diagnostics() -> Result<()> {
    let project = Project::open(fixture("components-lazy"))?;
    let result = project.list_component_reuse(Pagination::default())?;
    assert!(result.page.rows.iter().any(|row| {
        row.path.as_deref() == Some("input.tsx") && row.binding == "T" && row.consumers == 1
    }));
    assert!(
        result
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.starts_with("Invalid module broken.ts:"))
    );
    Ok(())
}

fn json(rows: impl Serialize) -> Result<Value> {
    Ok(serde_json::to_value(rows)?)
}

fn list(root: &Path, args: &[&str]) -> Result<Value> {
    let mut response = query(root, args)?;
    Ok(response
        .get_mut("rows")
        .context("missing list rows")?
        .take())
}

#[test]
fn component_dependents_lists_direct_or_transitive_renderers() -> Result<()> {
    let root = fixture("component-dependents");
    let expected: Vec<Value> = serde_json::from_str(include_str!(
        "../../query/tests/fixtures/component-dependents/output.json"
    ))?;
    let selector = ["--package", "@primer/react", "ActionMenu"];
    for (transitive, flags) in [(false, &[][..]), (true, &["--transitive"][..])] {
        let mut args = vec!["component", "dependents"];
        args.extend_from_slice(flags);
        args.extend(selector);
        let response = query(&root, &args)?;
        let rows = response["rows"].as_array().context("missing list rows")?;
        let fields = |row: &Value| json!([row["path"], row["binding"], row["degree"]]);
        let expected: Vec<_> = expected
            .iter()
            .filter(|row| transitive || row["degree"] == 1)
            .map(fields)
            .collect();
        assert_eq!(rows.iter().map(fields).collect::<Vec<_>>(), expected);
        assert_eq!(response["totalRows"], rows.len());
    }

    let page = query(
        &root,
        &[
            "component",
            "dependents",
            "--transitive",
            "--package",
            "@primer/react",
            "ActionMenu",
            "--page",
            "2",
            "--per-page",
            "2",
        ],
    )?;
    assert_eq!(page["totalRows"], 4);
    assert_eq!(page["rows"][0]["binding"], "Screen");
    assert_eq!(page["rows"][1]["binding"], "App");
    Ok(())
}

#[test]
fn component_path_breaks_shortest_path_ties_by_binding() -> Result<()> {
    let response = query(
        &fixture("component-path"),
        &[
            "component",
            "path",
            "--from",
            "packages/issues/routes.tsx#Tied",
            "--to",
            "@primer/react#ActionMenu",
        ],
    )?;
    assert_eq!(
        response,
        serde_json::json!([
            {"path": "packages/issues/routes.tsx", "binding": "Tied"},
            {"path": "packages/issues/routes.tsx", "binding": "AnotherToolbar"},
            {"path": "packages/issues/menu.tsx", "binding": "IssuesMenu"},
            {"package": "@primer/react", "binding": "ActionMenu"}
        ])
    );
    Ok(())
}

#[test]
fn component_path_resolves_local_and_namespace_targets() -> Result<()> {
    let root = fixture("component-path");
    let path =
        |from: &str, to: &str| query(&root, &["component", "path", "--from", from, "--to", to]);
    assert_eq!(
        path(
            "packages/issues/routes.tsx#IssuesIndex",
            "packages/issues/menu.tsx#IssuesMenu"
        )?,
        serde_json::json!([
            {"path": "packages/issues/routes.tsx", "binding": "IssuesIndex"},
            {"path": "packages/issues/menu.tsx", "binding": "IssuesMenu"}
        ])
    );
    assert_eq!(
        path(
            "packages/issues/routes.tsx#Direct",
            "@primer/react#ActionMenu"
        )?,
        serde_json::json!([
            {"path": "packages/issues/routes.tsx", "binding": "Direct"},
            {"package": "@primer/react", "binding": "ActionMenu"}
        ])
    );
    Ok(())
}

#[test]
fn component_path_returns_null_for_unreachable_targets() -> Result<()> {
    for from in [
        "packages/issues/routes.tsx#CycleStart",
        "packages/issues/routes.tsx#Unrelated",
    ] {
        let response = query(
            &fixture("component-path"),
            &[
                "component",
                "path",
                "--from",
                from,
                "--to",
                "@primer/react#ActionMenu",
            ],
        )?;
        assert_eq!(response, Value::Null, "{from}");
    }
    Ok(())
}

#[test]
fn component_path_to_the_same_component_contains_one_step() -> Result<()> {
    let root = fixture("component-path");
    let path = "packages/issues/routes.tsx";
    let project = Project::open(&root)?;
    let module = project.module_id_for_path(path)?;
    let id = project
        .list_components(&module, Pagination::default())?
        .rows
        .into_iter()
        .find(|row| row.binding == "IssuesIndex")
        .context("missing IssuesIndex component")?
        .id;
    let response = query(
        &root,
        &[
            "component",
            "path",
            "--from",
            &id.to_string(),
            "--to",
            "packages/issues/routes.tsx#IssuesIndex",
        ],
    )?;
    assert_eq!(
        response,
        serde_json::json!([{"path": path, "binding": "IssuesIndex"}])
    );
    Ok(())
}

#[test]
fn component_path_follows_default_imports() -> Result<()> {
    let response = query(
        &fixture("component-path"),
        &[
            "component",
            "path",
            "--from",
            "packages/issues/routes.tsx#WithHeader",
            "--to",
            "@primer/react#ActionMenu",
        ],
    )?;
    assert_eq!(
        response,
        serde_json::json!([
            {"path": "packages/issues/routes.tsx", "binding": "WithHeader"},
            {"path": "packages/issues/header.tsx", "binding": "Header"},
            {"package": "@primer/react", "binding": "ActionMenu"}
        ])
    );
    Ok(())
}

#[test]
fn component_path_matches_package_subpaths_exactly() -> Result<()> {
    let root = fixture("component-path");
    let path = |to: &str| {
        query(
            &root,
            &[
                "component",
                "path",
                "--from",
                "packages/issues/routes.tsx#Experimental",
                "--to",
                to,
            ],
        )
    };
    assert_eq!(
        path("@primer/react/experimental#SelectPanel")?,
        serde_json::json!([
            {"path": "packages/issues/routes.tsx", "binding": "Experimental"},
            {"package": "@primer/react/experimental", "binding": "SelectPanel"}
        ])
    );
    assert_eq!(path("@primer/react#SelectPanel")?, Value::Null);
    Ok(())
}

#[test]
fn component_path_treats_specifiers_with_extensions_as_packages() -> Result<()> {
    let response = query(
        &fixture("component-path"),
        &[
            "component",
            "path",
            "--from",
            "packages/issues/routes.tsx#Deep",
            "--to",
            "@primer/react/lib/ActionMenu.js#ActionMenu",
        ],
    )?;
    assert_eq!(
        response,
        serde_json::json!([
            {"path": "packages/issues/routes.tsx", "binding": "Deep"},
            {"package": "@primer/react/lib/ActionMenu.js", "binding": "ActionMenu"}
        ])
    );
    Ok(())
}

#[test]
fn component_path_matches_specifiers_that_resolve_to_project_source() -> Result<()> {
    let response = query(
        &fixture("component-dependencies-workspace-link"),
        &[
            "component",
            "path",
            "--from",
            "packages/b/input.tsx#T1",
            "--to",
            "@fixture/a#T2",
        ],
    )?;
    assert_eq!(
        response,
        serde_json::json!([
            {"path": "packages/b/input.tsx", "binding": "T1"},
            {"package": "@fixture/a", "binding": "T2"}
        ])
    );

    let root = fixture("component-path");
    let path =
        |from: &str, to: &str| query(&root, &["component", "path", "--from", from, "--to", to]);
    assert_eq!(
        path("packages/issues/routes.tsx#WithHeader", "./header#default")?,
        serde_json::json!([
            {"path": "packages/issues/routes.tsx", "binding": "WithHeader"},
            {"package": "./header", "binding": "default"}
        ])
    );
    assert_eq!(
        path(
            "packages/issues/routes.tsx#ThroughBarrel",
            "./menu#IssuesMenu"
        )?,
        serde_json::json!([
            {"path": "packages/issues/routes.tsx", "binding": "ThroughBarrel"},
            {"package": "./menu", "binding": "IssuesMenu"}
        ])
    );
    Ok(())
}

#[test]
fn component_path_treats_equivalent_star_exports_as_one_origin() -> Result<()> {
    // `stars.ts` re-exports `./menu` twice, once as `././menu`.
    let response = query(
        &fixture("component-path"),
        &[
            "component",
            "path",
            "--from",
            "packages/issues/routes.tsx#ThroughStars",
            "--to",
            "./menu#IssuesMenu",
        ],
    )?;
    assert_eq!(
        response,
        serde_json::json!([
            {"path": "packages/issues/routes.tsx", "binding": "ThroughStars"},
            {"package": "./menu", "binding": "IssuesMenu"}
        ])
    );
    Ok(())
}

#[test]
fn component_path_matches_destinations_that_resolve_no_further() -> Result<()> {
    // `./ui` re-exports `Menu` from `@primer/react`, which is not installed.
    let response = query(
        &fixture("component-path"),
        &[
            "component",
            "path",
            "--from",
            "packages/issues/menu.tsx#IssuesMenu",
            "--to",
            "./ui#Menu",
        ],
    )?;
    assert_eq!(
        response,
        serde_json::json!([
            {"path": "packages/issues/menu.tsx", "binding": "IssuesMenu"},
            {"package": "./ui", "binding": "Menu"}
        ])
    );
    Ok(())
}

#[test]
fn component_path_ignores_matches_from_rejected_star_exports() -> Result<()> {
    // `ambiguous/conflict.ts` exports `Button` from both `./target` and `./other`, so
    // `ambiguous/index.ts` exports the `Button` from `./fallback` instead.
    let root = fixture("component-path");
    let path = |to: &str| {
        query(
            &root,
            &[
                "component",
                "path",
                "--from",
                "packages/issues/routes.tsx#Ambiguous",
                "--to",
                to,
            ],
        )
    };
    assert_eq!(path("./target#Button")?, Value::Null);
    assert_eq!(
        path("./fallback#Button")?,
        serde_json::json!([
            {"path": "packages/issues/routes.tsx", "binding": "Ambiguous"},
            {"package": "./fallback", "binding": "Button"}
        ])
    );
    Ok(())
}

#[test]
fn component_path_reaches_installed_component_modules() -> Result<()> {
    let root = fixture("component-path-installed");
    let path = "node_modules/@primer/react/lib/ActionMenu.jsx";
    let project = Project::open(&root)?;
    let id = project
        .list_components(&project.module_id_for_path(path)?, Pagination::default())?
        .rows
        .into_iter()
        .find(|row| row.binding == "ActionMenu")
        .context("missing installed ActionMenu component")?
        .id;
    let expected = serde_json::json!([
        {"path": "app.tsx", "binding": "App"},
        {"path": "app.tsx", "binding": "Toolbar"},
        {"path": path, "binding": "ActionMenu"}
    ]);
    for to in [format!("{path}#ActionMenu"), id.to_string()] {
        let response = query(
            &root,
            &["component", "path", "--from", "app.tsx#App", "--to", &to],
        )?;
        assert_eq!(response, expected, "{to}");
    }
    Ok(())
}

#[test]
fn component_path_accepts_ids_as_the_destination() -> Result<()> {
    let root = fixture("component-path");
    let project = Project::open(&root)?;
    let module = project.module_id_for_path("packages/issues/menu.tsx")?;
    let component = project
        .list_components(&module, Pagination::default())?
        .rows
        .into_iter()
        .find(|row| row.binding == "IssuesMenu")
        .context("missing IssuesMenu component")?
        .id;
    let expected = serde_json::json!([
        {"path": "packages/issues/routes.tsx", "binding": "IssuesIndex"},
        {"path": "packages/issues/menu.tsx", "binding": "IssuesMenu"}
    ]);
    for to in [component.to_string(), format!("{module}#IssuesMenu")] {
        let response = query(
            &root,
            &[
                "component",
                "path",
                "--from",
                "packages/issues/routes.tsx#IssuesIndex",
                "--to",
                &to,
            ],
        )?;
        assert_eq!(response, expected, "{to}");
    }
    Ok(())
}

#[test]
fn component_path_rejects_invalid_selectors() -> Result<()> {
    let root = fixture("component-path");
    let cases = [
        (
            "packages/issues/routes.tsx",
            "@primer/react#ActionMenu",
            "invalid source selector",
        ),
        (
            "packages/issues/routes.tsx#Missing",
            "@primer/react#ActionMenu",
            "unknown component \"Missing\"",
        ),
        (
            "packages/issues/routes.tsx#routeName",
            "@primer/react#ActionMenu",
            "\"routeName\" is not a JSX component",
        ),
        (
            "packages/issues/routes.tsx#IssuesIndex",
            "packages/issues/menu.tsx#Missing",
            "invalid destination selector",
        ),
    ];
    for (from, to, fragment) in cases {
        let output = Command::new(env!("CARGO_BIN_EXE_query"))
            .arg("--root")
            .arg(&root)
            .args(["component", "path", "--from", from, "--to", to])
            .output()?;
        assert!(!output.status.success(), "{from} -> {to}");
        assert!(output.stdout.is_empty(), "{from} -> {to}");
        let message = String::from_utf8(output.stderr)?;
        assert!(message.contains(fragment), "{from} -> {to}: {message}");
    }
    Ok(())
}

#[test]
fn component_impact_session_replies_while_input_is_still_open() -> Result<()> {
    let root = fixture("component-splash-zone");
    let page = ["--page", "2", "--per-page", "1"];
    let mut child = Command::new(env!("CARGO_BIN_EXE_query"))
        .arg("--root")
        .arg(&root)
        .args(["component", "impact", "session"])
        .args(page)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().context("missing stdin")?;
    let mut output = BufReader::new(child.stdout.take().context("missing stdout")?);
    for selector in ["Button", "Missing", "Button"] {
        writeln!(input, "{selector}")?;
        input.flush()?;
        let mut line = String::new();
        ensure!(
            output.read_line(&mut line)? > 0,
            "missing response for {selector}"
        );
        let actual: Value = serde_json::from_str(&line)?;
        let mut args = vec!["component", "impact", "list", selector];
        args.extend(page);
        assert_eq!(actual, query(&root, &args)?);
    }
    drop(input);
    assert!(child.wait()?.success());
    Ok(())
}

fn json_page<T: Serialize>(page: ListPage<T>) -> Result<(Value, usize)> {
    Ok((json(page.rows)?, page.total_rows))
}

#[test]
fn style_impact_reports_forwarded_overrides_but_not_wrapper_classes() -> Result<()> {
    let root = fixture("css-module-splash-zone");
    let response = query(
        &root,
        &[
            "style",
            "impact",
            "Button.module.css",
            ".root:hover",
            "--property",
            "background-color",
        ],
    )?;
    assert_eq!(response["rules"][0]["span"]["start"]["line"], 6);
    let rows = response["rows"]
        .as_array()
        .context("missing style impact rows")?;
    let components: Vec<_> = rows
        .iter()
        .map(|row| (row["binding"].as_str(), row["degree"].as_u64()))
        .collect();
    assert_eq!(
        components,
        [
            (Some("Button"), Some(0)),
            (Some("PlainToolbar"), Some(1)),
            (Some("Toolbar"), Some(1)),
            (Some("Screen"), Some(2)),
        ]
    );
    assert_eq!(rows[0]["uses"][0]["kind"], "element");
    assert_eq!(rows[0]["uses"][0]["classes"], json!(["root"]));
    assert_eq!(rows[1]["overrides"], serde_json::json!([]));
    let candidates = rows[2]["overrides"]
        .as_array()
        .context("missing override candidates")?;
    assert_eq!(candidates.len(), 2);
    assert_eq!(candidates[0]["element"]["path"], "Button.tsx");
    assert_eq!(candidates[0]["forwardedAt"]["path"], "Toolbar.tsx");
    assert_eq!(candidates[0]["forwardedAt"]["span"]["start"]["line"], 5);
    assert_eq!(candidates[0]["competingDeclaration"]["value"], "navy");
    assert_eq!(candidates[1]["competingDeclaration"]["value"], "blue");
    assert_eq!(
        candidates[1]["competingRule"]["conditions"],
        serde_json::json!(["@media (min-width: 48rem)"])
    );
    assert_eq!(rows[3]["via"]["path"], "Screen.tsx");
    Ok(())
}

#[test]
fn style_impact_distinguishes_passing_a_class_from_applying_it() -> Result<()> {
    let root = fixture("css-module-splash-zone");
    let response = query(
        &root,
        &["style", "impact", "Toolbar.module.css", ".override:hover"],
    )?;
    let rows = response["rows"]
        .as_array()
        .context("missing style impact rows")?;
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["binding"], "PlainToolbar");
    assert_eq!(rows[0]["uses"][0]["kind"], "element");
    assert_eq!(rows[0]["overrides"], serde_json::json!([]));
    assert_eq!(rows[1]["binding"], "Toolbar");
    assert_eq!(rows[1]["uses"][0]["kind"], "component-prop");
    assert_eq!(
        rows[1]["overrides"][0]["competingRule"]["path"],
        "Button.module.css"
    );
    assert_eq!(rows[2]["binding"], "Screen");
    Ok(())
}

#[test]
fn style_impact_ignores_reassigned_classes_and_equivalent_declaration_values() -> Result<()> {
    let root = fixture("css-module-splash-zone");
    let rows = list(
        &root,
        &["style", "impact", "Review.module.css", ".reviewRoot"],
    )?;
    let rows = rows.as_array().context("missing style impact rows")?;
    let toolbar = rows
        .iter()
        .find(|row| row["binding"] == "ReviewToolbar")
        .context("missing toolbar")?;
    assert_eq!(toolbar["overrides"], json!([]));
    let same_element = rows
        .iter()
        .find(|row| row["binding"] == "SameElementColors")
        .context("missing direct use")?;
    let candidates = same_element["overrides"]
        .as_array()
        .context("missing override candidates")?;
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0]["competingDeclaration"]["value"], "blue");
    assert_eq!(candidates[0]["competingDeclaration"]["important"], true);
    Ok(())
}

#[test]
fn style_impact_skips_jsx_discarded_by_sequences_and_dom_handlers() -> Result<()> {
    let root = fixture("css-module-splash-zone");
    assert_eq!(
        list(
            &root,
            &["style", "impact", "Review.module.css", ".discarded"]
        )?,
        json!([])
    );
    let rows = list(&root, &["style", "impact", "Review.module.css", ".kept"])?;
    let rows = rows.as_array().context("missing style impact rows")?;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["binding"], "DiscardedEventHandler");
    assert_eq!(rows[1]["binding"], "DiscardedSequence");
    Ok(())
}

#[test]
fn style_impact_keeps_class_uses_before_spreads_that_cannot_overwrite_them() -> Result<()> {
    let root = fixture("css-module-splash-zone");
    let rows = list(
        &root,
        &["style", "impact", "Review.module.css", ".spreadClass"],
    )?;
    let rows = rows.as_array().context("missing style impact rows")?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["binding"], "SafeSpread");
    Ok(())
}

#[test]
fn style_impact_resolves_explicit_local_scope_and_custom_property_blocks() -> Result<()> {
    let root = fixture("css-module-splash-zone");
    let rows = list(
        &root,
        &[
            "style",
            "impact",
            "Review.module.css",
            ":global .external :local .scoped",
        ],
    )?;
    assert_eq!(rows[0]["binding"], "ScopedClass");
    assert_eq!(rows[0]["uses"][0]["classes"], json!(["scoped"]));

    let rows = list(
        &root,
        &[
            "style",
            "impact",
            "Review.module.css",
            ":local(.scoped)",
            "--property=--theme",
        ],
    )?;
    assert_eq!(rows[0]["binding"], "ScopedClass");
    let candidates = rows[0]["overrides"]
        .as_array()
        .context("missing override candidates")?;
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0]["declaration"]["value"], "{ color: red }");
    assert_eq!(
        candidates[0]["competingDeclaration"]["value"],
        "{ color: blue }"
    );
    Ok(())
}

fn row<'a>(rows: &'a Value, binding: &str) -> Result<&'a Value> {
    rows.as_array()
        .context("missing style impact rows")?
        .iter()
        .find(|row| row["binding"] == binding)
        .with_context(|| format!("missing {binding}"))
}

#[test]
fn style_impact_reports_inline_styles_that_set_a_rule_property_differently() -> Result<()> {
    let root = fixture("css-style-overrides");
    let rows = list(&root, &["style", "impact", "Card.module.css", ".root"])?;

    // `padding: 8` and `opacity: 1` write the same values as the rule.
    let inline = &row(&rows, "InlineCard")?["inlineOverrides"];
    assert_eq!(inline.as_array().map(Vec::len), Some(1));
    assert_eq!(inline[0]["declaration"]["value"], "black");
    assert_eq!(
        inline[0]["inline"],
        json!({
            "path": "Card.tsx",
            "property": "color",
            "value": "red",
            "span": {"start": {"line": 14, "column": 67}, "end": {"line": 14, "column": 79}},
        })
    );
    assert_eq!(inline[0]["forwardedAt"], Value::Null);

    // Card forwards `style`. A spread or `null` can discard the caller's color.
    let page = row(&rows, "Page")?;
    assert_eq!(page["degree"], 1);
    let inline = page["inlineOverrides"]
        .as_array()
        .context("missing inline overrides")?;
    assert_eq!(inline.len(), 1);
    assert_eq!(inline[0]["inline"]["value"], Value::Null);
    assert_eq!(inline[0]["element"]["path"], "Card.tsx");
    assert_eq!(inline[0]["forwardedAt"]["path"], "Page.tsx");
    assert_eq!(inline[0]["forwardedAt"]["span"]["start"]["line"], 7);
    Ok(())
}

#[test]
fn style_impact_reports_an_elements_own_style_against_a_forwarded_class() -> Result<()> {
    let root = fixture("css-style-overrides");
    let rows = list(&root, &["style", "impact", "Theme.module.css", ".accent"])?;
    let inline = &row(&rows, "Page")?["inlineOverrides"];
    assert_eq!(inline.as_array().map(Vec::len), Some(1));
    assert_eq!(inline[0]["inline"]["path"], "Card.tsx");
    assert_eq!(inline[0]["inline"]["value"], "purple");
    assert_eq!(inline[0]["forwardedAt"]["span"]["start"]["line"], 10);
    Ok(())
}

#[test]
fn style_impact_follows_components_into_installed_packages() -> Result<()> {
    let root = fixture("css-style-overrides");
    let stylesheet = "node_modules/@acme/ui/Button.module.css";
    let rows = list(&root, &["style", "impact", stylesheet, ".root"])?;
    let button = row(&rows, "Button")?;
    assert_eq!(button["path"], "node_modules/@acme/ui/Button.jsx");
    assert_eq!(button["degree"], 0);
    let app = row(&rows, "App")?;
    assert_eq!(app["degree"], 1);
    assert_eq!(
        app["overrides"][0]["competingRule"]["path"],
        "Theme.module.css"
    );
    assert_eq!(
        app["inlineOverrides"][0]["inline"]["property"],
        "background-color"
    );
    assert_eq!(app["inlineOverrides"][0]["declaration"]["value"], "black");

    let rows = list(&root, &["style", "impact", "Theme.module.css", ".accent"])?;
    let app = row(&rows, "App")?;
    assert_eq!(app["overrides"][0]["competingRule"]["path"], stylesheet);
    assert_eq!(
        app["overrides"][0]["competingDeclaration"]["value"],
        "white"
    );
    Ok(())
}

#[test]
fn style_selectors_match_exact_text_or_contained_text() -> Result<()> {
    let root = fixture("css-style-overrides");
    let selectors = |args: &[&str]| -> Result<Vec<(String, String)>> {
        let rows = list(&root, &[&["style", "selectors"], args].concat())?;
        Ok(rows
            .as_array()
            .context("missing selector rows")?
            .iter()
            .map(|row| {
                (
                    row["path"].as_str().unwrap_or_default().into(),
                    row["selector"].as_str().unwrap_or_default().into(),
                )
            })
            .collect())
    };
    let root_rule = ("Card.module.css".to_string(), ".root".to_string());
    assert_eq!(selectors(&[".root"])?, std::slice::from_ref(&root_rule));
    assert_eq!(
        selectors(&["--contains", ".root"])?,
        [root_rule, ("Card.module.css".into(), ".root:hover".into())]
    );
    assert_eq!(selectors(&["--contains", "acc"])?.len(), 1);
    assert_eq!(
        selectors(&["--path", "node_modules/@acme/ui", ".root"])?,
        [(
            "node_modules/@acme/ui/Button.module.css".into(),
            ".root".into()
        )]
    );
    Ok(())
}

#[test]
fn strict_batch_impact_keeps_incomplete_reports_and_returns_failure() -> Result<()> {
    let root = fixture("release-impact");
    let output = Command::new(env!("CARGO_BIN_EXE_query"))
        .arg("--root")
        .arg(&root)
        .args([
            "batch",
            "export",
            "impact",
            "list",
            "batch.json",
            "--strict",
        ])
        .output()?;
    ensure!(
        !output.status.success(),
        "strict batch impact unexpectedly succeeded"
    );
    let reports: Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(reports[0]["report"]["target"]["resolution"], "resolved");
    assert_eq!(reports[0]["report"]["coverage"]["complete"], false);
    assert_eq!(
        reports[0]["error"],
        "target resolution or scan coverage is incomplete"
    );
    Ok(())
}

#[test]
fn batch_impact_with_a_query_error_returns_failure_without_strict() -> Result<()> {
    let root = tempfile::tempdir()?;
    let repository = |root: &Path| {
        json!({
            "name": "consumer",
            "root": root,
            "commit": "test",
            "package": "@fixture/ui",
            "version": "1.0.0",
            "subpath": "./controls",
            "binding": "Button"
        })
    };
    std::fs::write(
        root.path().join("batch.json"),
        serde_json::to_vec(&json!({
            "repositories": [
                repository(&root.path().join("missing")),
                repository(&fixture("release-impact").canonicalize()?),
            ]
        }))?,
    )?;
    let output = Command::new(env!("CARGO_BIN_EXE_query"))
        .arg("--root")
        .arg(root.path())
        .args(["batch", "export", "impact", "list", "batch.json"])
        .output()?;
    assert!(!output.status.success());
    let reports: Value = serde_json::from_slice(&output.stdout)?;
    assert!(reports[0]["report"].is_null());
    assert!(
        reports[0]["error"]
            .as_str()
            .is_some_and(|error| error.contains("missing"))
    );
    assert_eq!(reports[1]["report"]["coverage"]["complete"], false);
    assert!(reports[1]["error"].is_null());
    Ok(())
}

#[test]
fn list_commands_share_pagination() -> Result<()> {
    type Query = fn(&Project, Pagination) -> Result<(Value, usize)>;
    let cases: &[(&str, &[&str], Query)] = &[
        (
            "workspaces-pnpm",
            &["workspace", "list"],
            |project, page| json_page(project.list_workspaces(page)?),
        ),
        (
            "packages-project-npm",
            &["package", "list"],
            |project, page| json_page(project.list_packages(page)?),
        ),
        (
            "workspace-dependencies",
            &["workspace", "dependency", "list", "packages/app"],
            |project, page| {
                json_page(
                    project.list_workspace_dependencies(
                        &WorkspaceId::from_path("packages/app"),
                        page,
                    )?,
                )
            },
        ),
        (
            "workspace-entrypoints-patterns",
            &["workspace", "entrypoint", "list", "."],
            |project, page| {
                json_page(project.list_workspace_entrypoints(&WorkspaceId::from_path("."), page)?)
            },
        ),
        (
            "workspace-entrypoint-exports-root",
            &["workspace", "entrypoint", "export", "list", ".#."],
            |project, page| {
                let id = EntrypointId::new(WorkspaceId::from_path("."), ".");
                json_page(project.list_workspace_entrypoint_exports(&id, page)?.page)
            },
        ),
        (
            "workspace-modules",
            &["workspace", "module", "list", "packages/t1"],
            |project, page| {
                json_page(
                    project.list_workspace_modules(&WorkspaceId::from_path("packages/t1"), page)?,
                )
            },
        ),
        (
            "workspace-components",
            &["workspace", "component", "list", "ui"],
            |project, page| {
                json_page(
                    project
                        .list_workspace_components(&WorkspaceId::from_path("packages/ui"), page)?
                        .page,
                )
            },
        ),
        (
            "packages-workspace-pnpm",
            &["workspace", "package", "list", "packages/app"],
            |project, page| {
                json_page(
                    project
                        .list_workspace_packages(&WorkspaceId::from_path("packages/app"), page)?,
                )
            },
        ),
        (
            "components-project",
            &["component", "list"],
            |project, page| json_page(project.list_project_components(page)?.page),
        ),
        (
            "components-reference-graph",
            &["module", "component", "list", "input.tsx"],
            |project, page| {
                json_page(project.list_components(&project.module_id_for_path("input.tsx")?, page)?)
            },
        ),
        (
            "export-declarations",
            &["module", "export", "list", "input.ts"],
            |project, page| {
                json_page(
                    project
                        .list_exports(&project.module_id_for_path("input.ts")?, page)?
                        .page,
                )
            },
        ),
        (
            "import-mixed",
            &["module", "import", "list", "input.ts"],
            |project, page| {
                json_page(project.list_imports(&project.module_id_for_path("input.ts")?, page)?)
            },
        ),
        (
            "dependencies-cycle",
            &["module", "dependency", "list", "input.ts"],
            |project, page| {
                json_page(project.list_dependencies(
                    &project.module_id_for_path("input.ts")?,
                    None,
                    page,
                )?)
            },
        ),
        (
            "component-dependencies-local",
            &[
                "component",
                "dependency",
                "list",
                "input.tsx#T1",
                "--max-depth",
                "1",
            ],
            |project, page| {
                json_page(project.list_component_dependencies(
                    &project.module_id_for_path("input.tsx")?,
                    "T1",
                    Some(1),
                    page,
                )?)
            },
        ),
        (
            "package-entrypoints",
            &["package", "entrypoint", "list", "@fixture/ui", "1.2.0"],
            |project, page| {
                json_page(
                    project
                        .list_package_entrypoints("@fixture/ui", "1.2.0", page)?
                        .page,
                )
            },
        ),
        (
            "package-dependents",
            &["package", "dependent", "list", "@fixture/ui", "1.2.0"],
            |project, page| {
                json_page(project.list_package_dependents("@fixture/ui", "1.2.0", page)?)
            },
        ),
        (
            "package-import-dependents",
            &[
                "package",
                "import-dependent",
                "list",
                "@fixture/ui",
                "1.2.0",
                "./feature",
                "t1",
            ],
            |project, page| {
                json_page(project.list_package_import_dependents(
                    "@fixture/ui",
                    "1.2.0",
                    "./feature",
                    "t1",
                    page,
                )?)
            },
        ),
    ];
    for (name, args, run) in cases {
        let root = fixture(name);
        let project = Project::open(&root)?;
        let (all_rows, total) = run(&project, Pagination::default())?;
        assert_eq!(
            total,
            all_rows.as_array().context("missing list rows")?.len(),
            "{name}"
        );
        ensure!(total > 1, "{name} needs at least two rows");
        assert_eq!(
            query(&root, args)?,
            json!({"rows": all_rows, "totalRows": total, "page": 1, "pageSize": total}),
            "{name}"
        );
        let second = json!([all_rows[1]]);
        assert_eq!(
            run(&project, Pagination::new(1, Some(1)))?,
            (second.clone(), total),
            "{name}"
        );
        let mut paged_args = args.to_vec();
        paged_args.extend(["--page", "2", "--per-page", "1"]);
        assert_eq!(
            query(&root, &paged_args)?,
            json!({"rows": second, "totalRows": total, "page": 2, "pageSize": 1}),
            "{name}"
        );
    }
    Ok(())
}

#[test]
fn component_insights_keep_reuse_counts_and_shortest_degrees() -> Result<()> {
    let root = fixture("component-splash-zone");
    let reuse = list(&root, &["component", "reuse", "list"])?;
    assert_eq!(
        reuse[0],
        json!({"binding":"Button","package":"@fixture/ui","consumers":3,"renderSites":4}),
    );
    let impact = query(
        &root,
        &[
            "component",
            "impact",
            "list",
            "Button",
            "--package",
            "@fixture/ui",
            "--prop",
            "size",
            "--page",
            "2",
            "--per-page",
            "2",
        ],
    )?;
    assert_eq!(impact["totalRows"], 5);
    assert_eq!(impact["rows"][0]["binding"], "B");
    assert_eq!(impact["rows"][0]["degree"], 2);
    assert_eq!(impact["rows"][1]["evidence"], "possible-downstream");
    Ok(())
}

#[test]
fn component_impact_traces_prop_values_through_wrappers() -> Result<()> {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../query/tests/projects/component-prop-flow");
    let options = ["--prop", "variant", "--value", "danger"];
    let mut args = vec!["component", "impact", "list", "button.tsx#Button"];
    args.extend(options);
    let result = query(&root, &args)?;
    let rows = result["rows"].as_array().context("component impact rows")?;
    let bindings = |evidence: &str| {
        rows.iter()
            .filter(|row| row["evidence"] == evidence)
            .filter_map(|row| row["binding"].as_str())
            .collect::<std::collections::BTreeSet<_>>()
    };
    assert_eq!(
        bindings("prop-value-match"),
        [
            "CyclePage",
            "Danger",
            "Direct",
            "EitherPage",
            "Fixed",
            "FixedPage",
            "MemberPage",
            "OverridePage",
            "RestPage",
        ]
        .into_iter()
        .collect(),
    );
    assert_eq!(
        bindings("possible-prop-value"),
        ["Dynamic", "Opaque", "OpaquePage"].into_iter().collect(),
    );
    assert_eq!(rows.len(), 12);
    let danger = rows
        .iter()
        .find(|row| row["binding"] == "Danger")
        .context("Danger")?;
    assert_eq!(danger["degree"], 3);
    let trace = danger["propTrace"]
        .as_array()
        .context("Danger prop trace")?;
    assert_eq!(trace.len(), 3);
    assert_eq!(trace[0]["span"], danger["span"]);
    for (step, (binding, prop, input, kind)) in trace.iter().zip([
        ("Danger", "tone", Value::Null, "literal"),
        ("Forward", "tone", json!("tone"), "spread"),
        ("Rename", "variant", json!("tone"), "forward"),
    ]) {
        assert_eq!(step["binding"], binding);
        assert_eq!(step["prop"], prop);
        assert_eq!(step["inputProp"], input);
        assert_eq!(step["kind"], kind);
    }

    let mut batch = vec!["component", "impact", "list-many", "button.tsx#Button"];
    batch.extend(options);
    assert_eq!(query(&root, &batch)?, json!([result]));

    let mut session = Command::new(env!("CARGO_BIN_EXE_query"))
        .current_dir(&root)
        .args(["component", "impact", "session"])
        .args(options)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    writeln!(
        session.stdin.take().context("session stdin")?,
        "button.tsx#Button"
    )?;
    let output = session.wait_with_output()?;
    assert!(output.status.success());
    assert_eq!(serde_json::from_slice::<Value>(&output.stdout)?, result);

    let invalid = Command::new(env!("CARGO_BIN_EXE_query"))
        .current_dir(&root)
        .args(["component", "impact", "list", "Button", "--value", "danger"])
        .output()?;
    assert!(!invalid.status.success());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("--prop"));
    Ok(())
}

#[test]
fn component_impact_traces_jsx_children_as_prop_values() -> Result<()> {
    let root = tempfile::tempdir()?;
    std::fs::write(
        root.path().join("input.tsx"),
        r#"
function Button() { return <button>Action</button>; }
function Wrapper({ tone }) { return <Button>{tone}</Button>; }
export const Match = () => <Wrapper tone="danger" />;
export const Conflict = () => <Wrapper tone="plain" />;
export const Literal = () => <Button>{/* comment */}{"danger"}</Button>;
export const Text = () => <Button>danger</Button>;
export const Multiple = () => <Button>{["danger"]}{"danger"}</Button>;
export const Space = () => <Button children="danger"> </Button>;
export const Indentation = () => <Button children="danger">
  {/* comment */}
</Button>;
"#,
    )?;
    let result = query(
        root.path(),
        &[
            "component",
            "impact",
            "list",
            "Button",
            "--prop",
            "children",
            "--value",
            "danger",
        ],
    )?;
    let rows = result["rows"].as_array().context("component impact rows")?;
    let bindings: Vec<_> = rows
        .iter()
        .filter_map(|row| row["binding"].as_str())
        .collect();
    assert_eq!(bindings, ["Indentation", "Literal", "Text", "Match"]);
    assert!(rows.iter().all(|row| row["evidence"] == "prop-value-match"));
    let step = &rows[3]["propTrace"][1];
    assert_eq!(step["kind"], "forward");
    assert_eq!(step["prop"], "children");
    assert_eq!(step["inputProp"], "tone");
    Ok(())
}

#[test]
fn component_impact_checks_spread_before_renamed_fallback() -> Result<()> {
    let root = tempfile::tempdir()?;
    std::fs::write(
        root.path().join("input.tsx"),
        r#"
function Button() { return <button>Action</button>; }
function Wrapper(props) { return <Button variant={props.tone} {...props} />; }
function Relay(props) { return <Wrapper {...props} />; }
function Mutating({ ...rest }) {
  rest.__defineGetter__("tone", () => "plain");
  return <Button variant={rest.tone} />;
}
export const Fallback = () => <Relay tone="danger" />;
export const Conflict = () => <Relay tone="plain" />;
export const Missing = () => <Relay />;
export const Override = () => <Relay tone="plain" variant="danger" />;
export const Blocked = () => <Relay tone="danger" variant="plain" />;
export const Dynamic = () => <Relay tone="danger" variant={location.hash} />;
export const MutatingPage = () => <Mutating tone="danger" />;
"#,
    )?;
    let result = query(
        root.path(),
        &[
            "component",
            "impact",
            "list",
            "Button",
            "--prop",
            "variant",
            "--value",
            "danger",
        ],
    )?;
    let rows = result["rows"].as_array().context("component impact rows")?;
    let evidence: Vec<_> = rows
        .iter()
        .map(|row| (row["binding"].as_str(), row["evidence"].as_str()))
        .collect();
    assert_eq!(
        evidence,
        [
            (Some("Mutating"), Some("possible-prop-value")),
            (Some("MutatingPage"), Some("possible-prop-value")),
            (Some("Dynamic"), Some("possible-prop-value")),
            (Some("Fallback"), Some("prop-value-match")),
            (Some("Override"), Some("prop-value-match")),
        ],
    );
    let fallback = &rows[3]["propTrace"];
    assert_eq!(fallback[0]["prop"], "tone");
    assert_eq!(fallback[1]["inputProp"], "tone");
    assert_eq!(fallback[2]["kind"], "forward");
    assert_eq!(fallback[2]["prop"], "variant");
    assert_eq!(fallback[2]["inputProp"], "tone");
    assert_eq!(rows[4]["propTrace"][2]["kind"], "spread");
    Ok(())
}

#[test]
fn component_impact_keeps_spread_wrappers_with_matching_fallbacks() -> Result<()> {
    let root = tempfile::tempdir()?;
    std::fs::write(
        root.path().join("input.tsx"),
        r#"
function Button() { return <button>Action</button>; }
export function Wrapper(props) { return <Button variant="danger" {...props} />; }
function Relay(props) { return <Wrapper {...props} />; }
export const Default = () => <Relay />;
export const Plain = () => <Relay variant="plain" />;
"#,
    )?;
    let result = query(
        root.path(),
        &[
            "component",
            "impact",
            "list",
            "Button",
            "--prop",
            "variant",
            "--value",
            "danger",
        ],
    )?;
    let rows = result["rows"].as_array().context("component impact rows")?;
    let evidence: Vec<_> = rows
        .iter()
        .map(|row| (row["binding"].as_str(), row["evidence"].as_str()))
        .collect();
    assert_eq!(
        evidence,
        [
            (Some("Wrapper"), Some("possible-prop-value")),
            (Some("Relay"), Some("possible-prop-value")),
            (Some("Default"), Some("prop-value-match")),
        ],
    );
    let wrapper = &rows[0]["propTrace"];
    assert_eq!(wrapper.as_array().map(Vec::len), Some(1));
    assert_eq!(wrapper[0]["kind"], "literal");
    assert_eq!(wrapper[0]["prop"], "variant");
    let relay = &rows[1]["propTrace"];
    assert_eq!(relay[0]["kind"], "omitted");
    assert_eq!(relay[1]["kind"], "literal");
    let default = &rows[2]["propTrace"];
    assert_eq!(default[0]["kind"], "omitted");
    assert_eq!(default[2]["kind"], "literal");
    Ok(())
}

#[test]
fn component_impact_list_many_matches_individually_paged_results() -> Result<()> {
    let root = fixture("component-splash-zone");
    let components = ["Button", "Missing", "Button"];
    let options = [
        "--package",
        "@fixture/ui",
        "--prop",
        "size",
        "--page",
        "2",
        "--per-page",
        "2",
    ];
    let mut expected = Vec::new();
    for component in components {
        let mut args = vec!["component", "impact", "list", component];
        args.extend(options);
        expected.push(query(&root, &args)?);
    }

    let mut args = vec!["component", "impact", "list-many"];
    args.extend(options);
    args.extend(components);
    assert_eq!(query(&root, &args)?, Value::Array(expected));
    Ok(())
}

#[test]
fn component_impact_list_many_warns_once_per_invalid_module() -> Result<()> {
    let output = Command::new(env!("CARGO_BIN_EXE_query"))
        .current_dir(fixture("components-project"))
        .args([
            "component",
            "impact",
            "list-many",
            "Private",
            "T",
            "Private",
        ])
        .output()?;
    let stderr = String::from_utf8(output.stderr)?;
    assert!(output.status.success(), "{stderr}");
    assert_eq!(
        stderr
            .lines()
            .filter(|line| line.starts_with("warning: Invalid module invalid.tsx"))
            .count(),
        1,
        "{stderr}"
    );
    Ok(())
}

#[test]
fn component_impact_batch_requires_nonempty_selectors() -> Result<()> {
    let project = Project::open(fixture("component-splash-zone"))?;
    for (components, message) in [
        (&[][..], "expected at least one component name or ID"),
        (&["Button", ""][..], "expected a component name or ID"),
    ] {
        let error = project
            .list_component_impacts(components, None, None, Pagination::default())
            .unwrap_err();
        assert_eq!(error.to_string(), message);
    }
    Ok(())
}

#[test]
fn package_usage_commands_follow_fixture_exports() -> Result<()> {
    let root = fixture("package-export-dependents");
    let package = ["@fixture/ui", "1.2.0"];
    let mut args = vec!["package", "entrypoint", "list-used"];
    args.extend(package);
    assert_eq!(list(&root, &args)?, json!([{"subpath": "./controls"}]));

    let mut args = vec!["package", "export", "list"];
    args.extend(package);
    args.extend(["--subpath", "./controls", "--page", "2", "--per-page", "1"]);
    assert_eq!(
        query(&root, &args)?,
        json!({
            "rows": [{"subpath": "./controls", "binding": "Dialog"}],
            "totalRows": 2, "page": 2, "pageSize": 1
        }),
    );

    let mut args = vec!["package", "export", "dependent", "list"];
    args.extend(package);
    args.extend(["./controls", "Button"]);
    let rows = list(&root, &args)?;
    let project = Project::open(&root)?;
    let module = project.module_id_for_path("consumer.tsx")?;
    assert!(rows.as_array().context("missing dependent rows")?.contains(
        &json!({"kind": "component", "id": query::ComponentId::new(module, "Consumer")})
    ),);
    Ok(())
}

#[test]
fn package_entrypoint_export_lists_keep_totals_on_empty_pages() -> Result<()> {
    let root = fixture("package-entrypoint-exports");
    let args = [
        "package",
        "entrypoint",
        "export",
        "list",
        "@fixture/ui",
        "1.2.0",
        "./feature",
    ];
    assert_eq!(list(&root, &args)?[0]["binding"], "t3");
    let mut args = args.to_vec();
    args.extend(["--page", "2", "--per-page", "1"]);
    assert_eq!(
        query(&root, &args)?,
        json!({"rows":[],"totalRows":1,"page":2,"pageSize":1})
    );
    Ok(())
}

#[test]
fn list_pagination_keeps_total_for_partial_and_empty_pages() -> Result<()> {
    let root = fixture("workspaces-pnpm");
    let all = list(&root, &["workspace", "list"])?;
    assert_eq!(
        query(&root, &["workspace", "list", "--page", "1"])?,
        json!({"rows": all, "totalRows": 3, "page": 1, "pageSize": 10}),
    );
    assert_eq!(
        query(
            &root,
            &["workspace", "list", "--page", "2", "--per-page", "2"]
        )?,
        json!({"rows": [all[2]], "totalRows": 3, "page": 2, "pageSize": 2}),
    );
    let last_page = usize::MAX;
    assert_eq!(
        query(
            &root,
            &[
                "workspace",
                "list",
                "--page",
                &last_page.to_string(),
                "--per-page",
                "2"
            ]
        )?,
        json!({"rows": [], "totalRows": 3, "page": last_page, "pageSize": 2}),
    );
    let project = Project::open(&root)?;
    let empty = project.list_workspaces(Pagination::new(0, Some(0)))?;
    assert!(empty.rows.is_empty());
    assert_eq!(empty.total_rows, 3);
    Ok(())
}

#[test]
fn returned_ids_select_the_same_items_as_paths() -> Result<()> {
    let root = fixture("workspace-entrypoint-exports-subpath");
    let workspace = list(&root, &["workspace", "list"])?[0]["id"].clone();
    let workspace = workspace.as_str().unwrap_or_default();
    let entrypoints = list(&root, &["workspace", "entrypoint", "list", workspace])?;
    assert_eq!(
        entrypoints,
        list(&root, &["workspace", "entrypoint", "list", "."])?
    );
    let feature = entrypoints
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["subpath"] == "./feature"))
        .and_then(|row| row["id"].as_str())
        .unwrap_or_default();
    assert_eq!(
        list(
            &root,
            &["workspace", "entrypoint", "export", "list", feature]
        )?,
        list(
            &root,
            &["workspace", "entrypoint", "export", "list", ".#./feature"]
        )?
    );
    Ok(())
}

#[test]
fn workspace_lookup_accepts_id_path_and_name() -> Result<()> {
    let root = fixture("workspaces-package-json");
    let rows = list(&root, &["workspace", "list"])?;
    let workspace = &rows[1];
    let id = workspace["id"].as_str().context("missing workspace ID")?;
    for selector in [id, "./packages/t1/", "t1"] {
        assert_eq!(&query(&root, &["workspace", "get", selector])?, workspace);
    }
    assert_eq!(
        list(&root, &["workspace", "module", "list", "t1"])?,
        list(&root, &["workspace", "module", "list", id])?,
    );
    let project = Project::open(&root)?;
    assert!(project.lookup_workspace("not-a-workspace").is_err());
    Ok(())
}

#[test]
fn module_commands_follow_ids_across_workspaces() -> Result<()> {
    let root = fixture("import-workspace");
    let modules = list(&root, &["workspace", "module", "list", "."])?;
    let input = modules[0]["id"]
        .as_str()
        .context("missing input module ID")?;
    let imports = list(&root, &["module", "import", "list", input])?;
    assert_eq!(
        imports,
        list(&root, &["module", "import", "list", "./input.ts"])?,
    );

    let source = imports[0]["source"]
        .as_str()
        .context("missing source module ID")?;
    let exports = list(&root, &["module", "export", "list", source])?;
    let project = Project::open(&root)?;
    let id = project.module_id_for_path("packages/shared/t.ts")?;
    assert_eq!(source, id.to_string());
    assert_eq!(
        exports,
        json(project.list_exports(&id, Pagination::default())?.page.rows)?
    );
    assert_eq!(exports[0]["binding"], "t");
    Ok(())
}

#[test]
fn component_commands_list_and_render_by_binding() -> Result<()> {
    let root = fixture("render-elements");
    let project = Project::open(&root)?;
    let module = project.module_id_for_path("input.tsx")?;
    let components = list(&root, &["module", "component", "list", "input.tsx"])?;
    assert_eq!(
        components,
        json(
            project
                .list_components(&module, Pagination::default())?
                .rows
        )?
    );
    let binding = components[0]["binding"]
        .as_str()
        .context("missing component binding")?;
    let selector = format!("{module}#{binding}");
    let renders = query(&root, &["component", "render", &selector])?;
    assert_eq!(renders, json(project.render(&module, binding)?)?);
    let id = components[0]["id"]
        .as_str()
        .context("missing component ID")?;
    assert_eq!(query(&root, &["component", "render", id])?, renders);
    assert_eq!(
        query(&root, &["component", "render", id, "--output=json"])?,
        renders
    );
    assert_eq!(renders[0]["tag"], "section");
    Ok(())
}

#[test]
fn component_render_draws_trees() -> Result<()> {
    for (name, binding, expected) in [
        (
            "render-expressions",
            "T",
            "<section title={label}>\n├── {label}\n├── <strong>\n│   └── {label}\n├── <em>\n└── <small>\n",
        ),
        (
            "render-branches",
            "T",
            "<em>\n\n<>\n└── <span title={value}>\n    └── {value}\n",
        ),
        (
            "render-elements",
            "T1",
            "<section aria-label=\"Example\" {...props} hidden={false}>\n├── <T2>\n└── \"Text\"\n",
        ),
        (
            "render-whitespace",
            "T",
            "<section>\n├── <span>\n│   └── \"Hello world\"\n├── {' '}\n└── <em>\n",
        ),
        ("render-lazy", "T", "(no JSX trees)\n"),
    ] {
        let root = fixture(name);
        let project = Project::open(&root)?;
        let module = project.module_id_for_path("input.tsx")?;
        let id = query::ComponentId::new(module, binding).to_string();
        let out = query_stdout(&root, &["component", "render", &id, "--output=tree"])?;
        assert_eq!(String::from_utf8(out)?, expected, "{name}");
    }
    Ok(())
}

#[test]
fn component_props_accept_paths_and_ids() -> Result<()> {
    let root = fixture("props-wrapper");
    let project = Project::open(&root)?;
    let module = project.module_id_for_path("input.tsx")?;
    let mut expected: Value = serde_json::from_slice(&std::fs::read(root.join("output.json"))?)?;
    expected["type"]["origin"]["module"] = module.to_string().into();
    let components = list(&root, &["component", "list"])?;
    let id = components[0]["id"]
        .as_str()
        .context("missing component ID")?;
    let module_components = list(&root, &["module", "component", "list", "input.tsx"])?;
    assert_eq!(components[0]["id"], module_components[0]["id"]);
    for selector in [
        "input.tsx#T".to_owned(),
        format!("{module}#T"),
        id.to_owned(),
    ] {
        assert_eq!(query(&root, &["component", "props", &selector])?, expected);
    }
    let missing = query::ComponentId::new(module, "Missing");
    let output = Command::new(env!("CARGO_BIN_EXE_query"))
        .arg("--root")
        .arg(&root)
        .args(["component", "props", &missing.to_string()])
        .output()?;
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("unknown component"));
    Ok(())
}

#[test]
fn component_list_scans_the_project() -> Result<()> {
    let root = fixture("components-project");
    let output = Command::new(env!("CARGO_BIN_EXE_query"))
        .current_dir(&root)
        .args(["component", "list"])
        .output()?;
    let stderr = String::from_utf8(output.stderr)?;
    assert!(output.status.success(), "{stderr}");
    assert!(
        stderr.contains("warning: Invalid module invalid.tsx"),
        "{stderr}"
    );
    let response: Value = serde_json::from_slice(&output.stdout)?;
    let rows = response["rows"]
        .as_array()
        .context("expected component rows")?;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["path"], "input.tsx");
    assert_eq!(rows[1]["path"], "packages/ui/view.tsx");
    let module = rows[1]["moduleId"].as_str().context("missing module ID")?;
    let binding = rows[1]["binding"]
        .as_str()
        .context("missing component binding")?;
    let renders = query(
        &root,
        &["component", "render", &format!("{module}#{binding}")],
    )?;
    assert_eq!(renders[0]["tag"], "span");
    Ok(())
}

#[test]
fn entrypoint_error_uses_stderr_and_a_failed_exit_status() -> Result<()> {
    let output = Command::new(env!("CARGO_BIN_EXE_query"))
        .current_dir(fixture("workspace-entrypoints-missing"))
        .args(["workspace", "entrypoint", "list", "."])
        .output()?;
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let message = String::from_utf8(output.stderr)?;
    assert!(
        message.contains("./unavailable") && message.contains("./dist/not-built.js"),
        "{message}"
    );
    Ok(())
}
