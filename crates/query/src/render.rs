use oxc_ast::ast::*;
use oxc_span::GetSpan;
use serde::Serialize;

use crate::Span;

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

#[derive(Clone, Debug, Serialize)]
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

#[derive(Clone, Debug, Serialize)]
#[serde(untagged)]
pub enum RenderAttributeValue {
    Boolean(bool),
    String(String),
    Expression {
        expression: String,
        /// The value of a string, number, or boolean literal expression.
        #[serde(skip_serializing_if = "Option::is_none")]
        literal: Option<AttributeLiteral>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "lowercase")]
pub enum AttributeLiteral {
    String(String),
    #[serde(serialize_with = "serialize_number")]
    Number(f64),
    Boolean(bool),
}

/// A JSX attribute at a render site, with its source location.
#[derive(Clone, Debug, Serialize)]
pub struct SiteAttribute {
    #[serde(flatten)]
    pub attribute: RenderAttribute,
    pub span: Span,
}

// Writes integral values without a fraction, as JavaScript does.
fn serialize_number<S: serde::Serializer>(value: &f64, serializer: S) -> Result<S::Ok, S::Error> {
    const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;
    if value.fract() == 0.0 && value.abs() <= MAX_SAFE_INTEGER {
        serializer.serialize_i64(*value as i64)
    } else {
        serializer.serialize_f64(*value)
    }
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
            .map(|attribute| render_attribute(attribute, source))
            .collect(),
        children: children(&node.children, source),
    }
}

pub(crate) fn render_attribute(attribute: &JSXAttributeItem<'_>, source: &str) -> RenderAttribute {
    match attribute {
        JSXAttributeItem::Attribute(attribute) => {
            let value = match &attribute.value {
                None => RenderAttributeValue::Boolean(true),
                Some(JSXAttributeValue::StringLiteral(value)) => {
                    RenderAttributeValue::String(value.value.as_str().unwrap_or_default().into())
                }
                Some(JSXAttributeValue::ExpressionContainer(container)) => {
                    RenderAttributeValue::Expression {
                        expression: text(source, &container.expression),
                        literal: container.expression.as_expression().and_then(literal),
                    }
                }
                Some(value) => RenderAttributeValue::Expression {
                    expression: text(source, value),
                    literal: None,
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
    }
}

fn literal(expression: &Expression<'_>) -> Option<AttributeLiteral> {
    match expression.get_inner_expression() {
        Expression::StringLiteral(literal) => literal
            .value
            .as_str()
            .map(|value| AttributeLiteral::String(value.into())),
        Expression::NumericLiteral(literal) => number(literal.value),
        Expression::BooleanLiteral(literal) => Some(AttributeLiteral::Boolean(literal.value)),
        Expression::TemplateLiteral(template) if template.expressions.is_empty() => template
            .quasis
            .first()
            .and_then(|quasi| quasi.value.cooked.as_ref()?.as_str())
            .map(|value| AttributeLiteral::String(value.into())),
        Expression::UnaryExpression(unary) if unary.operator == UnaryOperator::UnaryNegation => {
            match unary.argument.get_inner_expression() {
                Expression::NumericLiteral(literal) => number(-literal.value),
                _ => None,
            }
        }
        _ => None,
    }
}

// JSON has no representation for non-finite numbers such as `1e309`.
fn number(value: f64) -> Option<AttributeLiteral> {
    value.is_finite().then_some(AttributeLiteral::Number(value))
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
