use std::collections::HashMap;
use std::ops::Range;

use super::rule::{Aim, CompiledRule, joined};
use super::{Applied, Doc, apply_rule, inject_ultracode, tidy};
use crate::config::Unit;
use crate::details::Details;
use crate::prompts::{self, Place, Prompt, Section};
use crate::text::{Splice, difference, moved, spliced};

pub(crate) struct Traced {
    pub prompt: Prompt,
    pub sections: Vec<Section>,
    pub after: String,
    pub spans: Vec<Range<usize>>,
    pub rules: Vec<usize>,
    pub section_rules: Vec<Vec<usize>>,
    pub changed_by: Vec<usize>,
}

impl Traced {
    fn new(prompt: Prompt) -> Self {
        let sections = prompts::sections(&prompt.text);
        Self {
            after: prompt.text.clone(),
            spans: sections.iter().map(|s| s.range.clone()).collect(),
            section_rules: vec![Vec::new(); sections.len()],
            rules: Vec::new(),
            changed_by: Vec::new(),
            sections,
            prompt,
        }
    }

    fn foresee(&mut self, rule: &CompiledRule, aim: Option<&Aim>) -> Vec<Splice> {
        let (Some(target), Some(aim)) = (&rule.target, aim) else {
            return rule.op.changes(&self.after).splices;
        };
        let hits = rule.hits(self.prompt.place, &self.after, aim);
        if rule.owns_target() {
            for (unit, _) in &hits {
                if target.unit == Unit::Prompt {
                    self.rules.push(rule.index);
                } else if let Some(k) = self
                    .spans
                    .iter()
                    .position(|s| s.start == unit.whole.start && !s.is_empty())
                {
                    self.section_rules[k].push(rule.index);
                }
            }
        }
        joined(hits)
    }

    fn follow(&mut self, rule: &CompiledRule, mut splices: Vec<Splice>, new: String) {
        if new == self.after {
            return;
        }
        self.changed_by.push(rule.index);
        if spliced(&self.after, &splices) != new {
            splices = vec![difference(&self.after, &new)];
        }
        let len = self.after.len();
        for s in &mut self.spans {
            *s = moved(s.start, len, &splices)..moved(s.end, len, &splices);
        }
        self.after = new;
    }
}

pub(crate) struct Trace {
    pub prompts: Vec<Traced>,
    pub details: Details,
    pub body: Vec<u8>,
}

impl Trace {
    pub fn get(&self, place: Place) -> Option<&Traced> {
        self.prompts.iter().find(|t| t.prompt.place == place)
    }
}

pub(crate) fn trace<'r>(
    body: &[u8],
    rules: impl Iterator<Item = &'r CompiledRule>,
    ultracode: bool,
) -> Option<Trace> {
    let mut doc = Doc::new(body);
    let mut prompts: Vec<Traced> = doc
        .peek(prompts::collect)?
        .into_iter()
        .map(Traced::new)
        .collect();
    let details = Details::of(
        prompts
            .iter()
            .map(|t| (t.prompt.place, t.prompt.text.as_str()))
            .collect(),
    );
    let mut out = Applied::default();
    let mut blanked = false;
    for rule in rules {
        let Ok(rule) = rule.filled(&details) else {
            continue;
        };
        let rule = rule.as_ref();
        let aim = rule.aim(prompts.iter().map(|t| (t.prompt.place, t.after.as_str())));
        let foreseen: Vec<Vec<Splice>> = prompts
            .iter_mut()
            .map(|t| t.foresee(rule, aim.as_ref()))
            .collect();
        if !apply_rule(&mut doc, rule, &mut out) {
            continue;
        }
        blanked |= rule.scope_is_text();
        let mut now: HashMap<Place, String> = doc
            .peek(prompts::collect)?
            .into_iter()
            .map(|p| (p.place, p.text))
            .collect();
        for (t, splices) in prompts.iter_mut().zip(foreseen) {
            let new = now.remove(&t.prompt.place).unwrap_or_default();
            t.follow(rule, splices, new);
        }
    }
    if blanked {
        tidy(&mut doc, &mut out);
    }
    if ultracode {
        inject_ultracode(&mut doc);
    }
    Some(Trace {
        prompts,
        details,
        body: doc.finish().unwrap_or_else(|| body.to_vec()),
    })
}
