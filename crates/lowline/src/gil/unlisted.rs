//! Settled values that are not among today's choices of their field.

use std::collections::BTreeMap;

use gil::schema::Record;

use crate::schema::{FieldKind, ResolvedField};

/// A value records settled for a choice field that is not among its choices ([`super::Engine::unlisted`]).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct Unlisted {
    pub field: String,
    pub value: String,
    /// The records that hold it.
    pub records: usize,
}

/// The values of `records` outside the choices of the closed choice `fields`: in the fields' order, then by value. A
/// blank value is no value. A field without choices has nothing to be outside of.
pub(super) fn unlisted<'a>(
    fields: &[ResolvedField],
    records: impl Iterator<Item = &'a Record> + Clone,
) -> Vec<Unlisted> {
    let closed = |f: &&ResolvedField| {
        f.field.kind == FieldKind::Choice && !f.field.open && !f.field.choices.is_empty()
    };
    let mut found = Vec::new();
    for ResolvedField { field, .. } in fields.iter().filter(closed) {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for record in records.clone() {
            let one = record.values.get(&field.name);
            let mut values: Vec<&String> = one
                .into_iter()
                .chain(record.sets.get(&field.name).into_iter().flatten())
                .filter(|value| !value.trim().is_empty() && !field.choices.contains(value))
                .collect();
            values.sort();
            values.dedup();
            for value in values {
                *counts.entry(value).or_default() += 1;
            }
        }
        found.extend(counts.into_iter().map(|(value, records)| Unlisted {
            field: field.name.clone(),
            value: value.to_owned(),
            records,
        }));
    }
    found
}
