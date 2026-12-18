use std::{error::Error, fmt};

use anyhow::Result;
use oxc_allocator::Allocator;
use oxc_ast::ast::{ImportDeclarationSpecifier, ImportOrExportKind, Program};
use oxc_parser::Parser;
use oxc_span::SourceType;
use serde::Serialize;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Span {
    pub start: Position,
    pub end: Position,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

#[derive(Debug)]
pub(crate) struct InvalidModule {
    pub(crate) path: String,
    pub(crate) diagnostic: String,
}

impl fmt::Display for InvalidModule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Invalid module {}: {}", self.path, self.diagnostic)
    }
}

impl Error for InvalidModule {}

pub(crate) fn parse<'a>(
    allocator: &'a Allocator,
    source: &'a str,
    path: &str,
) -> Result<Program<'a>> {
    let source_type = SourceType::from_path(path).map_err(|error| anyhow::anyhow!("{error}"))?;
    let parsed = Parser::new(allocator, source, source_type).parse();
    if let Some(error) = parsed.diagnostics.first() {
        return Err(InvalidModule {
            path: path.into(),
            diagnostic: error.to_string(),
        }
        .into());
    }
    Ok(parsed.program)
}

pub(crate) fn import_binding<'a>(
    specifier: &'a ImportDeclarationSpecifier<'_>,
) -> (&'a str, &'a str, ImportOrExportKind) {
    match specifier {
        ImportDeclarationSpecifier::ImportSpecifier(node) => (
            node.local.name.as_str(),
            node.imported.name().as_str(),
            node.import_kind,
        ),
        ImportDeclarationSpecifier::ImportDefaultSpecifier(node) => (
            node.local.name.as_str(),
            "default",
            ImportOrExportKind::Value,
        ),
        ImportDeclarationSpecifier::ImportNamespaceSpecifier(node) => {
            (node.local.name.as_str(), "*", ImportOrExportKind::Value)
        }
    }
}

pub(crate) fn is_type(first: ImportOrExportKind, second: ImportOrExportKind) -> bool {
    first == ImportOrExportKind::Type || second == ImportOrExportKind::Type
}

pub(crate) fn span_at(source: &str, span: oxc_span::Span) -> Span {
    let position = |offset: u32| {
        let prefix = &source[..offset as usize];
        let (lines, last) = prefix.rsplit_once('\n').unwrap_or(("", prefix));
        Position {
            line: if last.len() == prefix.len() {
                1
            } else {
                lines.bytes().filter(|byte| *byte == b'\n').count() + 2
            },
            column: last.encode_utf16().count() + 1,
        }
    };
    Span {
        start: position(span.start),
        end: position(span.end),
    }
}

pub(crate) struct SourceIndex {
    lines: Vec<(usize, usize)>,
    utf16_adjustments: Vec<(usize, usize)>,
}

impl SourceIndex {
    pub(crate) fn new(source: &str) -> Self {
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

    pub(crate) fn span(&self, start: usize, end: usize) -> Span {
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
    fn indexed_spans_match_module_spans_at_utf16_boundaries() {
        let source = "/* \u{1f34e} */ export const a = 1;\r\n// \u{e9}\n";
        let positions = SourceIndex::new(source);
        for offset in source
            .char_indices()
            .map(|(offset, _)| offset)
            .chain([source.len()])
        {
            let expected = span_at(source, oxc_span::Span::new(offset as u32, offset as u32));
            let actual = positions.span(offset, offset);
            assert_eq!(
                (actual.start.line, actual.start.column),
                (expected.start.line, expected.start.column)
            );
        }
    }
}
