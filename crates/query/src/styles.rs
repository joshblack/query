use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry},
    fs,
    ops::Range,
};

use anyhow::{Context, Result, ensure};
use cssparser::{Delimiter, ParseError, Parser, ParserInput, SourcePosition, ToCss, Token};
use serde::Serialize;

use crate::{
    ComponentId, ListPage, ModuleId, Pagination, Project, Span,
    components::{CssClass, InlineStyle, StyleUse},
    exports::ValueOrigin,
    insights::ComponentIndex,
    project::normalize,
    syntax::SourceIndex,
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
    /// The value as written, without `!important`.
    pub value: String,
    pub important: bool,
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

/// A declaration from a static `style` object in JSX.
#[derive(Clone, Debug, Serialize)]
pub struct InlineStyleDeclaration {
    pub path: String,
    /// The CSS property name, such as `background-color` for `backgroundColor`.
    pub property: String,
    /// The CSS value React writes, or `None` when the value is not static.
    pub value: Option<String>,
    pub span: Span,
}

/// A `style` declaration on the same DOM element as a matching rule.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InlineStyleOverride {
    pub rule: CssRule,
    pub declaration: CssDeclaration,
    pub inline: InlineStyleDeclaration,
    pub element: StyleLocation,
    pub forwarded_at: Option<StyleLocation>,
}

/// A rule from a stylesheet whose selector matches a search.
#[derive(Debug, Serialize)]
pub struct CssSelector {
    pub path: String,
    pub selector: String,
    pub conditions: Vec<String>,
    pub span: Span,
    pub declarations: Vec<CssDeclaration>,
}

#[derive(Debug)]
pub struct CssSelectorSearch {
    pub page: ListPage<CssSelector>,
    pub diagnostics: Vec<String>,
}

/// How `list_style_selectors` compares selectors as written in stylesheets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SelectorMatch {
    #[default]
    Exact,
    Contains,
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
    pub inline_overrides: Vec<InlineStyleOverride>,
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
    inline_overrides: Vec<InlineStyleOverride>,
    via: Option<StyleLocation>,
}

impl Project {
    /// Searches project `.css` and `.scss` stylesheets for selectors. Nested
    /// rules resolve to their full selector, and each selector in a
    /// comma-separated list is its own row. Without `selector`, it lists every
    /// rule.
    pub fn list_style_selectors(
        &self,
        selector: Option<&str>,
        mode: SelectorMatch,
        directory: Option<&str>,
        pagination: Pagination,
    ) -> Result<CssSelectorSearch> {
        let selector = selector.map(|selector| selector.trim_matches(css_whitespace));
        ensure!(
            selector.is_none_or(|selector| !selector.is_empty()),
            "expected a CSS selector (omit it to list every rule)"
        );
        let directory = match directory {
            Some(directory) => {
                normalize(".", directory).context("expected a project-relative directory")?
            }
            None => ".".into(),
        };
        let mut diagnostics = Vec::new();
        let mut rows = Vec::new();
        for path in self.stylesheet_files(&directory)? {
            let rules = match self.read_style_rules(&path, true, &mut diagnostics) {
                Ok(rules) => rules,
                Err(error) => {
                    diagnostics.push(format!("Stylesheet {path}: {error:#}"));
                    continue;
                }
            };
            rows.extend(
                rules
                    .into_iter()
                    .filter(|rule| match (selector, mode) {
                        (None, _) => true,
                        (Some(selector), SelectorMatch::Exact) => rule.source.selector == selector,
                        (Some(selector), SelectorMatch::Contains) => {
                            rule.source.selector.contains(selector)
                        }
                    })
                    .map(|rule| CssSelector {
                        path: rule.source.path,
                        selector: rule.source.selector,
                        conditions: rule.source.conditions,
                        span: rule.source.span,
                        declarations: rule
                            .declarations
                            .into_iter()
                            .map(|declaration| declaration.source)
                            .collect(),
                    }),
            );
        }
        Ok(CssSelectorSearch {
            page: pagination.collect(rows.into_iter()),
            diagnostics,
        })
    }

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
        let rules = self.read_style_rules(&path, false, &mut Vec::new())?;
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
                        competitors.append_inline(
                            &site.classes,
                            &site.inline,
                            &owner.0,
                            StyleLocation {
                                path: owner.0.clone(),
                                span: site.span,
                            },
                            None,
                            &mut row.inline_overrides,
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
                .filter(|site| site.intrinsic && (site.forwards_class_name || site.forwards_style))
            {
                for (caller, edges) in &usage.consumers {
                    let Some(sites) = styles.get(caller) else {
                        continue;
                    };
                    for site in sites.iter().filter(|site| {
                        !site.intrinsic
                            && edges
                                .component_roots()
                                .any(|edge| same_site(site, edge.span()))
                    }) {
                        let forwarded_classes = if element.forwards_class_name {
                            site.classes.clone()
                        } else {
                            BTreeSet::new()
                        };
                        let classes = element
                            .classes
                            .union(&forwarded_classes)
                            .cloned()
                            .collect::<BTreeSet<_>>();
                        if !classes.iter().any(uses_selection) {
                            continue;
                        }
                        let mut overrides = Vec::new();
                        if element.forwards_class_name {
                            competitors.append(
                                &classes,
                                Some((site, &caller.0)),
                                path,
                                element.span,
                                &mut overrides,
                            );
                        }
                        let forwarded_at = StyleLocation {
                            path: caller.0.clone(),
                            span: site.span,
                        };
                        let element_location = StyleLocation {
                            path: path.clone(),
                            span: element.span,
                        };
                        let mut inline_overrides = Vec::new();
                        if element.forwards_style {
                            competitors.append_inline(
                                &classes,
                                &site.inline,
                                &caller.0,
                                element_location,
                                Some(forwarded_at),
                                &mut inline_overrides,
                            );
                        } else {
                            // The element's own `style` already competes with its
                            // own classes in the component's row.
                            let caller_only = forwarded_classes
                                .difference(&element.classes)
                                .cloned()
                                .collect::<BTreeSet<_>>();
                            competitors.append_inline(
                                &caller_only,
                                &element.inline,
                                path,
                                element_location,
                                Some(forwarded_at),
                                &mut inline_overrides,
                            );
                        }
                        if !overrides.is_empty() || !inline_overrides.is_empty() {
                            let row = evidence.entry(caller.clone()).or_default();
                            row.overrides.extend(overrides);
                            row.inline_overrides.extend(inline_overrides);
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
                    && let Some(site) = sites.component_roots().next()
                {
                    entry.insert(Evidence {
                        degree: degree + 1,
                        via: Some(StyleLocation {
                            path: caller.0.clone(),
                            span: site.span(),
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
                    inline_overrides: row.inline_overrides,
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

    /// Reads the rules in a stylesheet. With `nesting`, nested rules resolve
    /// to their full selector. Otherwise only top-level rules and rules inside
    /// conditional group rules are read, as CSS Modules analysis expects.
    fn read_style_rules(
        &self,
        path: &str,
        nesting: bool,
        diagnostics: &mut Vec<String>,
    ) -> Result<Vec<Rule>> {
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
        Ok(parse_stylesheet(path, &source, nesting, diagnostics))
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
    /// Adds selected rules on an element with `classes` that set a property
    /// that a `style` declaration also sets to a different or unknown value.
    fn append_inline(
        &self,
        classes: &BTreeSet<CssClass>,
        inline: &[InlineStyle],
        inline_path: &str,
        element: StyleLocation,
        forwarded_at: Option<StyleLocation>,
        overrides: &mut Vec<InlineStyleOverride>,
    ) {
        if inline.is_empty() {
            return;
        }
        for rule in self.rules.iter().filter(|rule| {
            rule.compound
                && rule.classes.iter().all(|name| {
                    classes
                        .iter()
                        .any(|class| class.path == self.path && class.name == *name)
                })
        }) {
            for declaration in rule.declarations.iter().filter(|decl| {
                self.property
                    .is_none_or(|name| name == decl.source.property)
            }) {
                for style in inline.iter().filter(|style| {
                    style.property == declaration.source.property
                        && style
                            .value
                            .as_deref()
                            .is_none_or(|value| value_tokens(value) != declaration.value_tokens)
                }) {
                    overrides.push(InlineStyleOverride {
                        rule: rule.source.clone(),
                        declaration: declaration.source.clone(),
                        inline: InlineStyleDeclaration {
                            path: inline_path.into(),
                            property: style.property.clone(),
                            value: style.value.clone(),
                            span: style.span,
                        },
                        element: element.clone(),
                        forwarded_at: forwarded_at.clone(),
                    });
                }
            }
        }
    }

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
                        .read_style_rules(&class.path, false, &mut Vec::new())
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

/// A stylesheet being read. `text` is the source with Sass `//` comments
/// blanked out, and it supplies the text of selectors and values.
struct Sheet<'a> {
    path: &'a str,
    text: &'a str,
    index: &'a SourceIndex,
    nesting: bool,
    scss: bool,
}

impl Sheet<'_> {
    fn diagnostic(&self, offset: usize, message: &str) -> String {
        let line = self.index.span(offset, offset).start.line;
        format!("Stylesheet {}:{line}: {message}", self.path)
    }
}

/// A selector that encloses nested rules.
struct Parent {
    selector: String,
    span: Span,
}

/// Sass constructs whose blocks can produce rules that Query does not expand.
const SASS_BLOCKS: [&str; 7] = ["mixin", "if", "else", "each", "for", "while", "at-root"];

fn parse_stylesheet(
    path: &str,
    source: &str,
    nesting: bool,
    diagnostics: &mut Vec<String>,
) -> Vec<Rule> {
    let scss = path.ends_with(".scss");
    let (text, tokens) = if scss {
        let (text, tokens) = scss_sources(source);
        (Cow::Owned(text), Cow::Owned(tokens))
    } else {
        (Cow::Borrowed(source), Cow::Borrowed(source))
    };
    let index = SourceIndex::new(source);
    let sheet = Sheet {
        path,
        text: &text,
        index: &index,
        nesting,
        scss,
    };
    let mut input = ParserInput::new(&tokens);
    let mut rules = Vec::new();
    read_rules(
        &mut Parser::new(&mut input),
        &sheet,
        &[],
        &[],
        &mut rules,
        diagnostics,
    );
    rules
}

/// Returns the source with `//` comments blanked, and a copy to tokenize that
/// also blanks `#{...}` interpolation so it reads as part of an identifier.
/// Both keep every byte offset, so spans and text slices still line up with
/// the source.
fn scss_sources(source: &str) -> (String, String) {
    let bytes = source.as_bytes();
    let mut text = bytes.to_vec();
    let mut interpolations = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        let next = bytes.get(index + 1).copied();
        index = match (bytes[index], next) {
            (b'"' | b'\'', _) => skip_string(bytes, index, &mut interpolations),
            (b'\\', _) => index + 2,
            (b'/', Some(b'*')) => source[index + 2..]
                .find("*/")
                .map_or(bytes.len(), |end| index + end + 4),
            (b'/', Some(b'/')) => {
                let end = source[index..]
                    .find('\n')
                    .map_or(bytes.len(), |end| index + end);
                text[index..end].fill(b' ');
                end
            }
            (b'#', Some(b'{')) => skip_interpolation(bytes, index, &mut interpolations),
            (b'u' | b'U', _)
                if bytes[index..].len() >= 4
                    && bytes[index..index + 4].eq_ignore_ascii_case(b"url(")
                    && (index == 0
                        || !(bytes[index - 1].is_ascii_alphanumeric()
                            || matches!(bytes[index - 1], b'-' | b'_'))) =>
            {
                let start = index + 4;
                let value = source[start..].trim_start();
                if value.starts_with(['"', '\'']) {
                    start
                } else {
                    skip_url(bytes, start, &mut interpolations)
                }
            }
            _ => index + 1,
        };
    }
    let mut tokens = text.clone();
    for range in interpolations {
        tokens[range].fill(b'_');
    }
    let text = String::from_utf8(text).expect("blanking whole characters keeps UTF-8");
    let tokens = String::from_utf8(tokens).expect("blanking whole characters keeps UTF-8");
    (text, tokens)
}

/// Returns the index after a quoted string that starts at `index`, adding
/// any `#{...}` interpolation inside it to `interpolations`.
fn skip_string(bytes: &[u8], mut index: usize, interpolations: &mut Vec<Range<usize>>) -> usize {
    let quote = bytes[index];
    index += 1;
    while index < bytes.len() {
        match (bytes[index], bytes.get(index + 1)) {
            (b'\\', _) => index += 2,
            (b'\n', _) => return index,
            (b'#', Some(b'{')) => index = skip_interpolation(bytes, index, interpolations),
            (character, _) if character == quote => return index + 1,
            _ => index += 1,
        }
    }
    bytes.len()
}

/// Returns the index after the `)` that closes an unquoted `url(`, adding
/// any `#{...}` interpolation inside it to `interpolations`.
fn skip_url(bytes: &[u8], mut index: usize, interpolations: &mut Vec<Range<usize>>) -> usize {
    while index < bytes.len() {
        match (bytes[index], bytes.get(index + 1)) {
            (b'\\', _) => index += 2,
            (b'#', Some(b'{')) => index = skip_interpolation(bytes, index, interpolations),
            (b')', _) => return index + 1,
            _ => index += 1,
        }
    }
    bytes.len()
}

/// Returns the index after `#{...}` interpolation that starts at `index`,
/// skipping strings and nested interpolation inside it. Adds the whole
/// expression to `interpolations` when it is closed.
fn skip_interpolation(bytes: &[u8], start: usize, interpolations: &mut Vec<Range<usize>>) -> usize {
    let mut depth = 0;
    let mut index = start + 1;
    while index < bytes.len() {
        match bytes[index] {
            b'"' | b'\'' => {
                index = skip_string(bytes, index, interpolations);
                continue;
            }
            b'/' if bytes.get(index + 1) == Some(&b'*') => {
                index = bytes[index + 2..]
                    .windows(2)
                    .position(|pair| pair == b"*/")
                    .map_or(bytes.len(), |end| index + end + 4);
                continue;
            }
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    interpolations.push(start..index + 1);
                    return index + 1;
                }
            }
            _ => {}
        }
        index += 1;
    }
    bytes.len()
}

/// Reads rules until the end of `input`. Inside a style rule (`parents` is
/// not empty), it returns the block's declarations and, with nesting, adds
/// nested rules with their full selectors.
fn read_rules(
    input: &mut Parser<'_, '_>,
    sheet: &Sheet<'_>,
    parents: &[Parent],
    conditions: &[String],
    rules: &mut Vec<Rule>,
    diagnostics: &mut Vec<String>,
) -> Vec<Declaration> {
    let mut declarations = Vec::new();
    while !input.is_exhausted() {
        input.skip_whitespace();
        let start = input.position();
        if !parents.is_empty() {
            let state = input.state();
            match read_declaration(input, sheet) {
                Some(declaration) => {
                    declarations.extend(declaration);
                    continue;
                }
                None if sheet.nesting => input.reset(&state),
                None => continue,
            }
        }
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
                                input, sheet, conditions,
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
        let prelude = sheet.text[start.byte_index()..end.byte_index()].trim();
        if let Some(at_rule) = at_rule {
            if matches!(
                at_rule.as_str(),
                "media" | "supports" | "container" | "layer"
            ) || (sheet.scss && at_rule == "include")
            {
                let mut nested = conditions.to_vec();
                nested.push(prelude.into());
                let mut nested_rules = Vec::new();
                let declarations = input
                    .parse_nested_block(|input| {
                        Ok::<_, cssparser::ParseError<'_, ()>>(read_rules(
                            input,
                            sheet,
                            parents,
                            &nested,
                            &mut nested_rules,
                            diagnostics,
                        ))
                    })
                    .unwrap_or_default();
                if !declarations.is_empty() {
                    rules.extend(parents.iter().map(|parent| {
                        let mut rule =
                            nested_rule(sheet.path, &parent.selector, parent.span, &nested);
                        rule.declarations.clone_from(&declarations);
                        rule
                    }));
                }
                rules.extend(nested_rules);
            } else if sheet.nesting && keyframes(&at_rule) {
                let mut nested = conditions.to_vec();
                nested.push(prelude.into());
                let _ = input.parse_nested_block(|input| {
                    read_keyframes(input, sheet, &nested, rules, diagnostics);
                    Ok::<_, cssparser::ParseError<'_, ()>>(())
                });
            } else if sheet.scss && SASS_BLOCKS.contains(&at_rule.as_str()) {
                diagnostics.push(sheet.diagnostic(
                    start.byte_index(),
                    &format!(
                        "skipped @{at_rule} block (Sass mixins and control flow are not expanded)"
                    ),
                ));
            }
            continue;
        }
        if sheet.scss && !parents.is_empty() && nested_property(prelude) {
            diagnostics.push(sheet.diagnostic(
                start.byte_index(),
                "skipped nested property block (Sass nested properties are not supported)",
            ));
            continue;
        }
        let selectors: Vec<Rule> = if parents.is_empty() {
            selectors
        } else {
            selectors
                .iter()
                .flat_map(|child| {
                    nest_selector(parents, &child.source.selector, sheet.scss)
                        .into_iter()
                        .map(|selector| {
                            nested_rule(sheet.path, &selector, child.source.span, conditions)
                        })
                })
                .collect()
        };
        let enclosing: Vec<_> = selectors
            .iter()
            .map(|rule| Parent {
                selector: rule.source.selector.clone(),
                span: rule.source.span,
            })
            .collect();
        let mut nested_rules = Vec::new();
        let declarations = input
            .parse_nested_block(|input| {
                Ok::<_, cssparser::ParseError<'_, ()>>(read_rules(
                    input,
                    sheet,
                    &enclosing,
                    conditions,
                    &mut nested_rules,
                    diagnostics,
                ))
            })
            .unwrap_or_default();
        rules.extend(selectors.into_iter().map(|mut rule| {
            rule.declarations.clone_from(&declarations);
            rule
        }));
        rules.extend(nested_rules);
    }
    declarations
}

/// Whether a lowercase at-rule name is `keyframes`, with or without a vendor
/// prefix such as `-webkit-`.
fn keyframes(name: &str) -> bool {
    name == "keyframes"
        || name
            .strip_suffix("-keyframes")
            .and_then(|prefix| prefix.strip_prefix('-'))
            .is_some_and(|vendor| !vendor.is_empty() && !vendor.contains('-'))
}

/// Reads the steps of a `@keyframes` block, such as `from, to` and `50%`.
/// Each step selector is its own rule, and the steps don't nest under any
/// enclosing style rule. Step bodies read like style rule bodies, so nested
/// conditions such as a Sass `@include` with a content block still apply.
fn read_keyframes(
    input: &mut Parser<'_, '_>,
    sheet: &Sheet<'_>,
    conditions: &[String],
    rules: &mut Vec<Rule>,
    diagnostics: &mut Vec<String>,
) {
    while !input.is_exhausted() {
        input.skip_whitespace();
        let start = input.position();
        let state = input.state();
        if let Ok(Token::AtKeyword(name)) = input.next().cloned() {
            let name = name.to_ascii_lowercase();
            let _ = input.parse_until_before(
                Delimiter::CurlyBracketBlock | Delimiter::Semicolon,
                |input| {
                    consume(input);
                    Ok::<_, cssparser::ParseError<'_, ()>>(())
                },
            );
            if matches!(input.next(), Ok(Token::CurlyBracketBlock))
                && sheet.scss
                && SASS_BLOCKS.contains(&name.as_str())
            {
                diagnostics.push(sheet.diagnostic(
                    start.byte_index(),
                    &format!(
                        "skipped @{name} block (Sass mixins and control flow are not expanded)"
                    ),
                ));
            }
            continue;
        }
        input.reset(&state);
        let steps = input.parse_until_before(
            Delimiter::CurlyBracketBlock | Delimiter::Semicolon,
            |input| {
                let mut steps = Vec::new();
                while !input.is_exhausted() {
                    steps.push(input.parse_until_after(Delimiter::Comma, |input| {
                        Ok::<_, cssparser::ParseError<'_, ()>>(read_selector(
                            input, sheet, conditions,
                        ))
                    })?);
                }
                Ok(steps)
            },
        );
        let Ok(Token::CurlyBracketBlock) = input.next() else {
            continue;
        };
        let steps: Vec<Rule> = steps
            .unwrap_or_default()
            .into_iter()
            .filter(|step| !step.source.selector.is_empty())
            .collect();
        if steps.is_empty() {
            continue;
        }
        let enclosing: Vec<_> = steps
            .iter()
            .map(|step| Parent {
                selector: step.source.selector.clone(),
                span: step.source.span,
            })
            .collect();
        let mut nested_rules = Vec::new();
        let declarations = input
            .parse_nested_block(|input| {
                Ok::<_, cssparser::ParseError<'_, ()>>(read_rules(
                    input,
                    sheet,
                    &enclosing,
                    conditions,
                    &mut nested_rules,
                    diagnostics,
                ))
            })
            .unwrap_or_default();
        rules.extend(steps.into_iter().map(|mut step| {
            step.declarations.clone_from(&declarations);
            step
        }));
        rules.extend(nested_rules);
    }
}

/// Whether a nested prelude is a Sass nested property, such as `font: {`.
fn nested_property(prelude: &str) -> bool {
    prelude.split_once(':').is_some_and(|(name, rest)| {
        let name = name.trim_end();
        !name.is_empty()
            && name
                .chars()
                .all(|character| character.is_alphanumeric() || matches!(character, '-' | '_'))
            && rest.chars().next().is_none_or(char::is_whitespace)
    })
}

/// Resolves a nested selector against its parents. A selector without `&`
/// is a descendant of each parent. Each `&` in the selector's own compound
/// selectors refers to any parent, so several `&` make every combination. An
/// `&` inside a functional selector, such as `:not(&)`, keeps the whole parent
/// list, as `:is(.a, .b)`, with any SCSS suffix such as `&--large` applied to
/// each parent. In CSS, a complex parent such as `.a .b` stays grouped as
/// `:is(.a .b)` unless the `&` starts the selector.
fn nest_selector(parents: &[Parent], child: &str, scss: bool) -> Vec<String> {
    let references = parent_references(child, scss);
    if references.is_empty() {
        return parents
            .iter()
            .map(|parent| format!("{} {child}", parent.selector))
            .collect();
    }
    let mut selectors = vec![String::new()];
    let mut from = 0;
    for (reference, functional) in references {
        let text = &child[from..reference.start];
        let grouped = |parent: &str| {
            if scss || reference.start == 0 || !complex_selector(parent) {
                parent.to_string()
            } else {
                format!(":is({parent})")
            }
        };
        if functional {
            let suffix = if scss {
                let length = child[reference.end..]
                    .find(|character: char| {
                        !(character.is_alphanumeric()
                            || matches!(character, '-' | '_')
                            || !character.is_ascii())
                    })
                    .unwrap_or(child.len() - reference.end);
                &child[reference.end..reference.end + length]
            } else {
                ""
            };
            let list = match parents {
                [parent] => grouped(&format!("{}{suffix}", parent.selector)),
                _ => format!(
                    ":is({})",
                    parents
                        .iter()
                        .map(|parent| format!("{}{suffix}", parent.selector))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            };
            selectors = selectors
                .iter()
                .map(|selector| format!("{selector}{text}{list}"))
                .collect();
            from = reference.end + suffix.len();
        } else {
            selectors = selectors
                .iter()
                .flat_map(|selector| {
                    parents
                        .iter()
                        .map(move |parent| format!("{selector}{text}{}", grouped(&parent.selector)))
                })
                .collect();
            from = reference.end;
        }
    }
    for selector in &mut selectors {
        selector.push_str(&child[from..]);
    }
    selectors
}

/// Whether a selector has a combinator outside parentheses, brackets, and
/// strings, such as `.a .b` or `.a > .b`.
fn complex_selector(selector: &str) -> bool {
    let mut quote = None;
    let mut depth = 0_usize;
    let mut characters = selector.trim().chars();
    while let Some(character) = characters.next() {
        match (quote, character) {
            (_, '\\') => {
                characters.next();
            }
            (None, '"' | '\'') => quote = Some(character),
            (Some(open), _) if open == character => quote = None,
            (Some(_), _) => {}
            (None, '(' | '[') => depth += 1,
            (None, ')' | ']') => depth = depth.saturating_sub(1),
            (None, '>' | '+' | '~') if depth == 0 => return true,
            (None, character) if depth == 0 && character.is_whitespace() => return true,
            _ => {}
        }
    }
    false
}

/// Finds `&` parent references (and `#{&}` in SCSS) outside strings,
/// comments, and escapes. Each comes with whether it is inside a functional
/// selector, such as `:not(&)`.
fn parent_references(selector: &str, scss: bool) -> Vec<(Range<usize>, bool)> {
    let mut references = Vec::new();
    let mut quote = None;
    let mut depth = 0_usize;
    let mut characters = selector.char_indices().peekable();
    while let Some((index, character)) = characters.next() {
        match (quote, character) {
            (_, '\\') => {
                characters.next();
            }
            (None, '"' | '\'') => quote = Some(character),
            (Some(open), _) if open == character => quote = None,
            (Some(_), _) => {}
            (None, '/') if characters.next_if(|&(_, next)| next == '*').is_some() => {
                let mut previous = ' ';
                for (_, next) in characters.by_ref() {
                    if previous == '*' && next == '/' {
                        break;
                    }
                    previous = next;
                }
            }
            (None, '(') => depth += 1,
            (None, ')') => depth = depth.saturating_sub(1),
            (None, '&') => references.push((index..index + 1, depth > 0)),
            (None, '#') if scss && selector[index..].starts_with("#{&}") => {
                references.push((index..index + 4, depth > 0));
                characters.nth(2);
            }
            (None, '#') if scss && selector[index..].starts_with("#{") => {
                let end = skip_interpolation(selector.as_bytes(), index, &mut Vec::new());
                while characters.next_if(|&(next, _)| next < end).is_some() {}
            }
            _ => {}
        }
    }
    references
}

/// Builds a rule from selector text that does not map to one place in the
/// source, such as a nested selector resolved against its parent.
fn nested_rule(path: &str, selector: &str, span: Span, conditions: &[String]) -> Rule {
    let mut input = ParserInput::new(selector);
    let mut classes = BTreeSet::new();
    let compound = read_selector_classes(&mut Parser::new(&mut input), true, &mut classes);
    Rule {
        source: CssRule {
            path: path.into(),
            selector: selector.into(),
            conditions: conditions.to_vec(),
            span,
        },
        compound: compound && classes.len() == 1,
        classes,
        declarations: Vec::new(),
    }
}

fn css_whitespace(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\n' | '\r' | '\x0c')
}

fn read_selector(input: &mut Parser<'_, '_>, sheet: &Sheet<'_>, conditions: &[String]) -> Rule {
    input.skip_whitespace();
    let start = input.position();
    let mut classes = BTreeSet::new();
    let compound = read_selector_classes(input, true, &mut classes);
    let text = sheet.text[start.byte_index()..input.position().byte_index()]
        .trim_end_matches(css_whitespace);
    let span = sheet
        .index
        .span(start.byte_index(), start.byte_index() + text.len());
    Rule {
        source: CssRule {
            path: sheet.path.into(),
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

/// Reads one item in a style rule's block. Returns `None` when the item is a
/// nested rule, leaving the input after its block, or `Some(None)` when the
/// item is not a declaration Query reports.
fn read_declaration(input: &mut Parser<'_, '_>, sheet: &Sheet<'_>) -> Option<Option<Declaration>> {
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
        let name_start = input.position().byte_index();
        let name = input.expect_ident()?.to_string();
        let written = &sheet.text[name_start..input.position().byte_index()];
        let name = if written.contains("#{") {
            written.to_string()
        } else {
            property_name(&name)
        };
        input.expect_colon()?;
        input.skip_whitespace();
        let value = input.position().byte_index();
        let mut value_tokens = Vec::new();
        let important = read_value_tokens(input, true, &mut value_tokens)?;
        let end = important.map_or_else(|| input.position().byte_index(), |end| end.byte_index());
        let text = sheet.text[value..end].trim();
        Ok((name, text, important.is_some(), value_tokens))
    });
    let end = input.position();
    if matches!(input.next(), Ok(Token::CurlyBracketBlock)) {
        return None;
    }
    Some(match result {
        Ok((property, value, important, value_tokens))
            if (!value.is_empty() || property.starts_with("--")) && property != "composes" =>
        {
            Some(Declaration {
                source: CssDeclaration {
                    property,
                    value: value.into(),
                    important,
                    span: sheet.index.span(start.byte_index(), end.byte_index()),
                },
                value_tokens,
            })
        }
        _ => None,
    })
}

/// Reads value tokens. With `strip_important`, it stops at a trailing
/// `!important` and returns the position before it.
fn read_value_tokens<'i>(
    input: &mut Parser<'i, '_>,
    strip_important: bool,
    tokens: &mut Vec<String>,
) -> Result<Option<SourcePosition>, ParseError<'i, ()>> {
    loop {
        let before = input.position();
        let Ok(token) = input.next().cloned() else {
            return Ok(None);
        };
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
            return Ok(Some(before));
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
}

fn value_tokens(value: &str) -> Vec<String> {
    let mut input = ParserInput::new(value);
    let mut tokens = Vec::new();
    let _ = read_value_tokens(&mut Parser::new(&mut input), true, &mut tokens);
    tokens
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
        let rules = parse_stylesheet("Styles.module.css", source, false, &mut Vec::new());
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
        let rules = parse_stylesheet("Styles.module.css", source, false, &mut Vec::new());
        assert_eq!(rules[0].source.selector, "\u{a0}.猫");
        assert_eq!(rules[0].source.span.start.column, 1);
        assert_eq!(rules[0].source.span.end.column, 4);
    }

    #[test]
    fn legacy_pseudo_elements_do_not_match_the_host_element() {
        let source = ".root:BEFORE, .root:After, .root:First-Line, .root:First-Letter, .root:hover { color: red }";
        let rules = parse_stylesheet("Styles.module.css", source, false, &mut Vec::new());
        assert_eq!(
            rules.iter().map(|rule| rule.compound).collect::<Vec<_>>(),
            [false, false, false, false, true]
        );
    }

    #[test]
    fn stylesheet_locations_count_utf16_columns_after_comments_and_newlines() {
        let source = "/* 🚀 */ .é { --x: { color: red }; }\n  .z { color: blue }";
        let rules = parse_stylesheet("Styles.module.css", source, false, &mut Vec::new());
        assert_eq!(rules[0].source.span.start.column, 10);
        assert_eq!(rules[0].source.span.end.column, 12);
        assert_eq!(rules[0].declarations[0].source.span.start.column, 15);
        assert_eq!(rules[1].source.span.start.line, 2);
        assert_eq!(rules[1].source.span.start.column, 3);
    }

    fn selectors(rules: &[Rule]) -> Vec<&str> {
        rules
            .iter()
            .map(|rule| rule.source.selector.as_str())
            .collect()
    }

    #[test]
    fn nested_rules_resolve_parent_references_and_descendants() {
        let source = "
.wrap, .card {
  color: red;
  [data-component='Button'] { color: blue !important; }
  &:hover, &--large { padding: 0; }
  .icon & { margin: 0; }
  > .child { gap: 0; }
  @media (width > 1px) {
    color: green;
    &.active { opacity: 1; }
  }
}
";
        let rules = parse_stylesheet("Styles.css", source, true, &mut Vec::new());
        assert_eq!(
            selectors(&rules),
            [
                ".wrap",
                ".card",
                ".wrap [data-component='Button']",
                ".card [data-component='Button']",
                ".wrap:hover",
                ".card:hover",
                ".wrap--large",
                ".card--large",
                ".icon .wrap",
                ".icon .card",
                ".wrap > .child",
                ".card > .child",
                ".wrap",
                ".card",
                ".wrap.active",
                ".card.active",
            ]
        );
        assert_eq!(rules[0].declarations.len(), 1);
        let button = &rules[2];
        assert_eq!(button.source.span.start.line, 4);
        assert_eq!(button.source.span.start.column, 3);
        assert_eq!(button.declarations[0].source.value, "blue");
        assert!(button.declarations[0].source.important);
        assert_eq!(rules[12].source.conditions, ["@media (width > 1px)"]);
        assert_eq!(rules[12].declarations[0].source.value, "green");
        assert_eq!(rules[14].source.conditions, ["@media (width > 1px)"]);
        assert_eq!(
            rules[14].classes,
            BTreeSet::from(["active".into(), "wrap".into()])
        );

        let modules = parse_stylesheet("Styles.module.css", source, false, &mut Vec::new());
        assert_eq!(selectors(&modules), [".wrap", ".card"]);
    }

    #[test]
    fn scss_keeps_comments_interpolation_and_variables_out_of_the_way() {
        let source = r#"@use "sass:math";
$gap: 4px; // top-level comment with 'quote
.icon-#{$name} { // a comment { with braces
  background: url(http://example.com/a.png);
  #{$side}-top: $gap; // trailing
  width: math.div($gap, 2) !important;
  @include truncate;
  @include breakpoint(md) { display: none; }
  font: { family: serif; }
  @if $dark { color: white; }
}
@mixin focus { &:focus { outline: none; } }
"#;
        let mut diagnostics = Vec::new();
        let rules = parse_stylesheet("styles.scss", source, true, &mut diagnostics);
        assert_eq!(selectors(&rules), [".icon-#{$name}", ".icon-#{$name}"]);
        let declarations: Vec<_> = rules[0]
            .declarations
            .iter()
            .map(|declaration| {
                (
                    declaration.source.property.as_str(),
                    declaration.source.value.as_str(),
                    declaration.source.important,
                )
            })
            .collect();
        assert_eq!(
            declarations,
            [
                ("background", "url(http://example.com/a.png)", false),
                ("#{$side}-top", "$gap", false),
                ("width", "math.div($gap, 2)", true),
            ]
        );
        assert_eq!(rules[1].source.conditions, ["@include breakpoint(md)"]);
        assert_eq!(rules[1].declarations[0].source.property, "display");
        assert_eq!(
            diagnostics,
            [
                "Stylesheet styles.scss:9: skipped nested property block (Sass nested properties are not supported)",
                "Stylesheet styles.scss:10: skipped @if block (Sass mixins and control flow are not expanded)",
                "Stylesheet styles.scss:12: skipped @mixin block (Sass mixins and control flow are not expanded)",
            ]
        );
    }

    #[test]
    fn scss_strings_inside_interpolation_do_not_start_comments() {
        let source = r##".a { content: "#{"http://example.test"}"; color: red; }"##;
        let rules = parse_stylesheet("styles.scss", source, true, &mut Vec::new());
        let declarations: Vec<_> = rules[0]
            .declarations
            .iter()
            .map(|declaration| {
                (
                    declaration.source.property.as_str(),
                    declaration.source.value.as_str(),
                )
            })
            .collect();
        assert_eq!(
            declarations,
            [
                ("content", r##""#{"http://example.test"}""##),
                ("color", "red"),
            ]
        );
    }

    #[test]
    fn each_parent_reference_expands_across_every_parent() {
        let source = ".a, .b { & + & { color: red; } }";
        let rules = parse_stylesheet("styles.scss", source, true, &mut Vec::new());
        assert_eq!(
            selectors(&rules),
            [".a", ".b", ".a + .a", ".a + .b", ".b + .a", ".b + .b"]
        );
    }

    #[test]
    fn parent_references_ignore_comments() {
        let source = ".parent { .child /* & */ .leaf { color: red; } }";
        let rules = parse_stylesheet("styles.scss", source, true, &mut Vec::new());
        assert_eq!(
            selectors(&rules),
            [".parent", ".parent .child /* & */ .leaf"]
        );
    }

    #[test]
    fn interpolated_property_names_keep_their_case() {
        let source = ".a { #{$Side}-color: red; COLOR: blue; }";
        let rules = parse_stylesheet("styles.scss", source, true, &mut Vec::new());
        let properties: Vec<_> = rules[0]
            .declarations
            .iter()
            .map(|declaration| declaration.source.property.as_str())
            .collect();
        assert_eq!(properties, ["#{$Side}-color", "color"]);
    }

    fn declarations(rule: &Rule) -> Vec<(&str, &str, bool)> {
        rule.declarations
            .iter()
            .map(|declaration| {
                (
                    declaration.source.property.as_str(),
                    declaration.source.value.as_str(),
                    declaration.source.important,
                )
            })
            .collect()
    }

    #[test]
    fn unquoted_urls_mask_interpolation() {
        let source = r##".a { background: url(#{map.get($icons, "close")}); color: red; }"##;
        let rules = parse_stylesheet("styles.scss", source, true, &mut Vec::new());
        assert_eq!(
            declarations(&rules[0]),
            [
                ("background", r##"url(#{map.get($icons, "close")})"##, false),
                ("color", "red", false),
            ]
        );
    }

    #[test]
    fn interpolation_ignores_braces_in_comments() {
        let source = ".icon-#{1 /* { */ + 1} { color: red; }";
        let rules = parse_stylesheet("styles.scss", source, true, &mut Vec::new());
        assert_eq!(selectors(&rules), [".icon-#{1 /* { */ + 1}"]);
        assert_eq!(declarations(&rules[0]), [("color", "red", false)]);
    }

    #[test]
    fn interpolated_parent_references_only_apply_in_scss_selectors() {
        let source = r##".parent { [data-token="#{&}"] { color: red; } }"##;
        let css = parse_stylesheet("styles.css", source, true, &mut Vec::new());
        assert_eq!(
            selectors(&css),
            [".parent", r##".parent [data-token="#{&}"]"##]
        );
        let source = ".parent { #{&}-child { color: red; } }";
        let scss = parse_stylesheet("styles.scss", source, true, &mut Vec::new());
        assert_eq!(selectors(&scss), [".parent", ".parent-child"]);
    }

    #[test]
    fn parent_references_in_functional_selectors_keep_the_parent_list() {
        let source = ".a, .b { :not(&) { color: red; } }";
        let rules = parse_stylesheet("styles.css", source, true, &mut Vec::new());
        assert_eq!(selectors(&rules), [".a", ".b", ":not(:is(.a, .b))"]);
        let source = ".a { :not(&) { color: red; } }";
        let rules = parse_stylesheet("styles.css", source, true, &mut Vec::new());
        assert_eq!(selectors(&rules), [".a", ":not(.a)"]);
    }

    #[test]
    fn empty_custom_properties_are_kept() {
        let source = ".a { --gap: !important; --space:; color: !important; }";
        let rules = parse_stylesheet("styles.css", source, true, &mut Vec::new());
        assert_eq!(
            declarations(&rules[0]),
            [("--gap", "", true), ("--space", "", false)]
        );
    }

    #[test]
    fn nested_properties_allow_whitespace_before_the_colon() {
        let mut diagnostics = Vec::new();
        let source = ".a { font : { family: serif; } }";
        let rules = parse_stylesheet("styles.scss", source, true, &mut diagnostics);
        assert_eq!(selectors(&rules), [".a"]);
        assert_eq!(diagnostics.len(), 1);
    }

    #[test]
    fn parent_suffixes_apply_to_each_parent_in_functional_selectors() {
        let source = ".a, .b { :not(&--disabled) { color: red; } }";
        let rules = parse_stylesheet("styles.scss", source, true, &mut Vec::new());
        assert_eq!(
            selectors(&rules),
            [".a", ".b", ":not(:is(.a--disabled, .b--disabled))"]
        );
    }

    #[test]
    fn css_nesting_keeps_complex_parents_grouped() {
        let source = ".a .b { .c & { color: red; } &:hover { color: blue; } }";
        let css = parse_stylesheet("styles.css", source, true, &mut Vec::new());
        assert_eq!(selectors(&css), [".a .b", ".c :is(.a .b)", ".a .b:hover"]);
        let scss = parse_stylesheet("styles.scss", source, true, &mut Vec::new());
        assert_eq!(selectors(&scss), [".a .b", ".c .a .b", ".a .b:hover"]);
    }

    #[test]
    fn parent_references_inside_interpolation_expressions_are_kept() {
        let source = r##".parent { #{if(&, ".child", ".other")} { color: red; } }"##;
        let rules = parse_stylesheet("styles.scss", source, true, &mut Vec::new());
        assert_eq!(
            selectors(&rules),
            [".parent", r##".parent #{if(&, ".child", ".other")}"##]
        );
    }

    #[test]
    fn keyframe_steps_are_rules_inside_their_at_rule() {
        let source = "
@media (prefers-reduced-motion: no-preference) {
  @-webkit-keyframes pulse {
    /* start */ from, to { opacity: 1; }
    50% { opacity: var(--pulse-opacity, 0.5) !important; }
  }
}
.a { @keyframes spin { 100% { transform: rotate(1turn); } } color: red; }
";
        let rules = parse_stylesheet("styles.css", source, true, &mut Vec::new());
        assert_eq!(selectors(&rules), ["from", "to", "50%", ".a", "100%"]);
        assert_eq!(
            rules[0].source.conditions,
            [
                "@media (prefers-reduced-motion: no-preference)",
                "@-webkit-keyframes pulse"
            ]
        );
        assert_eq!(rules[1].source.span.start.line, 4);
        assert_eq!(rules[1].source.span.start.column, 23);
        assert_eq!(declarations(&rules[1]), [("opacity", "1", false)]);
        assert_eq!(
            declarations(&rules[2]),
            [("opacity", "var(--pulse-opacity, 0.5)", true)]
        );
        assert!(rules[2].classes.is_empty() && !rules[2].compound);
        assert_eq!(declarations(&rules[3]), [("color", "red", false)]);
        assert_eq!(rules[4].source.conditions, ["@keyframes spin"]);

        let modules = parse_stylesheet("styles.module.css", source, false, &mut Vec::new());
        assert_eq!(selectors(&modules), [".a"]);
    }

    #[test]
    fn scss_keyframe_steps_keep_interpolation_and_skip_comments() {
        let source = "
.spinner {
  @keyframes #{$name} { // steps
    #{$start}% { opacity: $low; }
    to { opacity: 1; }
  }
}
";
        let rules = parse_stylesheet("styles.scss", source, true, &mut Vec::new());
        assert_eq!(selectors(&rules), [".spinner", "#{$start}%", "to"]);
        assert_eq!(rules[1].source.conditions, ["@keyframes #{$name}"]);
        assert_eq!(declarations(&rules[1]), [("opacity", "$low", false)]);
    }

    #[test]
    fn scss_keyframe_steps_read_content_blocks_and_skip_control_flow() {
        let source = "@keyframes fade {
  @if $enabled { from { opacity: 0; } }
  @media print { to { opacity: 1; } }
  from {
    opacity: 1;
    @include tokens { --opacity: 0; }
  }
}
";
        let mut diagnostics = Vec::new();
        let rules = parse_stylesheet("styles.scss", source, true, &mut diagnostics);
        assert_eq!(selectors(&rules), ["from", "from"]);
        assert_eq!(declarations(&rules[0]), [("opacity", "1", false)]);
        assert_eq!(
            rules[1].source.conditions,
            ["@keyframes fade", "@include tokens"]
        );
        assert_eq!(declarations(&rules[1]), [("--opacity", "0", false)]);
        assert_eq!(rules[1].source.span.start.line, 4);
        assert_eq!(
            diagnostics,
            [
                "Stylesheet styles.scss:2: skipped @if block (Sass mixins and control flow are not expanded)"
            ]
        );
    }
}
