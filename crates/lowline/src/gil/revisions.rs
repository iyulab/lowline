//! What changed in a form's code lists between their editions, so that what was settled under an earlier edition teaches
//! by today's codes.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use gil::schema::Record;

/// The editions of a form's code lists and what changed at each ([`super::Engine::with_revisions`]).
///
/// A record says the edition it was settled on ([`super::Engine::with_form_version`]). One settled before the edition a
/// change is at is learned as if settled after it: a code the change maps to another is learned as that one, and a
/// code it maps to nothing is left out of that record's field — the rest of the record teaches as before. **A code no
/// change names is taken to mean what it always did**, so a table names every code that was renumbered, given another
/// meaning, split or withdrawn, and leaves out one whose records already use the new meaning.
///
/// The records themselves are the host's and stay as they were written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(deny_unknown_fields, rename_all = "camelCase")
)]
pub struct Revisions {
    /// Every edition records may name, oldest first. `None` stands for records that name none; without it they are
    /// taken as they are, and so are records that name an edition not listed.
    pub editions: Vec<Option<String>>,
    pub changes: Vec<Revision>,
}

/// What changed in one field's codes at one edition.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(deny_unknown_fields, rename_all = "camelCase")
)]
pub struct Revision {
    pub field: String,
    /// The edition the change came with: it applies to every record of an earlier one.
    pub at: String,
    /// By the code as it was before: the code that now means it, or `None` for a code whose settlements carry over to no
    /// single code — one that was split, or that now means something else.
    pub codes: BTreeMap<String, Option<String>>,
}

impl Revisions {
    /// Refuses a list that says two things or nothing: an edition named twice, a change at an edition not listed or at the
    /// first, two changes of one field at one edition, or a field `known` does not hold.
    pub(super) fn check(&self, known: impl Fn(&str) -> bool) -> Result<(), String> {
        let mut editions = BTreeSet::new();
        for edition in &self.editions {
            if !editions.insert(edition) {
                return Err(match edition {
                    Some(name) => format!("the edition '{name}' is listed twice"),
                    None => "records that name no edition are listed twice".to_owned(),
                });
            }
        }
        let mut changes = BTreeSet::new();
        for Revision { field, at, .. } in &self.changes {
            if !known(field) {
                return Err(format!(
                    "a revision names '{field}', a field the form does not have"
                ));
            }
            match self.place(Some(at)) {
                None => {
                    return Err(format!(
                        "the revision of '{field}' is at '{at}', which is not among the editions"
                    ));
                }
                Some(0) => {
                    return Err(format!(
                        "the revision of '{field}' is at '{at}', the first edition: no record comes before it"
                    ));
                }
                Some(_) => {}
            }
            if !changes.insert((field, at)) {
                return Err(format!("'{field}' is revised twice at '{at}'"));
            }
        }
        Ok(())
    }

    /// Where `edition` stands among the editions.
    pub(super) fn place(&self, edition: Option<&str>) -> Option<usize> {
        self.editions.iter().position(|e| e.as_deref() == edition)
    }

    /// The changes `record` came before, oldest first.
    fn after<'a>(&'a self, record: &Record) -> Vec<&'a Revision> {
        let Some(settled) = self.place(record.form_version.as_deref()) else {
            return Vec::new();
        };
        let mut after: Vec<(usize, &Revision)> = self
            .changes
            .iter()
            .filter_map(|change| Some((self.place(Some(&change.at))?, change)))
            .filter(|(at, _)| *at > settled)
            .collect();
        after.sort_by_key(|(at, _)| *at);
        after.into_iter().map(|(_, change)| change).collect()
    }

    /// `record` by today's codes; borrowed when nothing in it changed.
    pub(super) fn revise<'a>(&self, record: &'a Record) -> Cow<'a, Record> {
        let mut revised = Cow::Borrowed(record);
        for Revision { field, codes, .. } in self.after(record) {
            let touched = |code: &String| codes.contains_key(code);
            if !(revised.values.get(field).is_some_and(touched)
                || revised.suggested.get(field).is_some_and(touched)
                || revised
                    .sets
                    .get(field)
                    .is_some_and(|set| set.iter().any(touched)))
            {
                continue;
            }
            let to = |code: &String| match codes.get(code) {
                Some(now) => now.clone(),
                None => Some(code.clone()),
            };
            let record = revised.to_mut();
            let settled = record.values.get(field).map(|code| match to(code) {
                Some(now) => {
                    suggested_now(&mut record.suggested, field, to);
                    Some(now)
                }
                None => None,
            });
            // Elements of a set are settled together: what is left of one with an element taken out would teach that the
            // element was not chosen.
            let set = record.sets.get(field).map(|set| {
                let now: Option<BTreeSet<String>> = set.iter().map(to).collect();
                now.map(|now| now.into_iter().collect::<Vec<_>>())
            });
            match (settled, set) {
                (Some(None), _) | (_, Some(None)) => leave_out(record, field),
                (Some(Some(now)), _) => {
                    record.values.insert(field.clone(), now);
                }
                (_, Some(Some(now))) => {
                    record.sets.insert(field.clone(), now);
                }
                (None, None) => suggested_now(&mut record.suggested, field, to),
            }
        }
        revised
    }

    /// What tells these revisions from others, kept with a tuning chosen under them: the same for the same revisions on
    /// every platform and release.
    pub(super) fn mark(&self) -> Option<String> {
        if self.changes.is_empty() {
            return None;
        }
        // FNV-1a. Each part goes in with its length, so that no two lists run together to the same bytes.
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        let mut add = |part: Option<&str>| {
            let length = part.map_or(u64::MAX, |p| p.len() as u64);
            for byte in length
                .to_le_bytes()
                .iter()
                .chain(part.unwrap_or("").as_bytes())
            {
                hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
            }
        };
        for edition in &self.editions {
            add(edition.as_deref());
        }
        for Revision { field, at, codes } in &self.changes {
            add(Some(field));
            add(Some(at));
            for (code, now) in codes {
                add(Some(code));
                add(now.as_deref());
            }
        }
        Some(format!("{hash:016x}"))
    }
}

/// The suggestion kept for `field` by today's codes, or none where it carries over to no code: what a check was to be
/// judged against is then not known.
fn suggested_now(
    suggested: &mut BTreeMap<String, String>,
    field: &str,
    to: impl Fn(&String) -> Option<String>,
) {
    if let Some(code) = suggested.get(field) {
        match to(code) {
            Some(now) => suggested.insert(field.to_owned(), now),
            None => suggested.remove(field),
        };
    }
}

/// Takes everything `record` says about `field` out of it.
fn leave_out(record: &mut Record, field: &str) {
    record.values.remove(field);
    record.sets.remove(field);
    record.settlements.remove(field);
    record.probabilities.remove(field);
    record.suggested.remove(field);
    record.sources.remove(field);
    record.promises.remove(field);
    record.promises_carried.remove(field);
    record.scores.remove(field);
    record.settle_ms.remove(field);
    record.settled_by.remove(field);
    record.promise_shown.remove(field);
    if let Some(arrival) = &mut record.arrival {
        arrival.retain(|name| name != field);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gil::schema::SettlementKind;

    fn revisions() -> Revisions {
        let codes = [
            ("old", Some("new")),
            ("older", Some("new")),
            ("split", None),
        ];
        Revisions {
            editions: vec![Some("1".into()), Some("2".into())],
            changes: vec![Revision {
                field: "causes".into(),
                at: "2".into(),
                codes: codes
                    .map(|(code, now)| (code.to_owned(), now.map(str::to_owned)))
                    .into(),
            }],
        }
    }

    fn settled(set: &[&str]) -> Record {
        let mut record = Record {
            id: "r".into(),
            form_version: Some("1".into()),
            arrival: Some(vec!["symptom".into(), "causes".into()]),
            ..Record::default()
        };
        record.values.insert("symptom".into(), "noise".into());
        let set = set.iter().map(|s| (*s).to_owned()).collect();
        record.sets.insert("causes".into(), set);
        record
            .settlements
            .insert("causes".into(), SettlementKind::Set);
        record
    }

    #[test]
    fn a_set_is_carried_over_once_each_or_left_out_whole() {
        let record = settled(&["old", "older", "kept"]);
        assert_eq!(revisions().revise(&record).sets["causes"], ["kept", "new"]);

        let record = settled(&["kept", "split"]);
        let revised = revisions().revise(&record).into_owned();
        assert!(revised.sets.is_empty() && revised.settlements.is_empty());
        assert_eq!(
            revised.arrival.as_deref(),
            Some(&["symptom".to_owned()][..])
        );
        assert_eq!(revised.values["symptom"], "noise");
    }

    #[test]
    fn codes_that_trade_places_at_one_edition_move_once() {
        let mut traded = revisions();
        let codes = [("a", "b"), ("b", "c"), ("c", "a")];
        traded.changes[0].codes = codes
            .map(|(code, now)| (code.to_owned(), Some(now.to_owned())))
            .into();
        assert_eq!(
            traded.revise(&settled(&["a", "c"])).sets["causes"],
            ["a", "b"]
        );
    }

    #[test]
    fn a_record_nothing_changed_in_is_not_copied() {
        let record = settled(&["kept"]);
        assert!(matches!(revisions().revise(&record), Cow::Borrowed(_)));
    }
}
