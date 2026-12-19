use std::io::{self, Write};

use query::{RenderAttribute, RenderAttributeValue, RenderNode};

pub(super) fn write(out: &mut impl Write, roots: &[RenderNode]) -> io::Result<()> {
    if roots.is_empty() {
        return writeln!(out, "(no JSX trees)");
    }
    for (index, root) in roots.iter().enumerate() {
        if index != 0 {
            writeln!(out)?;
        }
        write_node(out, root, &mut String::new(), None)?;
    }
    Ok(())
}

fn write_node(
    out: &mut impl Write,
    node: &RenderNode,
    indent: &mut String,
    last: Option<bool>,
) -> io::Result<()> {
    let depth = indent.len();
    if let Some(last) = last {
        write!(out, "{indent}{}", if last { "└── " } else { "├── " })?;
        indent.push_str(if last { "    " } else { "│   " });
    }
    let children = match node {
        RenderNode::Element {
            tag,
            attributes,
            children,
        } => {
            write!(out, "<{tag}")?;
            for attribute in attributes {
                match attribute {
                    RenderAttribute::Named {
                        name,
                        value: RenderAttributeValue::Boolean(true),
                    } => write!(out, " {name}")?,
                    RenderAttribute::Named { name, value } => match value {
                        RenderAttributeValue::Boolean(value) => write!(out, " {name}={{{value}}}")?,
                        RenderAttributeValue::String(value) => write!(out, " {name}={value:?}")?,
                        RenderAttributeValue::Expression { expression, .. } => {
                            write!(out, " {name}={{{}}}", single_line(expression))?;
                        }
                    },
                    RenderAttribute::Spread { spread } => {
                        write!(out, " {{...{}}}", single_line(spread))?;
                    }
                }
            }
            writeln!(out, ">")?;
            children.as_slice()
        }
        RenderNode::Fragment { children } => {
            writeln!(out, "<>")?;
            children.as_slice()
        }
        RenderNode::Text { value } => {
            let text = value.split_whitespace().collect::<Vec<_>>().join(" ");
            writeln!(out, "{text:?}")?;
            &[]
        }
        RenderNode::Expression { value } => {
            writeln!(out, "{{{}}}", single_line(value))?;
            &[]
        }
    };
    let mut children = children
        .iter()
        .filter(|child| !matches!(child, RenderNode::Text { value } if value.trim().is_empty()))
        .peekable();
    while let Some(child) = children.next() {
        write_node(out, child, indent, Some(children.peek().is_none()))?;
    }
    indent.truncate(depth);
    Ok(())
}

fn single_line(text: &str) -> String {
    let mut line = String::new();
    for ch in text.chars() {
        if ch.is_control() {
            line.extend(ch.escape_debug());
        } else {
            line.push(ch);
        }
    }
    line
}
