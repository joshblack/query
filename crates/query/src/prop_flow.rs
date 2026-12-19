use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::Serialize;

use crate::{
    ComponentId, ComponentImpact, ImpactEvidence, Project, Span, exports::ValueOrigin,
    insights::UsageGraph,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PropAttribute {
    Named(String, PropValue),
    Spread(BTreeSet<String>),
    UnknownSpread,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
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

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Demand<'a> {
    // The first input prop that is present decides the value.
    inputs: Vec<&'a str>,
    fallback: Outcome,
}

#[derive(Clone, Copy)]
struct Step<'a> {
    prop: Option<&'a str>,
    input_prop: Option<&'a str>,
    kind: PropTraceKind,
    next_choice: usize,
}

struct Transfer<'a> {
    demand: Demand<'a>,
    // One trace step per input, followed by the step for the fallback.
    steps: Vec<Step<'a>>,
}

impl<'a> Transfer<'a> {
    fn add_input(&mut self, prop: &'a str, step: Step<'a>) {
        if !self.demand.inputs.contains(&prop) {
            self.demand.inputs.push(prop);
            self.steps.push(step);
        }
    }

    fn finish(mut self, fallback: Outcome, step: Step<'a>) -> Self {
        self.demand.fallback = fallback;
        self.steps.push(step);
        self
    }
}

fn transfer<'a>(demand: &Demand<'a>, attributes: &'a [PropAttribute], value: &str) -> Transfer<'a> {
    let mut result = Transfer {
        demand: Demand {
            inputs: Vec::new(),
            fallback: demand.fallback,
        },
        steps: Vec::new(),
    };
    for (next_choice, &prop) in demand.inputs.iter().enumerate() {
        let step = |kind, input_prop| Step {
            prop: Some(prop),
            input_prop,
            kind,
            next_choice,
        };
        // A spread only overrides preceding attributes when it has this key.
        for attribute in attributes.iter().rev() {
            match attribute {
                PropAttribute::Named(name, attribute) if name == prop => {
                    let (outcome, kind) = match attribute {
                        PropValue::String(text) if text == value => {
                            (Outcome::Match, PropTraceKind::Literal)
                        }
                        PropValue::String(_) | PropValue::NonString => {
                            (Outcome::Excluded, PropTraceKind::Literal)
                        }
                        PropValue::Forward(input) => {
                            result.add_input(input, step(PropTraceKind::Forward, Some(input)));
                            // A named attribute is present even if its input is undefined.
                            (Outcome::Excluded, PropTraceKind::Omitted)
                        }
                        PropValue::Unknown => (Outcome::Possible, PropTraceKind::Unknown),
                    };
                    return result.finish(outcome, step(kind, None));
                }
                PropAttribute::Spread(excluded) if !excluded.contains(prop) => {
                    result.add_input(prop, step(PropTraceKind::Spread, Some(prop)));
                }
                PropAttribute::UnknownSpread => {
                    return result.finish(Outcome::Possible, step(PropTraceKind::Unknown, None));
                }
                _ => {}
            }
        }
    }
    let prop = demand.inputs.first().copied();
    result.finish(
        demand.fallback,
        Step {
            prop,
            input_prop: None,
            kind: if prop.is_some() {
                PropTraceKind::Omitted
            } else {
                PropTraceKind::Render
            },
            next_choice: demand.inputs.len(),
        },
    )
}

struct Hop<'a> {
    path: &'a str,
    binding: &'a str,
    span: Span,
    steps: Vec<Step<'a>>,
    next: Option<usize>,
    outside: bool,
}

pub(crate) fn impact_rows(
    project: &Project,
    graph: &UsageGraph,
    targets: &BTreeSet<ValueOrigin>,
    member: Option<&str>,
    prop: &str,
    value: &str,
) -> Vec<ComponentImpact> {
    let mut pending = VecDeque::new();
    let mut seen = BTreeSet::new();
    let mut best = BTreeMap::new();
    let mut hops = Vec::<Hop<'_>>::new();
    for target in targets {
        let demand = Demand {
            inputs: vec![prop],
            fallback: Outcome::Excluded,
        };
        pending.push_back((target.clone(), demand, 0, None));
    }
    while let Some((target, demand, degree, trace)) = pending.pop_front() {
        // An unresolved input may still be absent and fall back to a matching value.
        let outcome = if demand.inputs.is_empty() {
            demand.fallback
        } else {
            demand.fallback.max(Outcome::Possible)
        };
        if trace.is_some() && outcome != Outcome::Excluded {
            let outside = trace.is_some_and(|index: usize| hops[index].outside);
            let score = (outcome, degree, outside);
            let candidate = (score, trace, demand.inputs.len());
            let entry = best.entry(target.clone()).or_insert(candidate);
            if score < entry.0 {
                *entry = candidate;
            }
        }
        // Outside sites are direct only, even when the owner shares a name
        // with a component.
        if trace.is_some_and(|index| hops[index].outside) {
            continue;
        }
        let Some(usage) = graph.get(&target) else {
            continue;
        };
        // Props on `<ActionList.Item>` belong to the member, not `ActionList`.
        let member = if targets.contains(&target) {
            member
        } else {
            None
        };
        for ((path, binding), sites) in &usage.consumers {
            let caller = ValueOrigin::Module(path.clone(), binding.clone());
            if targets.contains(&caller) {
                continue;
            }
            // Outside sites are direct only, so they are not followed past a target.
            let direct = targets.contains(&target);
            for site in sites
                .uses
                .iter()
                .filter(|site| site.member() == member && (direct || !site.outside))
            {
                let Transfer {
                    demand: next,
                    steps,
                } = transfer(&demand, &site.attributes, value);
                if (next.inputs.is_empty() && next.fallback == Outcome::Excluded)
                    || !seen.insert((caller.clone(), next.clone(), site.outside))
                {
                    continue;
                }
                pending.push_back((caller.clone(), next, degree + 1, Some(hops.len())));
                hops.push(Hop {
                    path,
                    binding,
                    span: site.span(),
                    steps,
                    next: trace,
                    outside: site.outside,
                });
            }
        }
    }
    let mut rows = Vec::new();
    for (target, ((outcome, degree, outside), mut trace, mut choice)) in best {
        let ValueOrigin::Module(path, binding) = target else {
            continue;
        };
        let mut prop_trace = Vec::with_capacity(degree);
        while let Some(index) = trace {
            let hop = &hops[index];
            let step = hop.steps[choice];
            prop_trace.push(PropTraceStep {
                path: hop.path.into(),
                binding: hop.binding.into(),
                span: hop.span,
                prop: step.prop.map(String::from),
                kind: step.kind,
                input_prop: step.input_prop.map(String::from),
            });
            choice = step.next_choice;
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
            evidence: match (outside, outcome == Outcome::Match) {
                (true, true) => ImpactEvidence::OutsideComponent,
                (true, false) => ImpactEvidence::PossibleOutsideComponent,
                (false, true) => ImpactEvidence::PropValueMatch,
                (false, false) => ImpactEvidence::PossiblePropValue,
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
        let result = transfer(
            &Demand {
                inputs: vec!["variant"],
                fallback: Outcome::Excluded,
            },
            &attributes,
            "danger",
        );
        assert!(matches!(result.steps[0].kind, PropTraceKind::Spread));
        let missing = transfer(&result.demand, &[], "danger");
        assert!(missing.demand.inputs.is_empty());
        assert_eq!(missing.demand.fallback, Outcome::Match);
        assert!(matches!(missing.steps[0].kind, PropTraceKind::Omitted));
        let explicit = [PropAttribute::Named("variant".into(), PropValue::NonString)];
        let overridden = transfer(&result.demand, &explicit, "danger");
        assert!(overridden.demand.inputs.is_empty());
        assert_eq!(overridden.demand.fallback, Outcome::Excluded);
        assert!(matches!(overridden.steps[0].kind, PropTraceKind::Literal));
    }
}
