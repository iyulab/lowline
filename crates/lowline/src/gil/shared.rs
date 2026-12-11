//! The counts a host hands on, made ready to leave it: the [`Aggregate`](super::Aggregate) of its finished weeks with
//! the fields and form versions as numbers.

use std::collections::BTreeMap;

use gil::schema::{Record, Schema};
use gil::usage::AttributeUsage;

use super::aggregate::{aggregate, monday};

/// The shape [`SharedCounts`] is written in, for whoever receives it to tell it from a later one.
pub const FORMAT: &str = "lowline-counts/1";

/// How the answers of one form went, ready to hand to someone outside the host: the usage counts of every week that is
/// over. It holds no value, text, settler or record id — and, unlike an [`Aggregate`](super::Aggregate), no name: fields
/// and form versions are numbers, since a name can tell what the host's business is.
///
/// It is whole: it says everything the records say of their finished weeks, and **takes the place of the one before it
/// from the same source**. An audit made later changes the counts of a week gone by, a record forgotten leaves them, and
/// the numbers are given anew each time — so two handed on at different times are not to be added up or joined by number.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct SharedCounts {
    /// [`FORMAT`].
    pub format: &'static str,
    /// What the host calls these records to whoever receives the counts: one form in one memory space. Best a string
    /// that means nothing elsewhere.
    pub source: String,
    /// The version of this crate.
    pub engine: &'static str,
    /// The version of the decider, Gil.
    pub gil: &'static str,
    /// How many decisions the cuts hold: records with distinct ids first settled in a week that is over.
    pub decisions: usize,
    /// The cuts, by week and then by when their form version was first used, oldest first.
    pub cuts: Vec<SharedCut>,
}

/// The decisions first settled in one week on one version of the form ([`Cut`](super::Cut)), without names.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct SharedCut {
    /// The ISO 8601 week, UTC, such as `2026-W47`.
    pub week: String,
    /// The form version's number, from 1 in the order the versions were first used; `None` for records that do not say one.
    pub form_version: Option<usize>,
    /// The usage counts by the decided field's number, from 1 in the order the cuts name them.
    pub usage: BTreeMap<usize, AttributeUsage>,
}

/// The counts of `records` — the settled lines as the host stores them — for the weeks over by `now` (100-nanosecond
/// ticks since the Unix epoch, UTC), to hand on as `source`, counted by `schema` as [`aggregate`] counts. Nothing is sent: the host hands it to whom it chose.
pub fn share(schema: &Schema, records: &[Record], source: &str, now: i64) -> SharedCounts {
    let mut first: BTreeMap<&str, i64> = BTreeMap::new();
    for record in records {
        first
            .entry(record.id.as_str())
            .and_modify(|at| *at = record.settled_at.min(*at))
            .or_insert(record.settled_at);
    }
    let this_week = monday(now);
    let over: Vec<Record> = records
        .iter()
        .filter(|record| monday(first[record.id.as_str()]) < this_week)
        .cloned()
        .collect();

    let counted = aggregate(schema, &over);
    let mut versions = Numbers::default();
    let mut fields = Numbers::default();
    SharedCounts {
        format: FORMAT,
        source: source.to_owned(),
        engine: env!("CARGO_PKG_VERSION"),
        gil: gil::tuning::VERSION,
        decisions: counted.decisions,
        cuts: counted
            .cuts
            .into_iter()
            .map(|cut| SharedCut {
                week: cut.week,
                form_version: cut.form_version.map(|version| versions.of(version)),
                usage: cut
                    .usage
                    .into_iter()
                    .map(|(field, usage)| (fields.of(field), usage))
                    .collect(),
            })
            .collect(),
    }
}

/// Numbers from 1 for names, in the order they are first asked for.
#[derive(Default)]
struct Numbers(BTreeMap<String, usize>);

impl Numbers {
    fn of(&mut self, name: String) -> usize {
        let next = self.0.len() + 1;
        *self.0.entry(name).or_insert(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gil::schema::SettlementKind::{self, Check, Enter};

    const DAY: i64 = 86_400 * 10_000_000;
    /// Monday 2026-11-09, the start of 2026-W46.
    const W46: i64 = 20_766 * DAY;

    fn schema() -> Schema {
        let owner = gil::schema::Attribute::new("owner", gil::schema::AttributeRole::Decided);
        Schema::new("intake", vec![owner]).unwrap()
    }

    fn line(id: &str, at: i64, version: Option<&str>, field: &str, kind: SettlementKind) -> Record {
        let mut record = Record {
            id: id.into(),
            settled_at: at,
            form_version: version.map(Into::into),
            ..Record::default()
        };
        record.values.insert(field.into(), "kim".into());
        record.settlements.insert(field.into(), kind);
        if kind == Check {
            record.probabilities.insert(field.into(), 0.1);
            record.suggested.insert(field.into(), "kim".into());
        }
        record
    }

    #[test]
    fn only_weeks_that_are_over_are_shared_and_a_later_audit_goes_to_its_decision() {
        let records = [
            line("a", W46, None, "owner", Enter),
            line("b", W46 + 7 * DAY - 1, None, "owner", Enter),
            line("c", W46 + 7 * DAY, None, "owner", Enter),
            line("a", W46 + 8 * DAY, None, "owner", Check),
        ];
        assert_eq!(share(&schema(), &records, "s", W46 + 7 * DAY - 1).cuts, []);

        let shared = share(&schema(), &records, "s", W46 + 8 * DAY);
        assert_eq!(shared.decisions, 2, "the week still running is not counted");
        assert_eq!(shared.cuts.len(), 1);
        assert_eq!(shared.cuts[0].week, "2026-W46");
        let owner = &shared.cuts[0].usage[&1];
        assert_eq!((owner.decisions, owner.audits), (2, 1));
    }

    #[test]
    fn names_are_numbers_the_same_through_the_cuts_and_a_missing_version_stays_missing() {
        let records = [
            line("a", W46, None, "owner", Enter),
            line("b", W46 + 7 * DAY, Some("intake-2"), "owner", Enter),
            line("c", W46 + 14 * DAY, Some("intake-3"), "area", Enter),
            line("d", W46 + 14 * DAY, Some("intake-3"), "owner", Enter),
            line("e", W46 + 21 * DAY, Some("intake-2"), "area", Enter),
        ];
        let shared = share(&schema(), &records, "s", W46 + 28 * DAY);
        let seen: Vec<_> = shared
            .cuts
            .iter()
            .map(|cut| (cut.form_version, cut.usage.keys().copied().collect()))
            .collect::<Vec<(_, Vec<usize>)>>();
        assert_eq!(
            seen,
            [
                (None, vec![1]),
                (Some(1), vec![1]),
                (Some(2), vec![1, 2]),
                (Some(1), vec![2]),
            ]
        );

        // The oldest record forgotten: the numbers are given anew, so what is shared takes the place of the one before.
        let after = share(&schema(), &records[2..3], "s", W46 + 28 * DAY);
        assert_eq!(after.cuts[0].form_version, Some(1));
        assert_eq!(after.cuts[0].usage.keys().collect::<Vec<_>>(), [&1]);
    }

    #[test]
    fn nothing_finished_is_still_said() {
        let shared = share(&schema(), &[], "s", W46);
        assert_eq!((shared.decisions, shared.cuts.len()), (0, 0));
        assert_eq!((shared.format, shared.source.as_str()), (FORMAT, "s"));
    }
}
