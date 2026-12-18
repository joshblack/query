use std::{
    collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry},
    fs,
};

use anyhow::{Context, Result, ensure};
use cssparser::{Delimiter, ParseError, Parser, ParserInput, ToCss, Token};
use serde::Serialize;

use crate::{
    ComponentId, ListPage, ModuleId, Pagination, Position, Project, Span,
    components::{CssClass, StyleUse},
    exports::ValueOrigin,
    insights::ComponentIndex,
    project::normalize,
};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CssRule {
    pub path: String,
    pub selector: String,
    pub conditions: Vec<String>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
pub struct CssDeclaration {
    pub property: String,
    pub value: String,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize)]
pub struct StyleLocation {
    pub path: String,
    pub span: Span,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleOverride {
    pub rule: CssRule,
    pub declaration: CssDeclaration,
    pub competing_rule: CssRule,
    pub competing_declaration: CssDeclaration,
    pub element: StyleLocation,
    pub forwarded_at: Option<StyleLocation>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CssClassUse {
    pub kind: CssClassUseKind,
    pub classes: Vec<String>,
    pub span: Span,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CssClassUseKind {
    Element,
    ComponentProp,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleImpact {
    pub id: ComponentId,
    pub module_id: ModuleId,
    pub path: String,
    pub binding: String,
    pub degree: usize,
    pub uses: Vec<CssClassUse>,
    pub overrides: Vec<StyleOverride>,
    pub via: Option<StyleLocation>,
}

#[derive(Debug)]
pub struct StyleAnalysis {
    pub page: ListPage<StyleImpact>,
    pub rules: Vec<CssRule>,
    pub diagnostics: Vec<String>,
}

struct Rule {
    source: CssRule,
    classes: BTreeSet<String>,
    compound: bool,
    declarations: Vec<Declaration>,
}

#[derive(Clone)]
struct Declaration {
    source: CssDeclaration,
    value_tokens: Vec<String>,
}

#[derive(Default)]
struct Evidence {
    degree: usize,
    uses: Vec<CssClassUse>,
    overrides: Vec<StyleOverride>,
    via: Option<StyleLocation>,
}

impl Project {
    /// Traces a CSS Modules selector to JSX and reports declarations that can
    /// compete on the same element. It does not choose a cascade winner.
    pub fn list_style_impact(
        &self,
        path: &str,
        selector: &str,
        property: Option<&str>,
        pagination: Pagination,
    ) -> Result<StyleAnalysis> {
        let path = normalize(".", path).context("expected a project-relative stylesheet path")?;
        ensure!(path.ends_with(".module.css"), "expected a .module.css path");
        let selector = selector.trim_matches(css_whitespace);
        ensure!(!selector.is_empty(), "expected a CSS selector");
        let property = property.map(|name| property_name(name.trim()));
        ensure!(
            property.as_ref().is_none_or(|name| !name.is_empty()),
            "expected a CSS property name"
        );
        let rules = self.read_style_rules(&path)?;
        let rules: Vec<_> = rules
            .iter()
            .filter(|rule| {
                rule.source.selector == selector
                    && property.as_ref().is_none_or(|name| {
                        rule.declarations.iter().any(|d| d.source.property == *name)
                    })
            })
            .collect();
        let selected: BTreeSet<_> = rules.iter().flat_map(|rule| &rule.classes).collect();
        let source_rules = rules.iter().map(|rule| rule.source.clone()).collect();
        if selected.is_empty() {
            return Ok(StyleAnalysis {
                page: pagination.collect(std::iter::empty()),
                rules: source_rules,
                diagnostics: Vec::new(),
            });
        }

        let ComponentIndex {
            graph,
            styles,
            mut diagnostics,
            ..
        } = self.component_index(true)?;
        let mut competitors = Competitors {
            project: self,
            path: &path,
            rules: &rules,
            property: property.as_deref(),
            sheets: BTreeMap::new(),
            diagnostics: &mut diagnostics,
        };
        let uses_selection =
            |class: &CssClass| class.path == path && selected.contains(&class.name);
        let mut evidence = BTreeMap::<_, Evidence>::new();
        for (owner, sites) in &styles {
            for site in sites {
                let classes: Vec<_> = site
                    .classes
                    .iter()
                    .filter(|class| uses_selection(class))
                    .map(|class| class.name.clone())
                    .collect();
                if !classes.is_empty() {
                    let row = evidence.entry(owner.clone()).or_default();
                    row.uses.push(CssClassUse {
                        kind: if site.intrinsic {
                            CssClassUseKind::Element
                        } else {
                            CssClassUseKind::ComponentProp
                        },
                        classes,
                        span: site.span,
                    });
                    if site.intrinsic {
                        competitors.append(
                            &site.classes,
                            None,
                            &owner.0,
                            site.span,
                            &mut row.overrides,
                        );
                    }
                }
            }
        }

        for (target, usage) in &graph {
            let ValueOrigin::Module(path, binding) = target else {
                continue;
            };
            let Some(elements) = styles.get(&(path.clone(), binding.clone())) else {
                continue;
            };
            for element in elements
                .iter()
                .filter(|site| site.intrinsic && site.forwards_class_name)
            {
                for (caller, edges) in &usage.consumers {
                    let Some(sites) = styles.get(caller) else {
                        continue;
                    };
                    for site in sites.iter().filter(|site| {
                        !site.intrinsic && edges.uses.iter().any(|edge| same_site(site, edge.span))
                    }) {
                        let classes = element
                            .classes
                            .union(&site.classes)
                            .cloned()
                            .collect::<BTreeSet<_>>();
                        if !classes.iter().any(uses_selection) {
                            continue;
                        }
                        let mut overrides = Vec::new();
                        competitors.append(
                            &classes,
                            Some((site, &caller.0)),
                            path,
                            element.span,
                            &mut overrides,
                        );
                        if !overrides.is_empty() {
                            let row = evidence.entry(caller.clone()).or_default();
                            row.overrides.extend(overrides);
                            if row.via.is_none() && row.uses.is_empty() {
                                row.via = Some(StyleLocation {
                                    path: caller.0.clone(),
                                    span: site.span,
                                });
                            }
                        }
                    }
                }
            }
        }
        let mut pending = VecDeque::new();
        for row in evidence.values_mut() {
            row.degree = usize::from(row.uses.is_empty());
        }
        // Enqueue all direct class uses before sites found through forwarding.
        for degree in [0, 1] {
            pending.extend(
                evidence
                    .iter()
                    .filter(|(_, row)| row.degree == degree)
                    .map(|(owner, row)| (owner.clone(), row.degree)),
            );
        }
        while let Some(((path, binding), degree)) = pending.pop_front() {
            let Some(usage) = graph.get(&ValueOrigin::Module(path, binding)) else {
                continue;
            };
            for (caller, sites) in &usage.consumers {
                if let Entry::Vacant(entry) = evidence.entry(caller.clone())
                    && let Some(site) = sites.uses.first()
                {
                    entry.insert(Evidence {
                        degree: degree + 1,
                        via: Some(StyleLocation {
                            path: caller.0.clone(),
                            span: site.span,
                        }),
                        ..Evidence::default()
                    });
                    pending.push_back((caller.clone(), degree + 1));
                }
            }
        }

        let mut rows: Vec<_> = evidence
            .into_iter()
            .map(|((path, binding), row)| {
                let module_id = self.module_id(&path);
                StyleImpact {
                    id: ComponentId::new(module_id, &binding),
                    module_id,
                    path,
                    binding,
                    degree: row.degree,
                    uses: row.uses,
                    overrides: row.overrides,
                    via: row.via,
                }
            })
            .collect();
        rows.sort_unstable_by(|a, b| {
            (a.degree, &a.path, &a.binding).cmp(&(b.degree, &b.path, &b.binding))
        });
        Ok(StyleAnalysis {
            page: pagination.collect(rows.into_iter()),
            rules: source_rules,
            diagnostics,
        })
    }

    fn read_style_rules(&self, path: &str) -> Result<Vec<Rule>> {
        ensure!(
            !path.split('/').any(|part| part == "node_modules"),
            "expected a project stylesheet"
        );
        let file = self
            .root
            .join(path)
            .canonicalize()
            .with_context(|| format!("resolve {path}"))?;
        ensure!(
            file.starts_with(&self.root) && file.is_file(),
            "{path} is not a project stylesheet"
        );
        let source = fs::read_to_string(file).with_context(|| format!("read {path}"))?;
        let mut input = ParserInput::new(&source);
        let mut rules = Vec::new();
        read_rules(
            &mut Parser::new(&mut input),
            path,
            &SourceIndex::new(&source),
            &[],
            &mut rules,
        );
        Ok(rules)
    }
}

fn same_site(site: &StyleUse, span: Span) -> bool {
    site.span.start.line == span.start.line && site.span.start.column == span.start.column
}

struct Competitors<'a> {
    project: &'a Project,
    path: &'a str,
    rules: &'a [&'a Rule],
    property: Option<&'a str>,
    sheets: BTreeMap<String, Vec<Rule>>,
    diagnostics: &'a mut Vec<String>,
}

impl Competitors<'_> {
    fn append(
        &mut self,
        classes: &BTreeSet<CssClass>,
        forwarded: Option<(&StyleUse, &str)>,
        path: &str,
        span: Span,
        overrides: &mut Vec<StyleOverride>,
    ) {
        if classes.len() < 2 {
            return;
        }
        for rule in self.rules.iter().filter(|rule| rule.compound) {
            let name = rule
                .classes
                .first()
                .expect("compound selector has one class");
            let Some(selected) = classes
                .iter()
                .find(|class| class.path == self.path && class.name == *name)
            else {
                continue;
            };
            for class in classes.iter().filter(|class| *class != selected) {
                if forwarded.is_some_and(|(site, _)| {
                    !site.classes.contains(selected) && !site.classes.contains(class)
                }) {
                    continue;
                }
                let other = self.sheets.entry(class.path.clone()).or_insert_with(|| {
                    self.project
                        .read_style_rules(&class.path)
                        .unwrap_or_else(|error| {
                            self.diagnostics
                                .push(format!("Stylesheet {}: {error:#}", class.path));
                            Vec::new()
                        })
                });
                for competing_rule in other
                    .iter()
                    .filter(|rule| rule.compound && rule.classes.contains(&class.name))
                {
                    for declaration in rule.declarations.iter().filter(|decl| {
                        self.property
                            .is_none_or(|name| name == decl.source.property)
                    }) {
                        for competing in competing_rule.declarations.iter().filter(|other| {
                            other.source.property == declaration.source.property
                                && other.value_tokens != declaration.value_tokens
                        }) {
                            overrides.push(StyleOverride {
                                rule: rule.source.clone(),
                                declaration: declaration.source.clone(),
                                competing_rule: competing_rule.source.clone(),
                                competing_declaration: competing.source.clone(),
                                element: StyleLocation {
                                    path: path.into(),
                                    span,
                                },
                                forwarded_at: forwarded.map(|(site, path)| StyleLocation {
                                    path: path.into(),
                                    span: site.span,
                                }),
                            });
                        }
                    }
                }
            }
        }
    }
}

fn read_rules(
    input: &mut Parser<'_, '_>,
    path: &str,
    source: &SourceIndex,
    conditions: &[String],
    rules: &mut Vec<Rule>,
) {
    while !input.is_exhausted() {
        input.skip_whitespace();
        let start = input.position();
        let prelude = input.parse_until_before(
            Delimiter::CurlyBracketBlock | Delimiter::Semicolon,
            |input| {
                let state = input.state();
                if let Ok(Token::AtKeyword(name)) = input.next().cloned() {
                    consume(input);
                    Ok::<_, cssparser::ParseError<'_, ()>>((
                        Some(name.to_ascii_lowercase()),
                        Vec::new(),
                    ))
                } else {
                    input.reset(&state);
                    let mut selectors = Vec::new();
                    while !input.is_exhausted() {
                        let selector = input.parse_until_after(Delimiter::Comma, |input| {
                            Ok::<_, cssparser::ParseError<'_, ()>>(read_selector(
                                input, path, source, conditions,
                            ))
                        })?;
                        selectors.push(selector);
                    }
                    Ok((None, selectors))
                }
            },
        );
        let end = input.position();
        let Ok(Token::CurlyBracketBlock) = input.next() else {
            continue;
        };
        let Ok((at_rule, selectors)) = prelude else {
            continue;
        };
        if let Some(at_rule) = at_rule {
            if matches!(
                at_rule.as_str(),
                "media" | "supports" | "container" | "layer"
            ) {
                let mut nested = conditions.to_vec();
                nested.push(input.slice(start..end).trim().into());
                let _ = input.parse_nested_block(|input| {
                    read_rules(input, path, source, &nested, rules);
                    Ok::<_, cssparser::ParseError<'_, ()>>(())
                });
            }
            continue;
        }
        let declarations = input
            .parse_nested_block(|input| {
                Ok::<_, cssparser::ParseError<'_, ()>>(read_declarations(input, source))
            })
            .unwrap_or_default();
        rules.extend(selectors.into_iter().map(|mut rule| {
            rule.declarations.clone_from(&declarations);
            rule
        }));
    }
}

fn css_whitespace(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\n' | '\r' | '\x0c')
}

fn read_selector(
    input: &mut Parser<'_, '_>,
    path: &str,
    source: &SourceIndex,
    conditions: &[String],
) -> Rule {
    input.skip_whitespace();
    let start = input.position();
    let mut classes = BTreeSet::new();
    let compound = read_selector_classes(input, true, &mut classes);
    let text = input.slice_from(start).trim_end_matches(css_whitespace);
    let span = source.span(start.byte_index(), start.byte_index() + text.len());
    Rule {
        source: CssRule {
            path: path.into(),
            selector: text.into(),
            conditions: conditions.to_vec(),
            span,
        },
        compound: compound && classes.len() == 1,
        classes,
        declarations: Vec::new(),
    }
}

fn read_selector_classes(
    input: &mut Parser<'_, '_>,
    mut local: bool,
    classes: &mut BTreeSet<String>,
) -> bool {
    #[derive(PartialEq)]
    enum Part {
        Start,
        Class(bool),
        Tail,
        Pseudo(bool),
        Other,
    }

    input.skip_whitespace();
    let mut compound = true;
    let mut whitespace = false;
    let mut part = Part::Start;
    while let Ok(token) = input.next_including_whitespace().cloned() {
        if matches!(token, Token::WhiteSpace(_)) {
            whitespace = true;
            continue;
        }
        compound &= !whitespace;
        part = match token {
            Token::Delim('.') => {
                compound &= part == Part::Start;
                Part::Class(local)
            }
            Token::Ident(name) if matches!(part, Part::Class(_)) && !whitespace => {
                if part == Part::Class(true) {
                    classes.insert(name.to_string());
                }
                Part::Tail
            }
            Token::Colon => {
                if part == Part::Start {
                    Part::Pseudo(true)
                } else if part == Part::Tail {
                    Part::Pseudo(false)
                } else {
                    compound = false;
                    Part::Other
                }
            }
            Token::Ident(name) if matches!(part, Part::Pseudo(_)) => {
                if matches!(name.as_ref(), "global" | "local") {
                    local = name.as_ref() == "local";
                    compound = false;
                }
                compound &= part == Part::Pseudo(false)
                    && !["before", "after", "first-line", "first-letter"]
                        .iter()
                        .any(|pseudo| name.eq_ignore_ascii_case(pseudo));
                Part::Tail
            }
            Token::Function(name)
                if matches!(part, Part::Pseudo(_))
                    && matches!(name.as_ref(), "local" | "global") =>
            {
                let inner_local = name.as_ref() == "local";
                let simple = input
                    .parse_nested_block(|input| {
                        Ok::<_, ParseError<'_, ()>>(read_selector_classes(
                            input,
                            inner_local,
                            classes,
                        ))
                    })
                    .unwrap_or(false);
                compound &= part == Part::Pseudo(true) && inner_local && simple;
                Part::Tail
            }
            Token::SquareBracketBlock => {
                compound &= part == Part::Tail;
                let _ = input.parse_nested_block(|input| {
                    consume(input);
                    Ok::<_, cssparser::ParseError<'_, ()>>(())
                });
                Part::Tail
            }
            _ => {
                compound = false;
                Part::Other
            }
        };
        whitespace = false;
    }
    compound && part == Part::Tail
}

fn read_declarations(input: &mut Parser<'_, '_>, source: &SourceIndex) -> Vec<Declaration> {
    let mut declarations = Vec::new();
    while !input.is_exhausted() {
        input.skip_whitespace();
        let start = input.position();
        let state = input.state();
        let custom = input
            .expect_ident()
            .is_ok_and(|name| name.starts_with("--"))
            && input.expect_colon().is_ok();
        input.reset(&state);
        let delimiter = if custom {
            Delimiter::Semicolon
        } else {
            Delimiter::Semicolon | Delimiter::CurlyBracketBlock
        };
        let result = input.parse_until_before(delimiter, |input| {
            let name = property_name(input.expect_ident()?.as_ref());
            input.expect_colon()?;
            input.skip_whitespace();
            let value = input.position();
            let mut value_tokens = Vec::new();
            read_value_tokens(input, true, &mut value_tokens)?;
            let text = input.slice_from(value).trim();
            Ok((name, text, value_tokens))
        });
        let end = input.position();
        let nested = matches!(input.next(), Ok(Token::CurlyBracketBlock));
        if let Ok((property, value, value_tokens)) = result
            && !nested
            && !value.is_empty()
            && property != "composes"
        {
            declarations.push(Declaration {
                source: CssDeclaration {
                    property,
                    value: value.into(),
                    span: source.span(start.byte_index(), end.byte_index()),
                },
                value_tokens,
            });
        }
    }
    declarations
}

fn read_value_tokens<'i>(
    input: &mut Parser<'i, '_>,
    strip_important: bool,
    tokens: &mut Vec<String>,
) -> Result<(), ParseError<'i, ()>> {
    while let Ok(token) = input.next().cloned() {
        if strip_important
            && token == Token::Delim('!')
            && input
                .try_parse(|input| {
                    input.expect_ident_matching("important")?;
                    input.expect_exhausted()
                })
                .is_ok()
        {
            consume(input);
            break;
        }
        let close = match token {
            Token::Function(_) | Token::ParenthesisBlock => Some(")"),
            Token::SquareBracketBlock => Some("]"),
            Token::CurlyBracketBlock => Some("}"),
            _ => None,
        };
        tokens.push(token.to_css_string());
        if let Some(close) = close {
            input.parse_nested_block(|input| read_value_tokens(input, false, tokens))?;
            tokens.push(close.into());
        }
    }
    Ok(())
}

fn consume(input: &mut Parser<'_, '_>) {
    while input.next_including_whitespace().is_ok() {}
}

fn property_name(name: &str) -> String {
    if name.starts_with("--") {
        name.into()
    } else {
        name.to_ascii_lowercase()
    }
}

struct SourceIndex {
    lines: Vec<(usize, usize)>,
    utf16_adjustments: Vec<(usize, usize)>,
}

impl SourceIndex {
    fn new(source: &str) -> Self {
        let mut lines = vec![(0, 0)];
        let mut utf16_adjustments = vec![(0, 0)];
        let mut adjustment = 0;
        for (start, character) in source.char_indices() {
            let end = start + character.len_utf8();
            if character == '\n' {
                lines.push((end, end - adjustment));
            } else if !character.is_ascii() {
                adjustment += character.len_utf8() - character.len_utf16();
                utf16_adjustments.push((end, adjustment));
            }
        }
        Self {
            lines,
            utf16_adjustments,
        }
    }

    fn span(&self, start: usize, end: usize) -> Span {
        let position = |offset| {
            let line = self.lines.partition_point(|&(start, _)| start <= offset);
            let adjustment = self
                .utf16_adjustments
                .partition_point(|&(end, _)| end <= offset);
            let utf16_offset = offset - self.utf16_adjustments[adjustment - 1].1;
            Position {
                line,
                column: utf16_offset - self.lines[line - 1].1 + 1,
            }
        };
        Span {
            start: position(start),
            end: position(end),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selectors_keep_local_classes_separate_from_global_classes_and_attributes() {
        let source = r#"
            @layer controls {
                .root[data-value=".not-a-class"], :global(.outside) .link {
                    --accent: red;
                }
                :global .outside { color: red; }
                .parent > .child { color: green; }
            }
        "#;
        let mut input = ParserInput::new(source);
        let mut rules = Vec::new();
        read_rules(
            &mut Parser::new(&mut input),
            "Styles.module.css",
            &SourceIndex::new(source),
            &[],
            &mut rules,
        );
        assert_eq!(rules.len(), 4);
        assert_eq!(
            rules[0].source.selector,
            r#".root[data-value=".not-a-class"]"#
        );
        assert_eq!(rules[0].classes, BTreeSet::from(["root".into()]));
        assert!(rules[0].compound);
        assert_eq!(rules[0].declarations[0].source.property, "--accent");
        assert_eq!(rules[1].source.conditions, ["@layer controls"]);
        assert_eq!(rules[1].classes, BTreeSet::from(["link".into()]));
        assert!(!rules[1].compound);
        assert!(rules[2].classes.is_empty());
        assert_eq!(
            rules[3].classes,
            BTreeSet::from(["child".into(), "parent".into()])
        );
        assert!(!rules[3].compound);
    }

    #[test]
    fn selectors_preserve_non_ascii_whitespace_as_identifier_text() {
        let source = "\u{a0}.猫 \t{ color: red }";
        let mut input = ParserInput::new(source);
        let mut rules = Vec::new();
        read_rules(
            &mut Parser::new(&mut input),
            "Styles.module.css",
            &SourceIndex::new(source),
            &[],
            &mut rules,
        );
        assert_eq!(rules[0].source.selector, "\u{a0}.猫");
        assert_eq!(rules[0].source.span.start.column, 1);
        assert_eq!(rules[0].source.span.end.column, 4);
    }

    #[test]
    fn legacy_pseudo_elements_do_not_match_the_host_element() {
        let source = ".root:BEFORE, .root:After, .root:First-Line, .root:First-Letter, .root:hover { color: red }";
        let mut input = ParserInput::new(source);
        let mut rules = Vec::new();
        read_rules(
            &mut Parser::new(&mut input),
            "Styles.module.css",
            &SourceIndex::new(source),
            &[],
            &mut rules,
        );
        assert_eq!(
            rules.iter().map(|rule| rule.compound).collect::<Vec<_>>(),
            [false, false, false, false, true]
        );
    }

    #[test]
    fn stylesheet_locations_count_utf16_columns_after_comments_and_newlines() {
        let source = "/* 🚀 */ .é { --x: { color: red }; }\n  .z { color: blue }";
        let mut input = ParserInput::new(source);
        let mut rules = Vec::new();
        read_rules(
            &mut Parser::new(&mut input),
            "Styles.module.css",
            &SourceIndex::new(source),
            &[],
            &mut rules,
        );
        assert_eq!(rules[0].source.span.start.column, 10);
        assert_eq!(rules[0].source.span.end.column, 12);
        assert_eq!(rules[0].declarations[0].source.span.start.column, 15);
        assert_eq!(rules[1].source.span.start.line, 2);
        assert_eq!(rules[1].source.span.start.column, 3);
    }
}
