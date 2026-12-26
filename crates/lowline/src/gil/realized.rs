//! How the suggestions of each decided field came back, value by settled value, read from the settled records.

use std::borrow::Cow;

use gil::keeper::realized_values;
use gil::schema::{AttributeRole, Record, Schema};

/// Experimental. How the last suggestions for the records settled as one value of a decided field came back
/// ([`super::Engine::realized_values`]).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct RealizedValue {
    pub field: String,
    /// The value settled.
    pub value: String,
    /// How many of the judged suggestions were right.
    pub right: usize,
    /// How many suggestions were judged: the last thirty, or as many as there were.
    pub judged: usize,
    /// How many more of its records keep a suggestion nothing says was right or wrong.
    pub unjudged: usize,
    /// The suggestion most often given in its place among the judged; `None` when none was wrong. For a field with a
    /// coarse level it may be a class.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub given_instead: Option<String>,
    /// How many of the field's records were settled before the first settled as this value.
    pub before: usize,
    /// How many were settled from that first one on, itself among them.
    pub since: usize,
}

/// The values of each decided field of `schema` that takes one, in the schema's order and then by value. Which suggestions
/// count, and how many, is Gil's ([`realized_values`]).
pub(super) fn values(schema: &Schema, records: &[Record]) -> Vec<RealizedValue> {
    let records: Vec<Cow<Record>> = records
        .iter()
        .map(|r| super::without_blanks(schema, r))
        .collect();
    schema
        .attributes()
        .iter()
        .filter(|a| a.role == AttributeRole::Decided && !a.multiple)
        .flat_map(|attribute| {
            realized_values(schema, &attribute.name, records.iter().map(Cow::as_ref))
                .into_iter()
                .map(|found| RealizedValue {
                    field: attribute.name.clone(),
                    value: found.value,
                    right: found.right,
                    judged: found.judged,
                    unjudged: found.unjudged,
                    given_instead: found.given_instead,
                    before: found.before,
                    since: found.since,
                })
        })
        .collect()
}
