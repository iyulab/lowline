//! Which decided fields' suggestions stopped keeping their promise, read from the settled records.

use std::borrow::Cow;

use gil::decider::Decider;
use gil::keeper::{Keep, Keeper};
use gil::key_memory::KeyMemory;
use gil::schema::{Attribute, AttributeRole, Record, Schema, SettlementKind};
use gil::tuning::Stale;

/// Experimental. A decided field whose suggestions stopped keeping their promise ([`super::Engine::unkept`]): of its
/// last `judged` suggestions whose rightness came back, only `right` were right.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct Unkept {
    pub field: String,
    pub right: usize,
    pub judged: usize,
    /// The precision the field's thresholds are chosen to meet ([`super::Tune::target_precision`]).
    pub target_precision: f64,
}

/// The fields of `schema` whose suggestions on `records` fell under `target_precision` by Gil's margin, in the schema's
/// order. The rule — which suggestions count, how many, how far under — is Gil's: a keeper is handed the field's
/// settlements, chooses nothing, and is asked whether the answers kept the promise.
pub(super) fn unkept(schema: &Schema, records: &[Record], target_precision: f64) -> Vec<Unkept> {
    let mut ordered: Vec<Cow<Record>> = records
        .iter()
        .map(|r| super::without_blanks(schema, r))
        .collect();
    // The keeper reads the records last handed to it as the latest.
    ordered.sort_by_key(|r| r.settled_at);

    schema
        .attributes()
        .iter()
        .filter(|a| a.role == AttributeRole::Decided && !a.multiple)
        .filter_map(|attribute| {
            // One field at a time: a keeper names only the first field it finds.
            let alone = Schema::new(
                schema.name(),
                vec![Attribute::new(&attribute.name, AttributeRole::Decided)],
            )
            .expect("a decided attribute alone is a schema");
            let settled: Vec<Record> = ordered
                .iter()
                .filter_map(|record| settlement(record, attribute))
                .collect();
            let mut keeper = Keeper::new(
                alone,
                Keep {
                    watch_realized: true,
                    ..Keep::new(target_precision)
                },
            );
            keeper.settle(&mut Decider::new(KeyMemory::default(), None), &settled);
            match keeper.stale() {
                Some(Stale::Realized {
                    attribute,
                    right,
                    judged,
                }) => Some(Unkept {
                    field: attribute,
                    right,
                    judged,
                    target_precision,
                }),
                _ => None,
            }
        })
        .collect()
}

/// What `record` says of how `attribute` was settled, and nothing else of it; `None` when it does not settle it.
///
/// A class held back for a check is right when the value the person wrote lies in it, as it is when the class is shown
/// and taken. The record line keeps the class as the answer, and Gil reads a check as right only when the value is the
/// answer, so such a check is handed over with the value as its answer.
fn settlement(record: &Record, attribute: &Attribute) -> Option<Record> {
    let name = &attribute.name;
    let kind = *record.settlements.get(name)?;
    let mut one = Record {
        id: record.id.clone(),
        settled_at: record.settled_at,
        ..Record::default()
    };
    one.settlements.insert(name.clone(), kind);
    let value = record.values.get(name);
    if let Some(value) = value {
        one.values.insert(name.clone(), value.clone());
    }
    if let Some(probability) = record.probabilities.get(name) {
        one.probabilities.insert(name.clone(), *probability);
    }
    if let Some(answer) = record.suggested.get(name) {
        let class_holds = kind == SettlementKind::Check
            && value.is_some_and(|v| {
                attribute
                    .coarse
                    .as_ref()
                    .is_some_and(|c| c.of(v) == *answer)
            });
        let answer = value.filter(|_| class_holds).unwrap_or(answer);
        one.suggested.insert(name.clone(), answer.clone());
    }
    Some(one)
}
