//! A form's code lists revised: what was settled under an earlier edition teaches by today's codes, or not at all.
#![cfg(all(feature = "gil", feature = "serde"))]

use std::collections::BTreeMap;

use lowline::gil::{Engine, Record, Revisions, Stale, Tune};
use lowline::{Draft, Field, FieldKind, FieldValue, Form, Inference, SettledBy};

fn form() -> Vec<lowline::ResolvedField> {
    let form = Form {
        fields: vec![
            Field::new("symptom", FieldKind::Text),
            Field::choice("cause", ["old", "new", "half-1", "half-2", "kept"]),
            Field::choice("team", ["east", "west"]),
        ],
    };
    form.resolve(Inference::ClosedChoices).unwrap()
}

/// `cause`: at 2025 `old` became `new` and `split` became no single code; at 2026 `new` became `half-1`.
fn revisions() -> Revisions {
    serde_json::from_str(
        r#"{
            "editions": ["2023", "2024", "2025", "2026"],
            "changes": [
                { "field": "cause", "at": "2026", "codes": { "new": "half-1" } },
                { "field": "cause", "at": "2025", "codes": { "old": "new", "split": null } }
            ]
        }"#,
    )
    .unwrap()
}

fn engine(revisions: Revisions) -> Engine {
    Engine::new("intake", form(), Tune::default())
        .unwrap()
        .with_revisions(revisions)
        .unwrap()
}

fn record(id: usize, edition: Option<&str>, symptom: &str, cause: &str, team: &str) -> Record {
    let settled = |value: &str| (value.to_owned(), gil::schema::SettlementKind::Enter);
    let mut record = Record {
        id: format!("r{id}"),
        settled_at: id as i64,
        form_version: edition.map(Into::into),
        ..Record::default()
    };
    record.values.insert("symptom".into(), symptom.into());
    for (field, (value, kind)) in [("cause", settled(cause)), ("team", settled(team))] {
        record.values.insert(field.into(), value);
        record.settlements.insert(field.into(), kind);
    }
    record
}

/// Forty records, half `noise` settled as `cause`, half `heat` settled as `kept`.
fn history(edition: Option<&str>, cause: &str) -> Vec<Record> {
    (0..40)
        .map(|n| match n % 2 {
            0 => record(n, edition, "noise", cause, "east"),
            _ => record(n, edition, "heat", "kept", "west"),
        })
        .collect()
}

fn suggested(engine: &Engine, values: &[(&str, &str)], field: &str) -> Option<String> {
    let values: BTreeMap<String, FieldValue> = values
        .iter()
        .map(|(name, value)| (name.to_string(), FieldValue::from(*value)))
        .collect();
    let shown = engine.propose("open", &values, &BTreeMap::new()).unwrap();
    let proposal = shown.into_iter().find(|p| p.field == field)?;
    proposal.suggestion.map(|s| s.value)
}

fn noise(engine: &Engine) -> Option<String> {
    suggested(engine, &[("symptom", "noise")], "cause")
}

#[test]
fn naming_a_version_alone_changes_no_suggestion() {
    let mut plain = Engine::new("intake", form(), Tune::default())
        .unwrap()
        .with_form_version("2025");
    plain.tune(&history(Some("2024"), "old"));
    assert_eq!(noise(&plain).as_deref(), Some("old"));
}

#[test]
fn a_code_settled_before_a_change_is_learned_as_what_it_became_through_every_later_change() {
    for (edition, cause, now) in [
        // Settled two editions before the first change: it came before both.
        ("2023", "old", "half-1"),
        ("2024", "old", "half-1"),
        ("2025", "new", "half-1"),
        // Settled after the last change: what it says is what it means, whatever the code.
        ("2026", "new", "new"),
        // No change names it.
        ("2023", "half-2", "half-2"),
        // An edition nobody listed is taken as it is.
        ("1999", "old", "old"),
    ] {
        let mut engine = engine(revisions());
        engine.tune(&history(Some(edition), cause));
        assert_eq!(noise(&engine).as_deref(), Some(now), "{edition} {cause}");
        assert_eq!(engine.stale(), None);
    }
}

#[test]
fn a_number_given_another_meaning_carries_its_old_one_on_and_takes_the_new_one_in() {
    // At one edition `old` became `new`, and `kept` became what `old` now says.
    let traded = r#"{ "editions": ["2024", "2025"], "changes": [
        { "field": "cause", "at": "2025", "codes": { "old": "new", "kept": "old" } }] }"#;
    let mut engine = engine(serde_json::from_str(traded).unwrap());
    engine.tune(&history(Some("2024"), "old"));
    assert_eq!(noise(&engine).as_deref(), Some("new"));
    let heat = suggested(&engine, &[("symptom", "heat")], "cause");
    assert_eq!(heat.as_deref(), Some("old"), "and not on to `new`");
}

#[test]
fn a_code_the_revisions_left_out_is_told_when_it_is_no_choice() {
    let told = |engine: &Engine, records: &[Record]| -> Vec<(String, String, usize)> {
        let found = engine.unlisted(records).into_iter();
        found.map(|u| (u.field, u.value, u.records)).collect()
    };
    let engine = engine(revisions());
    let gone = ("cause".to_owned(), "gone".to_owned(), 20);
    assert_eq!(told(&engine, &history(Some("2024"), "gone")), [gone]);
    // `split` is no choice either, and the revisions say what became of it.
    assert_eq!(told(&engine, &history(Some("2024"), "split")), []);
    assert_eq!(told(&engine, &history(Some("2024"), " ")), []);
    assert_eq!(
        engine.unlisted(&history(Some("2026"), "split"))[0].records,
        20
    );
}

#[test]
fn suggestions_come_back_by_the_code_a_value_became() {
    let mut records = history(Some("2024"), "old");
    for record in &mut records {
        let kind = gil::schema::SettlementKind::Accept;
        record.settlements.insert("cause".into(), kind);
        let taken = record.values["cause"].clone();
        record.suggested.insert("cause".into(), taken);
    }
    let found = engine(revisions()).realized_values(&records);
    let found: Vec<_> = found
        .iter()
        .map(|v| (v.value.as_str(), v.right, v.judged))
        .collect();
    assert_eq!(found, [("half-1", 20, 20), ("kept", 20, 20)]);
}

#[test]
fn records_that_name_no_edition_are_revised_only_when_listed() {
    let mut as_written = engine(revisions());
    as_written.tune(&history(None, "old"));
    assert_eq!(noise(&as_written).as_deref(), Some("old"));

    let mut listed = revisions();
    listed.editions.insert(0, None);
    let mut revised = engine(listed);
    revised.tune(&history(None, "old"));
    assert_eq!(noise(&revised).as_deref(), Some("half-1"));
}

#[test]
fn a_code_that_became_no_single_code_leaves_its_field_and_nothing_else() {
    let mut engine = engine(revisions());
    engine.tune(&history(Some("2024"), "split"));
    assert_eq!(noise(&engine), None, "the field learned nothing for it");
    assert_eq!(
        suggested(&engine, &[("symptom", "heat")], "cause").as_deref(),
        Some("kept"),
        "its other codes teach as before"
    );
    assert_eq!(
        suggested(&engine, &[("symptom", "noise")], "team").as_deref(),
        Some("east"),
        "and so does the rest of the record"
    );
}

#[test]
fn a_code_left_out_is_no_clue_for_another_field_and_a_code_carried_over_is() {
    let by_cause = |cause: &str, now: &str| {
        let mut engine = engine(revisions());
        let mut records = history(Some("2024"), cause);
        for (n, record) in records.iter_mut().enumerate() {
            record.values.insert("symptom".into(), format!("case {n}"));
        }
        engine.tune(&records);
        suggested(&engine, &[("cause", now)], "team")
    };
    assert_eq!(by_cause("old", "half-1").as_deref(), Some("east"));
    assert_eq!(by_cause("split", "split"), None);
}

#[test]
fn a_check_is_judged_by_todays_codes_and_not_where_its_answer_became_none() {
    let checks = |answer: &str, settled: &str| {
        let mut records = history(Some("2024"), settled);
        records.extend((40..240).map(|n| record(n, Some("2024"), "noise", settled, "east")));
        for record in &mut records {
            record
                .settlements
                .insert("cause".into(), gil::schema::SettlementKind::Check);
            record.suggested.insert("cause".into(), answer.into());
        }
        engine(revisions()).unkept(&records)
    };
    assert_eq!(checks("new", "old"), [], "both came to one code");
    assert_eq!(checks("split", "old"), [], "the answer means nothing now");
    assert_eq!(checks("kept", "old")[0].right, 0);
}

#[test]
fn thresholds_chosen_under_other_revisions_are_stale() {
    let records = history(Some("2024"), "old");
    let mut before = Engine::new("intake", form(), Tune::default()).unwrap();
    let stored = before.tune(&records).clone();
    let stored = serde_json::to_string(&stored).unwrap();
    assert!(
        !stored.contains("\"revisions\""),
        "nothing is added without them"
    );

    let mut after = engine(revisions());
    after.learn(&records);
    after.restore(Some(serde_json::from_str(&stored).unwrap()));
    assert_eq!(after.stale(), Some(Stale::Tune));
    let chosen = after.tune(&records).clone();
    assert_eq!(after.stale(), None);

    let mut same = engine(revisions());
    same.learn(&records);
    same.restore(Some(chosen.clone()));
    assert_eq!(same.stale(), None);

    let mut fewer = revisions();
    fewer.changes.pop();
    let mut other = engine(fewer);
    other.learn(&records);
    other.restore(Some(chosen));
    assert_eq!(other.stale(), Some(Stale::Tune));
}

#[test]
fn what_people_did_is_counted_as_it_was_written() {
    let records = history(Some("2024"), "split");
    let plain = Engine::new("intake", form(), Tune::default()).unwrap();
    let revised = engine(revisions());
    assert_eq!(revised.usage(&records), plain.usage(&records));
    assert_eq!(revised.aggregate(&records), plain.aggregate(&records));
}

#[test]
fn a_record_settled_now_teaches_as_written() {
    let mut engine = Engine::new("intake", form(), Tune::default())
        .unwrap()
        .with_form_version("2026")
        .with_revisions(revisions())
        .unwrap();
    let mut records = history(Some("2024"), "old");
    engine.tune(&records);
    let saved = BTreeMap::from([
        ("symptom".to_owned(), FieldValue::from("hum")),
        ("cause".to_owned(), FieldValue::from("new")),
    ]);
    let stored = engine
        .settle("now", &saved, &Draft::new(), SettledBy::Person, 50)
        .unwrap();
    assert_eq!(stored.values["cause"], "new");
    records.push(stored);
    assert_eq!(engine.choose(&records).tuning.settled, 41);
}

#[test]
fn revisions_that_say_two_things_or_nothing_are_refused() {
    let refused = |json: &str| {
        let revisions = serde_json::from_str(json).unwrap();
        Engine::new("intake", form(), Tune::default())
            .unwrap()
            .with_form_version("2025")
            .with_revisions(revisions)
            .err()
            .unwrap_or_default()
    };
    let change =
        |field: &str, at: &str| format!(r#"{{ "field": "{field}", "at": "{at}", "codes": {{}} }}"#);
    let given = |editions: &str, changes: &[String]| {
        refused(&format!(
            r#"{{ "editions": {editions}, "changes": [{}] }}"#,
            changes.join(",")
        ))
    };
    let ok = r#"["2024", "2025"]"#;
    assert_eq!(given(ok, &[change("cause", "2025")]), "");
    assert!(given(r#"["2024", "2025", "2024"]"#, &[]).contains("listed twice"));
    assert!(given(r#"[null, null]"#, &[]).contains("listed twice"));
    assert!(given(ok, &[change("nope", "2025")]).contains("'nope'"));
    assert!(given(ok, &[change("cause", "2026")]).contains("not among the editions"));
    assert!(given(ok, &[change("cause", "2024")]).contains("the first edition"));
    let twice = [change("cause", "2025"), change("cause", "2025")];
    assert!(given(ok, &twice).contains("revised twice"));
    let own = given(r#"["2023", "2024"]"#, &[change("cause", "2024")]);
    assert!(own.contains("form version '2025'"), "{own}");
}
