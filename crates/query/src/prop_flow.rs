use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::Serialize;

use crate::{
    ComponentId, ComponentImpact, ImpactEvidence, Project, Span, exports::ValueOrigin,
    insights::UsageGraph,
};

#[derive(Clone, Debug)]
pub(crate) enum PropAttribute {
    Named(String, PropValue),
    Spread(BTreeSet<String>),
    UnknownSpread,
}

#[derive(Clone, Debug)]
pub(crate) enum PropValue {
    String(String),
    NonString,
    Forward(String),
    Unknown,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PropTraceStep {
    pub path: String,
    pub binding: String,
    pub span: Span,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prop: Option<String>,
    pub kind: PropTraceKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_prop: Option<String>,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PropTraceKind {
    Literal,
    Forward,
    Spread,
    Omitted,
    Unknown,
    Render,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Outcome {
    Match,
    Possible,
    Excluded,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Demand<'a> {
    Input { prop: &'a str, missing: Outcome },
    Resolved(Outcome),
}

fn transfer<'a>(
    demand: Demand<'a>,
    attributes: &'a [PropAttribute],
    value: &str,
) -> (Demand<'a>, PropTraceKind) {
    let Demand::Input { prop, missing } = demand else {
        return (demand, PropTraceKind::Render);
    };
    let mut result = Demand::Resolved(missing);
    let mut kind = PropTraceKind::Omitted;
    for attribute in attributes {
        (result, kind) = match attribute {
            PropAttribute::Named(name, attribute) if name == prop => match attribute {
                PropValue::String(text) if text == value => {
                    (Demand::Resolved(Outcome::Match), PropTraceKind::Literal)
                }
                PropValue::String(_) | PropValue::NonString => {
                    (Demand::Resolved(Outcome::Excluded), PropTraceKind::Literal)
                }
                PropValue::Forward(input) => (
                    Demand::Input {
                        prop: input,
                        missing: Outcome::Excluded,
                    },
                    PropTraceKind::Forward,
                ),
                PropValue::Unknown => (Demand::Resolved(Outcome::Possible), PropTraceKind::Unknown),
            },
            PropAttribute::Spread(excluded) if !excluded.contains(prop) => {
                let fallback = match result {
                    Demand::Resolved(outcome) => outcome,
                    Demand::Input {
                        prop: input,
                        missing,
                    } if input == prop => missing,
                    Demand::Input { .. } => Outcome::Possible,
                };
                (
                    Demand::Input {
                        prop,
                        missing: fallback,
                    },
                    PropTraceKind::Spread,
                )
            }
            PropAttribute::UnknownSpread => {
                (Demand::Resolved(Outcome::Possible), PropTraceKind::Unknown)
            }
            _ => continue,
        };
    }
    (result, kind)
}

struct Hop {
    step: PropTraceStep,
    next: Option<usize>,
}

pub(crate) fn impact_rows(
    project: &Project,
    graph: &UsageGraph,
    targets: &BTreeSet<ValueOrigin>,
    prop: &str,
    value: &str,
) -> Vec<ComponentImpact> {
    let mut pending = VecDeque::new();
    let mut seen = BTreeSet::new();
    let mut best = BTreeMap::new();
    let mut hops: Vec<Hop> = Vec::new();
    for target in targets {
        let demand = Demand::Input {
            prop,
            missing: Outcome::Excluded,
        };
        pending.push_back((target.clone(), demand, 0, None));
    }
    while let Some((target, demand, degree, trace)) = pending.pop_front() {
        if let Demand::Resolved(outcome) = demand {
            let score = (outcome, degree);
            let candidate = best.entry(target.clone()).or_insert((score, trace));
            if score < candidate.0 {
                *candidate = (score, trace);
            }
        }
        let Some(usage) = graph.get(&target) else {
            continue;
        };
        for ((path, binding), sites) in &usage.consumers {
            let caller = ValueOrigin::Module(path.clone(), binding.clone());
            if targets.contains(&caller) {
                continue;
            }
            for site in &sites.uses {
                let (next, kind) = transfer(demand, &site.attributes, value);
                if next == Demand::Resolved(Outcome::Excluded)
                    || !seen.insert((caller.clone(), next))
                {
                    continue;
                }
                let step = PropTraceStep {
                    path: path.clone(),
                    binding: binding.clone(),
                    span: site.span,
                    prop: match demand {
                        Demand::Input { prop, .. } => Some(prop.into()),
                        Demand::Resolved(_) => None,
                    },
                    kind,
                    input_prop: match next {
                        Demand::Input { prop, .. } => Some(prop.into()),
                        Demand::Resolved(_) => None,
                    },
                };
                pending.push_back((caller.clone(), next, degree + 1, Some(hops.len())));
                hops.push(Hop { step, next: trace });
            }
        }
    }
    let mut rows = Vec::new();
    for (target, ((outcome, degree), mut trace)) in best {
        let ValueOrigin::Module(path, binding) = target else {
            continue;
        };
        let mut prop_trace = Vec::with_capacity(degree);
        while let Some(index) = trace {
            let hop = &hops[index];
            prop_trace.push(hop.step.clone());
            trace = hop.next;
        }
        let module_id = project.module_id(&path);
        rows.push(ComponentImpact {
            id: ComponentId::new(module_id, &binding),
            module_id,
            span: prop_trace[0].span,
            path,
            binding,
            degree,
            evidence: if outcome == Outcome::Match {
                ImpactEvidence::PropValueMatch
            } else {
                ImpactEvidence::PossiblePropValue
            },
            prop_trace: Some(prop_trace),
        });
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_omitted_spread_key_uses_the_preceding_attribute() {
        let attributes = [
            PropAttribute::Named("variant".into(), PropValue::String("danger".into())),
            PropAttribute::Spread(BTreeSet::new()),
        ];
        let (demand, kind) = transfer(
            Demand::Input {
                prop: "variant",
                missing: Outcome::Excluded,
            },
            &attributes,
            "danger",
        );
        assert!(matches!(kind, PropTraceKind::Spread));
        assert!(matches!(
            transfer(demand, &[], "danger"),
            (Demand::Resolved(Outcome::Match), PropTraceKind::Omitted),
        ));
        let explicit = [PropAttribute::Named("variant".into(), PropValue::NonString)];
        assert!(matches!(
            transfer(demand, &explicit, "danger"),
            (Demand::Resolved(Outcome::Excluded), PropTraceKind::Literal),
        ));
    }
}
