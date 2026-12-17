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

pub(crate) fn visit_jsx<'a>(expression: &Expression<'a>, visit: &mut impl FnMut(&Expression<'a>)) {
    let expression = expression.get_inner_expression();
    match expression {
        Expression::JSXElement(_) | Expression::JSXFragment(_) => visit(expression),
        Expression::ConditionalExpression(node) => {
            visit_jsx(&node.consequent, visit);
            visit_jsx(&node.alternate, visit);
        }
        Expression::LogicalExpression(node) => {
            if !node.operator.is_and() {
                visit_jsx(&node.left, visit);
            }
            visit_jsx(&node.right, visit);
        }
        Expression::SequenceExpression(node) => {
            if let Some(last) = node.expressions.last() {
                visit_jsx(last, visit);
            }
        }
        Expression::ArrayExpression(node) => {
            for item in &node.elements {
                if let Some(expression) = item.as_expression() {
                    visit_jsx(expression, visit);
                }
            }
        }
        _ => {}
    }
}

pub(crate) fn append_trees(expression: &Expression<'_>, source: &str, nodes: &mut Vec<RenderNode>) {
    visit_jsx(expression, &mut |jsx| match jsx {
        Expression::JSXElement(node) => nodes.push(element(node, source)),
        Expression::JSXFragment(node) => nodes.push(fragment(node, source)),
        _ => {}
    });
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
    let mut children = Vec::new();
    for node in nodes {
        match node {
            JSXChild::Element(node) => children.push(element(node, source)),
            JSXChild::Fragment(node) => children.push(fragment(node, source)),
            JSXChild::Text(node) => children.push(RenderNode::Text {
                value: node.value.to_string(),
            }),
            JSXChild::ExpressionContainer(node) => {
                let Some(expression) = node.expression.as_expression() else {
                    continue;
                };
                let before = children.len();
                append_trees(expression, source, &mut children);
                if children.len() == before {
                    children.push(RenderNode::Expression {
                        value: text(source, expression),
                    });
                }
            }
            JSXChild::Spread(node) => children.push(RenderNode::Expression {
                value: text(source, node.as_ref()),
            }),
        }
    }
    children
}
