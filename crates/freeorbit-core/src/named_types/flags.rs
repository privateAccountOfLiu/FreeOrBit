//! Shared, deterministic mask interpretation for scripts, templates and clients.
use super::{NamedTypeDefinition, NamedTypeError, NamedTypeRegistry, error, integer_fits};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

impl NamedTypeRegistry {
    pub fn is_flags(&self, name: &str) -> bool {
        self.resolved
            .get(name)
            .and_then(|r| r.enumeration.as_ref())
            .and_then(|name| self.definitions.get(name))
            .is_some_and(|definition| matches!(definition, NamedTypeDefinition::Flags { .. }))
    }

    /// Pure interpretation, preserving unknown bits rather than discarding them.
    pub fn flag_info(&self, name: &str, value: u64) -> Result<NamedFlagValue, NamedTypeError> {
        let (canonical, members) = self.flag_members(name)?;
        if !integer_fits(self.scalar_type(name)?, value.into()) {
            return error(format!("value does not fit {name}"));
        }
        let mut info = interpret(
            value,
            members
                .iter()
                .map(|(label, mask)| (*mask as u64, label.as_str())),
        );
        // Allocate qualified labels only for selected members, not the whole catalog.
        for member in &mut info.members {
            *member = format!("{canonical}.{member}");
        }
        Ok(info)
    }

    pub(crate) fn flag_work(&self, name: &str) -> Result<usize, NamedTypeError> {
        let (canonical, members) = self.flag_members(name)?;
        Ok(members
            .keys()
            .map(|label| label.len() + canonical.len() + 64)
            .sum())
    }

    fn flag_members(&self, name: &str) -> Result<(&str, &BTreeMap<String, i128>), NamedTypeError> {
        if !self.is_flags(name) {
            return error(format!("{name:?} is not a flags type"));
        }
        let canonical = self.resolved[name]
            .enumeration
            .as_deref()
            .expect("flags identity");
        Ok((canonical, &self.members[canonical]))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamedFlagValue {
    pub value: u64,
    pub members: Vec<String>,
    pub unknown_bits: u64,
    /// Known bits for which no complete declared member mask matches this value.
    pub unlabeled_bits: u64,
}

impl NamedFlagValue {
    pub fn label(&self) -> Option<String> {
        let mut parts = self.members.clone();
        if self.unknown_bits != 0 {
            parts.push(format!("unknown(0x{:X})", self.unknown_bits));
        }
        if self.unlabeled_bits != 0 {
            parts.push(format!("unlabeled(0x{:X})", self.unlabeled_bits));
        }
        (!parts.is_empty()).then(|| parts.join(" | "))
    }
}

pub(super) fn interpret<'a>(
    value: u64,
    labels: impl Iterator<Item = (u64, &'a str)>,
) -> NamedFlagValue {
    let mut masks = BTreeMap::new();
    for (mask, label) in labels {
        masks.entry(mask).or_insert(label);
    }
    let known = masks.keys().fold(0, |bits, mask| bits | mask);
    if let Some(label) = masks.get(&value) {
        return NamedFlagValue {
            value,
            members: vec![(*label).into()],
            unknown_bits: 0,
            unlabeled_bits: 0,
        };
    }
    let mut candidates: Vec<_> = masks
        .into_iter()
        .filter(|(mask, _)| *mask != 0 && value & mask == *mask)
        .collect();
    // Atomic names first, then larger composites, with stable mask/name ordering.
    candidates.sort_by_key(|(mask, label)| {
        (
            !mask.is_power_of_two(),
            std::cmp::Reverse(mask.count_ones()),
            *mask,
            *label,
        )
    });
    let mut covered = 0;
    let mut members = Vec::new();
    for (mask, label) in candidates {
        if mask & !covered != 0 {
            members.push(label.into());
            covered |= mask;
        }
    }
    NamedFlagValue {
        value,
        members,
        unknown_bits: value & !known,
        unlabeled_bits: value & known & !covered,
    }
}
