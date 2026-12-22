//! The counts a host hands on, made ready to leave it: the [`Aggregate`](super::Aggregate) of its finished weeks with
//! the fields and form versions as numbers.

use std::collections::BTreeMap;

use gil::schema::{Record, Schema};
use gil::usage::AttributeUsage;

use super::aggregate::{aggregate, iso_week, monday};
use super::revisions::Revisions;
use super::unkept::unkept;

const DAY: i64 = 86_400 * 10_000_000;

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
    /// The precision the suggestions are held to ([`Tune::target_precision`](super::Tune::target_precision)): what
    /// [`unkept`](Self::unkept) measures a field against, so that a week the watch said nothing in can be read.
    pub target_precision: f64,
    /// How many decisions the cuts hold: records with distinct ids first settled in a week that is over.
    pub decisions: usize,
    /// The cuts, by week and then by when their form version was first used, oldest first.
    pub cuts: Vec<SharedCut>,
    /// The numbers of the fields in the cuts whose answers can be a class of values ([`crate::Field::coarse`]), in order.
    pub coarse: Vec<usize>,
    /// Experimental. The weeks by whose end a field's suggestions had stopped keeping their promise
    /// ([`Engine::unkept`](super::Engine::unkept)), oldest first. Only weeks something was settled in are looked at:
    /// such a week that is not here is one the watch said nothing in.
    pub unkept: Vec<SharedUnkept>,
}

/// Experimental. A field whose suggestions had stopped keeping their promise by the end of a week, as the records settled
/// until then say ([`Unkept`](super::Unkept)), without its name.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct SharedUnkept {
    /// The ISO 8601 week, UTC, such as `2026-W47`.
    pub week: String,
    /// The field's number, as in [`SharedCut::usage`].
    pub field: usize,
    /// Of the field's last `judged` suggestions whose rightness came back, how many were right.
    pub right: usize,
    pub judged: usize,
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
/// ticks since the Unix epoch, UTC), to hand on as `source`, counted by `schema` as [`aggregate`] counts.
/// `target_precision` is what the suggestions are held to ([`Tune::target_precision`](super::Tune::target_precision)), for
/// the weeks they fell short of it. Nothing is sent: the host hands it to whom it chose.
pub fn share(
    schema: &Schema,
    records: &[Record],
    source: &str,
    now: i64,
    target_precision: f64,
) -> SharedCounts {
    share_revised(
        schema,
        records,
        &Revisions::default(),
        source,
        now,
        target_precision,
    )
}

/// [`share`], the weeks the suggestions fell short judged by today's codes: as the engine judges them.
pub(super) fn share_revised(
    schema: &Schema,
    records: &[Record],
    revisions: &Revisions,
    source: &str,
    now: i64,
    target_precision: f64,
) -> SharedCounts {
    let mut first: BTreeMap<&str, i64> = BTreeMap::new();
    for record in records {
        first
            .entry(record.id.as_str())
            .and_modify(|at| *at = record.settled_at.min(*at))
            .or_insert(record.settled_at);
    }
    let this_week = monday(now);
    let mut over: Vec<Record> = records
        .iter()
        .filter(|record| monday(first[record.id.as_str()]) < this_week)
        .cloned()
        .collect();

    let counted = aggregate(schema, &over);
    let mut versions = Numbers::default();
    let mut fields = Numbers::default();
    let cuts = counted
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
        .collect();
    let mut coarse: Vec<usize> = schema
        .attributes()
        .iter()
        .filter(|attribute| attribute.coarse.is_some())
        .filter_map(|attribute| fields.0.get(&attribute.name).copied())
        .collect();
    coarse.sort_unstable();

    // What the watch says changes only in a week something was settled in.
    over.sort_by_key(|record| record.settled_at);
    let mut weeks: Vec<i64> = over.iter().map(|r| monday(r.settled_at)).collect();
    weeks.dedup();
    let revised: Vec<Record> = over
        .iter()
        .map(|record| revisions.revise(record).into_owned())
        .collect();
    let unkept = weeks
        .into_iter()
        .filter(|&week| week < this_week)
        .flat_map(|week| {
            let by_its_end = over.partition_point(|r| monday(r.settled_at) <= week);
            unkept(schema, &revised[..by_its_end], target_precision)
                .into_iter()
                .map(move |said| (week, said))
        })
        .map(|(week, said)| SharedUnkept {
            week: iso_week(week * DAY),
            field: fields.of(said.field),
            right: said.right,
            judged: said.judged,
        })
        .collect();

    SharedCounts {
        format: FORMAT,
        source: source.to_owned(),
        engine: env!("CARGO_PKG_VERSION"),
        gil: gil::tuning::VERSION,
        target_precision,
        decisions: counted.decisions,
        cuts,
        coarse,
        unkept,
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
    use gil::schema::SettlementKind::{self, Accept, Check, Correct, Enter};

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
        assert_eq!(
            share(&schema(), &records, "s", W46 + 7 * DAY - 1, 0.8).cuts,
            []
        );

        let shared = share(&schema(), &records, "s", W46 + 8 * DAY, 0.8);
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
        let shared = share(&schema(), &records, "s", W46 + 28 * DAY, 0.8);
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
        let after = share(&schema(), &records[2..3], "s", W46 + 28 * DAY, 0.8);
        assert_eq!(after.cuts[0].form_version, Some(1));
        assert_eq!(after.cuts[0].usage.keys().collect::<Vec<_>>(), [&1]);
    }

    #[test]
    fn a_week_by_whose_end_the_promise_was_not_kept_is_said_with_the_fields_number() {
        // Under 65 right of the last hundred is said for a target of 0.8. By the end of W46 all are right, of W47 60 and
        // of W48 20; nothing is settled in W49, and in W50, still running, they are right again.
        let weeks = [
            (0, 100, Accept),
            (1, 40, Correct),
            (2, 40, Correct),
            (4, 100, Accept),
        ];
        let mut records: Vec<Record> = weeks
            .into_iter()
            .flat_map(|(week, count, kind)| {
                (0..count).map(move |i| {
                    let id = format!("{week}-{i}");
                    line(&id, W46 + week * 7 * DAY + i, None, "owner", kind)
                })
            })
            .collect();
        records.reverse();
        let said = |now| {
            let shared = share(&schema(), &records, "s", now, 0.8);
            let said = shared.unkept.into_iter();
            said.map(|u| (u.week, u.field, u.right, u.judged))
                .collect::<Vec<_>>()
        };
        let w47 = ("2026-W47".to_owned(), 1, 60, 100);
        let w48 = ("2026-W48".to_owned(), 1, 20, 100);
        assert_eq!(said(W46 + 7 * DAY), []);
        assert_eq!(said(W46 + 14 * DAY), std::slice::from_ref(&w47));
        assert_eq!(said(W46 + 30 * DAY), [w47.clone(), w48.clone()]);
        assert_eq!(
            said(W46 + 35 * DAY),
            [w47, w48],
            "right again by the end of W50"
        );
    }

    #[test]
    fn nothing_finished_is_still_said() {
        let shared = share(&schema(), &[], "s", W46, 0.8);
        assert_eq!((shared.decisions, shared.cuts.len()), (0, 0));
        assert_eq!((shared.format, shared.source.as_str()), (FORMAT, "s"));
        assert_eq!((shared.coarse, shared.unkept), (vec![], vec![]));
    }
}
