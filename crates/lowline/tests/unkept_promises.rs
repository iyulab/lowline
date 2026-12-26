//! Whether the engine notices that its suggestions stopped being right: a form filled in through the engine, round by
//! round, by a person who takes a right suggestion and changes a wrong one.
#![cfg(feature = "gil")]

use std::collections::BTreeMap;

use lowline::gil::{Engine, RealizedValue, Record, Tune, Unkept};
use lowline::{Draft, Field, FieldKind, FieldValue, Form, Inference, SettledBy};

const OWNERS: [&str; 4] = ["kim", "lee", "park", "choi"];

/// A fixed sequence in [0, 1), the same on every run.
struct Rolls(u64);

impl Rolls {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn engine() -> Engine {
    let form = Form {
        fields: vec![
            Field::new("customer", FieldKind::Text),
            Field::choice("owner", OWNERS),
        ],
    };
    let fields = form.resolve(Inference::ClosedChoices).unwrap();
    Engine::new("intake", fields, Tune::default()).unwrap()
}

/// Settles records `from..to`: each customer has an owner, followed nineteen times in twenty, and from record `revised`
/// on every customer has the next one. One answer in twenty is held back for a check.
fn fill_in(
    engine: &mut Engine,
    records: &mut Vec<Record>,
    range: std::ops::Range<usize>,
    revised: usize,
    rolls: &mut Rolls,
) -> Option<(usize, Vec<Unkept>)> {
    let mut first = None;
    for i in range {
        let customer = (rolls.next() * 40.0) as usize;
        let usual = customer + usize::from(i >= revised);
        let owner = OWNERS[(usual + usize::from(rolls.next() < 0.05) * 2) % OWNERS.len()];
        let id = format!("r{i}");
        let mut values = BTreeMap::from([(
            "customer".to_owned(),
            FieldValue::from(format!("customer {customer}").as_str()),
        )]);
        let shown = engine.propose(&id, &values, &BTreeMap::new()).unwrap();
        let mut draft = Draft::new();
        if shown[0].suggestion.is_some() {
            if rolls.next() < 0.05 {
                draft.hold_proposed(&shown[0], 0.05);
            } else {
                draft.show_proposed(&shown[0]);
            }
        }
        values.insert("owner".to_owned(), FieldValue::from(owner));
        let settled = engine
            .settle(&id, &values, &draft, SettledBy::Person, i as i64)
            .unwrap();
        records.push(settled);
        if engine.stale().is_some() {
            engine.tune(records);
        }
        // Asked every few records, as a host would.
        if first.is_none() && i % 10 == 9 {
            let unkept = engine.unkept(records);
            if !unkept.is_empty() {
                first = Some((i, unkept));
            }
        }
    }
    first
}

#[test]
fn says_so_after_the_choices_came_to_mean_something_else() {
    for seed in [1, 2, 3] {
        let (mut engine, mut records, mut rolls) = (engine(), Vec::new(), Rolls(seed));
        let before = fill_in(&mut engine, &mut records, 0..600, 600, &mut rolls);
        assert_eq!(before, None, "seed {seed}: nothing changed yet");

        let (_, unkept) = fill_in(&mut engine, &mut records, 600..900, 600, &mut rolls)
            .unwrap_or_else(|| panic!("seed {seed}: the change went unnoticed"));

        assert_eq!(unkept.len(), 1);
        assert_eq!((unkept[0].field.as_str(), unkept[0].judged), ("owner", 100));
        assert!(unkept[0].right < 65, "the target of 0.8 less 0.15");
    }
}

#[test]
fn says_nothing_while_the_choices_mean_the_same() {
    for seed in [1, 2, 3] {
        let (mut engine, mut records, mut rolls) = (engine(), Vec::new(), Rolls(seed));
        let said = fill_in(&mut engine, &mut records, 0..800, usize::MAX, &mut rolls);
        assert_eq!(said, None, "seed {seed}");
        let usage = engine.usage(&records);
        assert!(usage["owner"].answered > 300, "it had suggestions to judge");
    }
}

/// A record whose owner was suggested and taken, or changed.
fn answered(engine: &mut Engine, i: usize, right: bool, at: i64) -> Record {
    let values = BTreeMap::from([(
        "owner".to_owned(),
        FieldValue::from(if right { "kim" } else { "lee" }),
    )]);
    let mut draft = Draft::new();
    draft.show("owner", lowline::Suggestion::new("kim"));
    engine
        .settle(&format!("r{i}"), &values, &draft, SettledBy::Person, at)
        .unwrap()
}

#[test]
fn reads_the_last_hundred_by_when_they_were_settled() {
    let mut engine = engine();
    // The wrong ones were settled last, and are handed over first.
    let mut records: Vec<Record> = (0..100)
        .map(|i| answered(&mut engine, i, false, 1000 + i as i64))
        .collect();
    records.extend((100..200).map(|i| answered(&mut engine, i, true, i as i64)));

    let unkept = engine.unkept(&records);

    assert_eq!((unkept[0].right, unkept[0].judged), (0, 100));
}

#[test]
fn needs_a_hundred_suggestions_and_is_met_again_once_the_old_records_are_gone() {
    let mut engine = engine();
    let mut records: Vec<Record> = (0..99)
        .map(|i| answered(&mut engine, i, false, i as i64))
        .collect();
    assert_eq!(engine.unkept(&records), []);
    records.push(answered(&mut engine, 99, false, 99));
    assert_eq!(engine.unkept(&records).len(), 1);

    let gone: Vec<String> = records.drain(..).map(|r| r.id).collect();
    engine.forget(&gone);
    assert_eq!(engine.unkept(&records), []);
}

#[test]
fn a_class_held_back_for_a_check_is_right_when_the_value_lies_in_it() {
    let mut code = Field::new("code", FieldKind::Text);
    code.role = Some(lowline::Role::Decided);
    code.coarse = Some(2);
    let form = Form {
        fields: vec![Field::new("item", FieldKind::Text), code],
    };
    let fields = form.resolve(Inference::DeclaredOnly).unwrap();
    let mut engine = Engine::new("codes", fields, Tune::default()).unwrap();
    let mut settle = |i: usize, value: &str| {
        let mut draft = Draft::new();
        let mut class = lowline::Proposal::abstain("code", lowline::Abstain::Unsure);
        class.abstain = None;
        class.suggestion = Some(lowline::Suggestion::class("84"));
        class.layer = Some(lowline::Layer::Key);
        assert!(draft.hold_proposed(&class, 1.0));
        let values = BTreeMap::from([("code".to_owned(), FieldValue::from(value))]);
        engine
            .settle(
                &format!("r{i}"),
                &values,
                &draft,
                SettledBy::Person,
                i as i64,
            )
            .unwrap()
    };
    let inside: Vec<Record> = (0..100).map(|i| settle(i, "8471")).collect();
    let outside: Vec<Record> = (100..200).map(|i| settle(i, "9013")).collect();

    assert_eq!(engine.unkept(&inside), []);
    assert_eq!(engine.unkept(&outside)[0].right, 0);

    // The counts say the same: usage, the weekly aggregate, and what is handed on of it.
    let right = |usage: &gil::usage::AttributeUsage| (usage.checked, usage.checked_right);
    assert_eq!(right(&engine.usage(&inside)["code"]), (100, 100));
    assert_eq!(right(&engine.usage(&outside)["code"]), (100, 0));
    assert_eq!(
        right(&engine.aggregate(&inside).cuts[0].usage["code"]),
        (100, 100)
    );
    let later = 30 * 86_400 * 10_000_000;
    let shared = engine.share(&inside, "s", later);
    assert_eq!(right(&shared.cuts[0].usage[&1]), (100, 100));
    assert_eq!((shared.coarse, shared.unkept), (vec![1], vec![]));
    assert_eq!(shared.target_precision, 0.8, "the engine's own target");
    let shared = engine.share(&outside, "s", later);
    assert_eq!((shared.unkept[0].field, shared.unkept[0].right), (1, 0));
}

#[test]
fn a_value_answered_wrongly_shows_while_the_field_keeps_its_promise() {
    let mut engine = engine();
    // From r100 on, one record in ten is park's and is suggested kim; the rest are kim's, and suggested so.
    let records: Vec<Record> = (0..200)
        .map(|i| {
            let new = i >= 100 && i % 10 == 0;
            let values = BTreeMap::from([(
                "owner".to_owned(),
                FieldValue::from(if new { "park" } else { "kim" }),
            )]);
            let mut draft = Draft::new();
            draft.show("owner", lowline::Suggestion::new("kim"));
            engine
                .settle(&format!("r{i}"), &values, &draft, SettledBy::Person, i)
                .unwrap()
        })
        .collect();

    assert_eq!(
        engine.unkept(&records),
        [],
        "right 90 times in the last 100"
    );
    let came_back =
        |value: &str, right, judged, given: Option<&str>, before, since| RealizedValue {
            field: "owner".into(),
            value: value.into(),
            right,
            judged,
            unjudged: 0,
            given_instead: given.map(str::to_owned),
            before,
            since,
        };
    let expected = [
        came_back("kim", 30, 30, None, 0, 200),
        came_back("park", 0, 10, Some("kim"), 100, 100),
    ];
    assert_eq!(engine.realized_values(&records), expected);
    let backwards: Vec<Record> = records.into_iter().rev().collect();
    assert_eq!(engine.realized_values(&backwards), expected, "in any order");
}

/// How long it takes on a large history — run with `--release --ignored --nocapture`.
#[test]
#[ignore = "a measurement"]
fn measures_ten_thousand_records() {
    let mut engine = engine();
    let records: Vec<Record> = (0..10_000)
        .map(|i| answered(&mut engine, i, i % 10 != 0, i as i64))
        .collect();
    let started = std::time::Instant::now();
    assert_eq!(engine.unkept(&records), []);
    println!("10,000 records, one field: {:?}", started.elapsed());

    // Handed on, every finished week is looked at again: two years of a hundred records a week.
    let mut records = records;
    for (i, record) in records.iter_mut().enumerate() {
        record.settled_at = i as i64 * 7 * 86_400 * 10_000_000 / 100;
    }
    let started = std::time::Instant::now();
    let shared = engine.share(&records, "s", i64::MAX);
    println!(
        "shared, {} weeks: {:?}",
        shared.cuts.len(),
        started.elapsed()
    );
}
