use oxc_ast::ast::*;
use oxc_span::GetSpan;
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum RenderNode {
    Element {
        tag: String,
        attributes: Vec<RenderAttribute>,
        children: Vec<RenderNode>,
    },
    Fragment {
        children: Vec<RenderNode>,
    },
    Text {
        value: String,
    },
    Expression {
        value: String,
    },
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum RenderAttribute {
    Named {
        name: String,
        value: RenderAttributeValue,
    },
    Spread {
        spread: String,
    },
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum RenderAttributeValue {
    Boolean(bool),
    String(String),
    Expression { expression: String },
}

pub(crate) fn render_tree(expression: &Expression<'_>, source: &str) -> Option<RenderNode> {
    match expression {
        Expression::JSXElement(node) => Some(element(node, source)),
        Expression::JSXFragment(node) => Some(fragment(node, source)),
        _ => None,
    }
}

fn text(source: &str, node: &impl GetSpan) -> String {
    let span = node.span();
    source[span.start as usize..span.end as usize].to_owned()
}

fn element(node: &JSXElement<'_>, source: &str) -> RenderNode {
    let opening = &node.opening_element;
    RenderNode::Element {
        tag: text(source, &opening.name),
        attributes: opening
            .attributes
            .iter()
            .map(|attribute| match attribute {
                JSXAttributeItem::Attribute(attribute) => {
                    let value = match &attribute.value {
                        None => RenderAttributeValue::Boolean(true),
                        Some(JSXAttributeValue::StringLiteral(value)) => {
                            RenderAttributeValue::String(
                                value.value.as_str().unwrap_or_default().into(),
                            )
                        }
                        Some(value) => RenderAttributeValue::Expression {
                            expression: match value {
                                JSXAttributeValue::ExpressionContainer(container) => {
                                    text(source, &container.expression)
                                }
                                _ => text(source, value),
                            },
                        },
                    };
                    RenderAttribute::Named {
                        name: text(source, &attribute.name),
                        value,
                    }
                }
                JSXAttributeItem::SpreadAttribute(attribute) => RenderAttribute::Spread {
                    spread: text(source, &attribute.argument),
                },
            })
            .collect(),
        children: children(&node.children, source),
    }
}

fn fragment(node: &JSXFragment<'_>, source: &str) -> RenderNode {
    RenderNode::Fragment {
        children: children(&node.children, source),
    }
}

fn children(nodes: &[JSXChild<'_>], source: &str) -> Vec<RenderNode> {
    nodes
        .iter()
        .filter_map(|node| match node {
            JSXChild::Element(node) => Some(element(node, source)),
            JSXChild::Fragment(node) => Some(fragment(node, source)),
            JSXChild::Text(node) => Some(RenderNode::Text {
                value: node.value.to_string(),
            }),
            JSXChild::ExpressionContainer(node) => {
                if matches!(node.expression, JSXExpression::EmptyExpression(_)) {
                    return None;
                }
                Some(RenderNode::Expression {
                    value: text(source, &node.expression),
                })
            }
            JSXChild::Spread(node) => Some(RenderNode::Expression {
                value: text(source, node.as_ref()),
            }),
        })
        .collect()
}
