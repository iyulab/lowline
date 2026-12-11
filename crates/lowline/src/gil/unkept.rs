//! Which decided fields' suggestions stopped keeping their promise, read from the settled records.

use std::borrow::Cow;

use gil::keeper::stale_realized;
use gil::schema::{AttributeRole, Record, Schema};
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
/// order. The rule — which suggestions count, how many, how far under — is Gil's ([`stale_realized`]).
pub(super) fn unkept(schema: &Schema, records: &[Record], target_precision: f64) -> Vec<Unkept> {
    let records: Vec<Cow<Record>> = records
        .iter()
        .map(|r| super::without_blanks(schema, r))
        .collect();
    schema
        .attributes()
        .iter()
        .filter(|a| a.role == AttributeRole::Decided && !a.multiple)
        .filter_map(|attribute| {
            let records = records.iter().map(Cow::as_ref);
            match stale_realized(schema, &attribute.name, records, target_precision) {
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
