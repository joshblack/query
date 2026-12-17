use anyhow::{Result, ensure};
use serde_json::Value;

pub struct Filter(Vec<Term>);

struct Term {
    column: Option<String>,
    value: String,
}

impl Filter {
    pub fn parse(input: &str) -> Result<Self> {
        let mut terms = Vec::new();
        let mut text = String::new();
        let mut separator = None;
        let mut quoted = false;
        let mut chars = input.chars().peekable();
        while let Some(ch) = chars.next() {
            match ch {
                '"' => quoted = !quoted,
                '\\' if quoted && matches!(chars.peek(), Some('"' | '\\')) => {
                    if let Some(escaped) = chars.next() {
                        text.push(escaped);
                    }
                }
                ':' if !quoted && separator.is_none() && is_column(&text) => {
                    separator = Some(text.len());
                    text.push(':');
                }
                ch if !quoted && ch.is_whitespace() => {
                    push_term(&mut terms, &text, separator.take())?;
                    text.clear();
                }
                ch => text.push(ch),
            }
        }
        ensure!(!quoted, "Close the quote in the filter.");
        push_term(&mut terms, &text, separator)?;
        Ok(Self(terms))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn matches(&self, row: &Value) -> bool {
        self.0.iter().all(|term| {
            let Some(fields) = row.as_object() else {
                return false;
            };
            fields.iter().any(|(key, value)| {
                if key == "spanPath" {
                    return false;
                }
                let selected = term
                    .column
                    .as_deref()
                    .is_none_or(|column| match key.as_str() {
                        "modulePath" => matches!(column, "module" | "modulepath" | "path"),
                        "path" => matches!(column, "module" | "path"),
                        _ => normalize_column(key) == column,
                    });
                selected && matches_value(value, &term.value)
            })
        })
    }
}

fn is_column(text: &str) -> bool {
    text.starts_with(|ch: char| ch.is_ascii_alphabetic())
        && text
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_'))
}

fn normalize_column(column: &str) -> String {
    column
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|ch| ch.to_ascii_lowercase())
        .collect()
}

fn push_term(terms: &mut Vec<Term>, text: &str, separator: Option<usize>) -> Result<()> {
    if let Some(index) = separator {
        let value = &text[index + 1..];
        ensure!(
            !value.is_empty(),
            "Enter a value after {}:.",
            &text[..index]
        );
        terms.push(Term {
            column: Some(normalize_column(&text[..index])),
            value: value.to_lowercase(),
        });
    } else if !text.is_empty() {
        terms.push(Term {
            column: None,
            value: text.to_lowercase(),
        });
    }
    Ok(())
}

fn matches_value(value: &Value, term: &str) -> bool {
    match value {
        Value::Null => false,
        Value::String(value) => value.to_lowercase().contains(term),
        value => value.to_string().to_lowercase().contains(term),
    }
}
