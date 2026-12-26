//! A host's round with the Gil decider, end to end: the form handed over, records learned, a field answered and
//! shown, the person's save settled and handed back, and what the answers came to counted.
#![cfg(feature = "gil")]

use std::collections::BTreeMap;

use lowline::gil::{Engine, Stale};
use lowline::{Draft, Field, FieldKind, FieldValue, Form, Inference, SettledBy, gil as engine};

fn saved(pairs: &[(&str, &str)]) -> BTreeMap<String, FieldValue> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), FieldValue::from(*v)))
        .collect()
}

#[test]
fn a_record_is_answered_shown_settled_and_learned_from() {
    let form = Form {
        fields: vec![
            Field::new("customer", FieldKind::Text),
            Field::choice("owner", ["kim", "lee"]),
        ],
    };
    let fields = form.resolve(Inference::ClosedChoices).unwrap();
    let mut intake = Engine::new("intake", fields, engine::Tune::default()).unwrap();
    let history = alternating(&intake, 40);
    intake.tune(&history);

    // A new record for a known customer: the owner is answered and shown.
    let typed = saved(&[("customer", "Acme")]);
    let shown = intake.propose("new", &typed, &BTreeMap::new()).unwrap();
    let suggestion = shown[0].suggestion.clone().expect("the records back kim");
    assert_eq!(suggestion.value, "kim");
    assert!(shown[0].prefill);
    // With it, how often such an answer has been right: the promise of the key threshold it was held to.
    let key = intake.report().unwrap()[0].key.clone().unwrap();
    assert_eq!(shown[0].promise, Some(key.promise));

    // The person takes it and saves: the record to store says so, and the engine has learned it.
    let mut draft = Draft::new();
    draft.show("owner", suggestion);
    let values = saved(&[("customer", "Acme"), ("owner", "kim")]);
    let stored = intake
        .settle("new", &values, &draft, SettledBy::Person, 40)
        .unwrap();
    assert_eq!(
        stored.settlements["owner"],
        gil::schema::SettlementKind::Accept
    );
    assert_eq!(intake.settled(), 41);

    let settled = draft.settle(["owner"], &values, SettledBy::Person);
    let counts = gil::usage::usage(
        intake.schema(),
        &[engine::decision(&shown[0], settled.first())],
    );
    assert_eq!((counts["owner"].answered, counts["owner"].accepted), (1, 1));
}

/// `n` records settled by a person with nothing in view: Acme's owner is kim, Beta's is lee.
fn alternating(intake: &Engine, n: i64) -> Vec<gil::schema::Record> {
    (0..n)
        .map(|i| {
            let (customer, owner) = if i % 2 == 0 {
                ("Acme", "kim")
            } else {
                ("Beta", "lee")
            };
            let values = saved(&[("customer", customer), ("owner", owner)]);
            let settled = Draft::new().settle(["owner"], &values, SettledBy::Person);
            engine::record(&format!("r{i}"), intake.fields(), &values, &settled, i)
        })
        .collect()
}

#[test]
fn an_observed_field_of_several_values_is_one_clue() {
    let mut tags = Field::choice("tags", ["b", "a"]);
    tags.multiple = true;
    tags.role = Some(lowline::Role::Observed);
    let mut owner = Field::choice("owner", ["kim", "lee"]);
    owner.role = Some(lowline::Role::Decided);
    let fields = Form {
        fields: vec![tags, owner],
    }
    .resolve(Inference::ClosedChoices)
    .unwrap();

    let values = BTreeMap::from([
        (
            "tags".to_owned(),
            FieldValue::Many(vec!["b".into(), "a".into(), "b".into()]),
        ),
        ("owner".to_owned(), FieldValue::from("kim")),
    ]);
    let record = engine::record("r", &fields, &values, &[], 0);
    assert_eq!(record.values["tags"], "a, b");
    assert!(record.sets.is_empty());
}

#[test]
fn thresholds_are_chosen_on_the_records_and_chosen_again_when_they_grow() {
    let form = Form {
        fields: vec![
            Field::new("customer", FieldKind::Text),
            Field::choice("owner", ["kim", "lee"]),
        ],
    };
    let fields = form.resolve(Inference::ClosedChoices).unwrap();
    let mut intake = Engine::new("intake", fields.clone(), engine::Tune::default()).unwrap();
    let records = alternating(&intake, 40);

    // With no tuning, nothing is trusted.
    intake.learn(&records);
    assert_eq!(intake.stale(), Some(Stale::Untuned));
    let typed = saved(&[("customer", "Beta")]);
    assert_eq!(
        intake.propose("new", &typed, &BTreeMap::new()).unwrap()[0].suggestion,
        None
    );

    let tuned = intake.tune(&records).clone();
    let tuning = &tuned.tuning;
    assert!(intake.schema().attributes()[1].key_threshold.is_some());
    assert_eq!(tuning.settled, 40);
    assert!(tuning.attributes[0].key_promise.is_some());
    // How the replay went, for the host to show.
    let report = &tuned.report[0];
    assert_eq!(report.field, "owner");
    assert!(report.key.as_ref().is_some_and(|k| k.precision >= 0.8));
    assert_eq!(report.lookups, 39);
    assert_eq!(report.chosen_on, 40);
    assert_eq!(intake.stale(), None);
    let shown = intake.propose("new", &typed, &BTreeMap::new()).unwrap();
    assert_eq!(
        shown[0].suggestion.as_ref().map(|s| s.value.as_str()),
        Some("lee")
    );

    // Learning a record again replaces it; four new ones are a tenth more, and the tuning no longer stands.
    intake.learn(&records[..1]);
    assert_eq!(intake.settled(), 40);
    for i in 40..44 {
        let values = saved(&[("customer", "Acme"), ("owner", "kim")]);
        intake
            .settle(
                &format!("r{i}"),
                &values,
                &Draft::new(),
                SettledBy::Person,
                i,
            )
            .unwrap();
    }
    assert!(matches!(intake.stale(), Some(Stale::Tuning(_))));

    // An engine started again from storage — its records, then its tuning — answers the same, the tuning standing.
    let mut restarted = Engine::new("intake", fields, engine::Tune::default()).unwrap();
    restarted.learn(&records);
    restarted.restore(Some(tuned.clone()));
    assert_eq!(restarted.report(), intake.report());
    assert_eq!(restarted.stale(), None);
    assert_eq!(
        restarted.schema().attributes()[1].key_threshold,
        intake.schema().attributes()[1].key_threshold
    );
    assert_eq!(
        restarted.propose("new", &typed, &BTreeMap::new()).unwrap(),
        shown
    );
}

#[test]
fn a_field_whose_own_settlements_moved_by_a_tenth_is_chosen_again() {
    for counting in [
        engine::Counting::Unprompted,
        engine::Counting::Settled,
        engine::Counting::SettledUntilChecked { checks: 20 },
    ] {
        a_field_moved_by_a_tenth(engine::Tune {
            counting,
            ..engine::Tune::default()
        });
    }
}

fn a_field_moved_by_a_tenth(tune: engine::Tune) {
    let form = Form {
        fields: vec![
            Field::new("customer", FieldKind::Text),
            Field::choice("owner", ["kim", "lee"]),
        ],
    };
    let fields = form.resolve(Inference::ClosedChoices).unwrap();
    let mut intake = Engine::new("intake", fields, tune).unwrap();
    let records = alternating(&intake, 40);
    intake.tune(&records);
    assert_eq!(intake.stale(), None, "{tune:?}");

    // The same records handed over again with the owner filled by the application — its meaning changed, so the older
    // values are kept but teach nothing. As many records as before; none of the owner's settlements count now.
    let filled: Vec<_> = records
        .iter()
        .map(|r| {
            let values: BTreeMap<String, FieldValue> = r
                .values
                .iter()
                .map(|(k, v)| (k.clone(), FieldValue::from(v.as_str())))
                .collect();
            let settled = Draft::new().settle(["owner"], &values, SettledBy::Application);
            engine::record(&r.id, intake.fields(), &values, &settled, r.settled_at)
        })
        .collect();
    intake.learn(&filled);
    assert_eq!(intake.settled(), 40);
    assert_eq!(
        intake.stale(),
        Some(Stale::Tuning(gil::tuning::Stale::AttributeSettled {
            attribute: "owner".into(),
            chosen: 40,
            now: 0,
        }))
    );

    // Forgetting them and learning the people's records again brings the count back.
    intake.forget(&records.iter().map(|r| r.id.as_str()).collect::<Vec<_>>());
    intake.learn(&records);
    assert_eq!(intake.stale(), None);
}

#[test]
fn a_tuning_chosen_under_other_settings_is_chosen_again() {
    let form = Form {
        fields: vec![
            Field::new("customer", FieldKind::Text),
            Field::choice("owner", ["kim", "lee"]),
        ],
    };
    let fields = form.resolve(Inference::ClosedChoices).unwrap();
    let mut intake = Engine::new("intake", fields.clone(), engine::Tune::default()).unwrap();
    let records = alternating(&intake, 40);
    let tuned = intake.tune(&records).clone();

    let restarted = |tune: engine::Tune| {
        let mut engine = Engine::new("intake", fields.clone(), tune).unwrap();
        engine.learn(&records);
        engine.restore(Some(tuned.clone()));
        engine.stale()
    };
    assert_eq!(restarted(engine::Tune::default()), None);
    let choice = Some(Stale::Tuning(gil::tuning::Stale::Choice));
    let fewer = engine::Tune {
        minimum_answered: 5,
        ..engine::Tune::default()
    };
    assert_eq!(restarted(fewer), choice);
    let settled = engine::Tune {
        counting: engine::Counting::Settled,
        ..engine::Tune::default()
    };
    assert_eq!(restarted(settled), choice);
    // Settings of this crate's own, and the checks a field is counted differently after, are not ones Gil compares:
    // the engine compares them itself.
    let tune = Some(Stale::Tune);
    let typed = engine::Tune {
        typed_longest: 1,
        ..engine::Tune::default()
    };
    assert_eq!(restarted(typed), tune);
    let similar = engine::Tune {
        similar_minimum_answered: 10.0,
        ..engine::Tune::default()
    };
    assert_eq!(restarted(similar), tune);
    let until = |checks| engine::Tune {
        counting: engine::Counting::SettledUntilChecked { checks },
        ..engine::Tune::default()
    };
    let mut tuned_until = Engine::new("intake", fields.clone(), until(5)).unwrap();
    let chosen_until = tuned_until.tune(&records).clone();
    let restarted_until = |tune: engine::Tune| {
        let mut engine = Engine::new("intake", fields.clone(), tune).unwrap();
        engine.learn(&records);
        engine.restore(Some(chosen_until.clone()));
        engine.stale()
    };
    assert_eq!(restarted_until(until(5)), None);
    assert_eq!(restarted_until(until(20)), tune);
    // Gil cannot tell `Settled` from `SettledUntilChecked` on a field with no checks yet; the engine can.
    let settled = engine::Tune {
        counting: engine::Counting::Settled,
        ..engine::Tune::default()
    };
    assert_eq!(restarted_until(settled), tune);
    // A tuning stored by a release that did not keep its settings is chosen again, once.
    let mut unkept = tuned.clone();
    unkept.tune = None;
    let mut engine = Engine::new("intake", fields.clone(), engine::Tune::default()).unwrap();
    engine.learn(&records);
    engine.restore(Some(unkept));
    assert_eq!(engine.stale(), tune);
    let again = engine.tune(&records).clone();
    assert_eq!(again.tune, Some(engine::Tune::default()));
    assert_eq!(engine.stale(), None);
}

#[test]
fn a_decided_field_held_as_white_space_settles_nothing() {
    let form = Form {
        fields: vec![
            Field::new("customer", FieldKind::Text),
            Field::choice("owner", ["kim", "lee"]),
        ],
    };
    let fields = form.resolve(Inference::ClosedChoices).unwrap();
    let mut intake = Engine::new("intake", fields, engine::Tune::default()).unwrap();

    // Saved now: the record keeps no value and no settlement for it.
    let blank = saved(&[("customer", "Acme"), ("owner", "  ")]);
    let stored = intake
        .settle("new", &blank, &Draft::new(), SettledBy::Person, 0)
        .unwrap();
    assert!(!stored.values.contains_key("owner"));
    assert!(!stored.settlements.contains_key("owner"));

    // A line stored before blanks were kept out is learned as settling nothing, not refused.
    let mut old = stored.clone();
    old.id = "old".to_owned();
    old.values.insert("owner".to_owned(), " ".to_owned());
    old.settlements
        .insert("owner".to_owned(), gil::schema::SettlementKind::Enter);
    intake.learn(std::slice::from_ref(&old));
    assert_eq!(intake.settled(), 2);
    // Nor refused when the thresholds are chosen on it.
    let lines = [stored, old];
    let chosen = intake.choose(&lines);
    assert_eq!(chosen.tuning.settled, 2);
    intake.tune(&lines);
}

#[test]
fn a_tuning_naming_a_field_the_form_dropped_is_not_put_back() {
    let form = |clue: &str| Form {
        fields: vec![
            Field::new(clue, FieldKind::Text),
            Field::choice("owner", ["kim", "lee"]),
        ],
    };
    let fields = form("customer").resolve(Inference::ClosedChoices).unwrap();
    let mut intake = Engine::new("intake", fields, engine::Tune::default()).unwrap();
    let records = alternating(&intake, 40);
    let mut tuned = intake.tune(&records).clone();
    // Stored when the owner was keyed on the customer alone.
    tuned.tuning.attributes[0].key_fields = Some(vec!["customer".to_owned()]);

    // The form now keys on another field: the stored tuning cannot be put on it, and the engine says to choose again.
    let renamed = form("client").resolve(Inference::ClosedChoices).unwrap();
    let mut restarted = Engine::new("intake", renamed, engine::Tune::default()).unwrap();
    restarted.restore(Some(tuned));
    assert_eq!(restarted.stale(), Some(Stale::Untuned));
    assert_eq!(restarted.tuning(), None);
    assert_eq!(restarted.schema().attributes()[1].key_threshold, None);
}

#[test]
fn a_value_this_person_may_not_pick_is_not_suggested() {
    let form = Form {
        fields: vec![
            Field::new("customer", FieldKind::Text),
            Field::choice("owner", ["kim", "lee"]),
        ],
    };
    let fields = form.resolve(Inference::ClosedChoices).unwrap();
    let mut intake = Engine::new("intake", fields, engine::Tune::default()).unwrap();
    let records = alternating(&intake, 40);
    intake.tune(&records);

    let typed = saved(&[("customer", "Acme")]);
    let allowed = BTreeMap::from([("owner".to_owned(), vec!["lee".to_owned()])]);
    let shown = intake.propose("new", &typed, &allowed).unwrap();
    assert_eq!(shown[0].suggestion, None);
    assert_eq!(shown[0].abstain, Some(lowline::Abstain::NotAllowed));
}

#[test]
fn values_taken_from_suggestions_do_not_grade_the_suggestions() {
    let form = Form {
        fields: vec![
            Field::new("customer", FieldKind::Text),
            Field::choice("owner", ["kim", "lee"]),
        ],
    };
    let fields = form.resolve(Inference::ClosedChoices).unwrap();
    let mut schema = engine::schema("intake", &fields).unwrap();
    // Every value taken from a suggestion: none counts, so no threshold can be chosen on them.
    let records: Vec<_> = (0..40)
        .map(|i| {
            let values = saved(&[("customer", "Acme"), ("owner", "kim")]);
            let mut draft = Draft::new();
            draft.show("owner", lowline::Suggestion::new("kim"));
            let settled = draft.settle(["owner"], &values, SettledBy::Person);
            engine::record(&format!("r{i}"), &fields, &values, &settled, i)
        })
        .collect();
    engine::tune(&mut schema, &fields, &records, &engine::Tune::default());
    assert_eq!(schema.attributes()[1].key_threshold, None);
}

#[test]
fn counting_every_settled_value_grades_the_suggestions_on_what_people_took() {
    let form = Form {
        fields: vec![
            Field::new("customer", FieldKind::Text),
            Field::choice("owner", ["kim", "lee"]),
        ],
    };
    let fields = form.resolve(Inference::ClosedChoices).unwrap();
    let mut schema = engine::schema("intake", &fields).unwrap();
    // The same records as above, every value taken from a suggestion: counted, a threshold is chosen on them.
    let records: Vec<_> = (0..40)
        .map(|i| {
            let values = saved(&[("customer", "Acme"), ("owner", "kim")]);
            let mut draft = Draft::new();
            draft.show("owner", lowline::Suggestion::new("kim"));
            let settled = draft.settle(["owner"], &values, SettledBy::Person);
            engine::record(&format!("r{i}"), &fields, &values, &settled, i)
        })
        .collect();
    let tune = engine::Tune {
        counting: engine::Counting::Settled,
        ..engine::Tune::default()
    };
    engine::tune(&mut schema, &fields, &records, &tune);
    assert!(schema.attributes()[1].key_threshold.is_some());
}

#[test]
fn a_field_counts_every_settled_value_until_its_checks_gather_then_only_what_it_did_not_suggest() {
    let form = Form {
        fields: vec![
            Field::new("customer", FieldKind::Text),
            Field::choice("owner", ["kim", "lee"]),
        ],
    };
    let fields = form.resolve(Inference::ClosedChoices).unwrap();
    // Forty values taken from a suggestion, and `checks` of them held back for a check instead.
    let records = |checks: usize| -> Vec<_> {
        (0..40)
            .map(|i| {
                let values = saved(&[("customer", "Acme"), ("owner", "kim")]);
                let mut draft = Draft::new();
                if i < checks {
                    draft.hold("owner", 0.05);
                } else {
                    draft.show("owner", lowline::Suggestion::new("kim"));
                }
                let settled = draft.settle(["owner"], &values, SettledBy::Person);
                engine::record(&format!("r{i}"), &fields, &values, &settled, i as i64)
            })
            .collect()
    };
    let tune = engine::Tune {
        counting: engine::Counting::SettledUntilChecked { checks: 20 },
        ..engine::Tune::default()
    };
    let owner = |checks: usize| {
        let mut schema = engine::schema("intake", &fields).unwrap();
        let tuned = engine::tune(&mut schema, &fields, &records(checks), &tune);
        tuned
            .report
            .into_iter()
            .find(|r| r.field == "owner")
            .unwrap()
    };

    // Too few checks yet: every settled value counts, and the field is answered.
    let gathering = owner(19);
    assert_eq!(
        (gathering.checks, gathering.counting),
        (19, engine::Counting::Settled)
    );
    assert!(gathering.key.is_some());
    // Enough: only the checks count — 20 of them, right every time.
    let gathered = owner(20);
    assert_eq!(
        (gathered.checks, gathered.counting),
        (20, engine::Counting::Unprompted)
    );
    assert_eq!(gathered.key.as_ref().map(|k| k.precision), Some(1.0));
    assert!(gathered.key.unwrap().answered < gathering.key.unwrap().answered);
}

#[cfg(feature = "serde")]
#[test]
fn a_tune_left_unsaid_counts_what_people_settled_with_nothing_in_view() {
    let unsaid: engine::Tune = serde_json::from_str(r#"{"targetPrecision": 0.8}"#).unwrap();
    assert_eq!(unsaid.counting, engine::Counting::Unprompted);
    let settled: engine::Tune = serde_json::from_str(r#"{"counting": "settled"}"#).unwrap();
    assert_eq!(settled.counting, engine::Counting::Settled);
    let switching: engine::Tune =
        serde_json::from_str(r#"{"counting": {"settled-until-checked": {"checks": 20}}}"#).unwrap();
    assert_eq!(
        switching.counting,
        engine::Counting::SettledUntilChecked { checks: 20 }
    );
}

#[test]
fn a_judgement_the_records_asked_for_is_offered_back_and_settled_as_an_answer() {
    let form = Form {
        fields: vec![
            Field::new("customer", FieldKind::Text),
            Field::choice("owner", ["kim", "lee"]),
        ],
    };
    let fields = form.resolve(Inference::ClosedChoices).unwrap();
    let mut intake = Engine::new("intake", fields, engine::Tune::default()).unwrap();

    // Nothing learned yet: the owner is not answered, and the records say what a judgement would read.
    let typed = saved(&[("customer", "Gamma")]);
    let shown = intake.propose("new", &typed, &BTreeMap::new()).unwrap();
    assert_eq!(shown[0].abstain, Some(lowline::Abstain::NeedsJudgement));
    assert_eq!(shown[0].asks, [("customer".to_owned(), "Gamma".to_owned())]);

    // The host's model judged it: lee, trusted. Shown as the decider's answer, from the judgement layer.
    let judged = |value: &str, trusted| gil::decider::ExternalCandidate {
        value: value.to_owned(),
        probability: 0.8,
        trusted,
    };
    let offered = intake
        .offer(
            "new",
            &typed,
            &BTreeMap::new(),
            "owner",
            &[judged("lee", true)],
        )
        .unwrap()
        .expect("the owner is decided and open");
    let suggestion = offered
        .suggestion
        .clone()
        .expect("a trusted judgement is shown");
    assert_eq!(suggestion.value, "lee");
    assert_eq!(offered.layer, Some(lowline::Layer::Judgement));
    assert!(
        !offered.prefill,
        "a judgement is shown, never put in unasked"
    );

    // Taken and saved, it settles as an answer the decider gave.
    let mut draft = Draft::new();
    draft.show("owner", suggestion);
    let values = saved(&[("customer", "Gamma"), ("owner", "lee")]);
    let stored = intake
        .settle("new", &values, &draft, SettledBy::Person, 0)
        .unwrap();
    assert_eq!(
        stored.settlements["owner"],
        gil::schema::SettlementKind::Accept
    );

    // A value outside the choices is left out; an untrusted one is not shown as an answer.
    let other = saved(&[("customer", "Delta")]);
    let outside = intake
        .offer(
            "next",
            &other,
            &BTreeMap::new(),
            "owner",
            &[judged("park", true)],
        )
        .unwrap()
        .unwrap();
    assert!(outside.suggestion.is_none());
    let unsure = intake
        .offer(
            "next",
            &other,
            &BTreeMap::new(),
            "owner",
            &[judged("kim", false)],
        )
        .unwrap()
        .unwrap();
    assert!(unsure.suggestion.is_none());

    // Only a decided field still open takes a judgement.
    assert!(
        intake
            .offer("next", &other, &BTreeMap::new(), "customer", &[])
            .unwrap()
            .is_none()
    );
    assert!(
        intake
            .offer("next", &values, &BTreeMap::new(), "owner", &[])
            .unwrap()
            .is_none()
    );
    assert!(
        intake
            .offer("next", &other, &BTreeMap::new(), "nowhere", &[])
            .unwrap()
            .is_none()
    );
}

#[test]
fn a_judgement_changes_nothing_where_the_records_have_evidence() {
    let form = Form {
        fields: vec![
            Field::new("customer", FieldKind::Text),
            Field::choice("owner", ["kim", "lee"]),
        ],
    };
    let fields = form.resolve(Inference::ClosedChoices).unwrap();
    let mut intake = Engine::new("intake", fields, engine::Tune::default()).unwrap();
    let history = alternating(&intake, 40);
    intake.tune(&history);

    let typed = saved(&[("customer", "Acme")]);
    let judged = [gil::decider::ExternalCandidate {
        value: "lee".to_owned(),
        probability: 0.99,
        trusted: true,
    }];
    let offered = intake
        .offer("new", &typed, &BTreeMap::new(), "owner", &judged)
        .unwrap()
        .unwrap();
    assert_eq!(offered.suggestion.unwrap().value, "kim");
    assert_eq!(offered.layer, Some(lowline::Layer::Key));
}

#[test]
fn a_record_forgotten_answers_as_if_it_had_never_been_learned() {
    let form = Form {
        fields: vec![
            Field::new("customer", FieldKind::Text),
            Field::choice("owner", ["kim", "lee"]),
        ],
    };
    let fields = form.resolve(Inference::ClosedChoices).unwrap();
    let mut intake = Engine::new("intake", fields.clone(), engine::Tune::default()).unwrap();
    let history = alternating(&intake, 40);
    let tuned = intake.tune(&history).clone();
    // Gamma's records, deleted since: forgotten, the engine answers as one that never learned them.
    let gamma: Vec<_> = (40..46)
        .map(|i| {
            let values = saved(&[("customer", "Gamma"), ("owner", "lee")]);
            let settled = Draft::new().settle(["owner"], &values, SettledBy::Person);
            engine::record(&format!("g{i}"), &fields, &values, &settled, i)
        })
        .collect();
    intake.learn(&gamma);
    let asked = saved(&[("customer", "Gamma")]);
    assert!(
        intake.propose("new", &asked, &BTreeMap::new()).unwrap()[0]
            .suggestion
            .is_some()
    );

    intake.forget(&gamma.iter().map(|r| r.id.as_str()).collect::<Vec<_>>());
    intake.forget(&["never-learned"]);
    let mut never = Engine::new("intake", fields, engine::Tune::default()).unwrap();
    never.learn(&history);
    never.restore(Some(tuned));
    assert_eq!(intake.settled(), 40);
    assert_eq!(
        intake.propose("new", &asked, &BTreeMap::new()).unwrap(),
        never.propose("new", &asked, &BTreeMap::new()).unwrap()
    );
    let acme = saved(&[("customer", "Acme")]);
    assert_eq!(
        intake.propose("new", &acme, &BTreeMap::new()).unwrap(),
        never.propose("new", &acme, &BTreeMap::new()).unwrap()
    );
}

#[test]
fn a_save_the_form_cannot_hold_is_refused_and_nothing_is_learned() {
    let mut team = Field::choice("team", ["payments", "identity"]);
    team.multiple = false;
    let mut tags = Field::choice("tags", ["urgent", "billing"]);
    tags.multiple = true;
    let mut channel = Field::choice("channel", ["mail", "phone"]);
    channel.open = true;
    let form = Form {
        fields: vec![Field::new("summary", FieldKind::Text), team, tags, channel],
    };
    let fields = form.resolve(Inference::ClosedChoices).unwrap();
    let mut triage = Engine::new("triage", fields, engine::Tune::default()).unwrap();

    let refused = [
        (saved(&[("team", "nobody")]), "'nobody' for 'team'"),
        (
            saved(&[("teem", "payments")]),
            "'teem', which the form does not have",
        ),
        (
            BTreeMap::from([(
                "tags".to_owned(),
                FieldValue::Many(vec!["urgent".into(), "later".into()]),
            )]),
            "'later' for 'tags'",
        ),
    ];
    for (values, says) in refused {
        let error = triage
            .settle("r", &values, &Draft::new(), SettledBy::Person, 0)
            .unwrap_err();
        assert!(error.to_string().contains(says), "{error}");
    }
    // A record settled elsewhere, earlier, may hold a choice the form has dropped since: it is history, taken as it is.
    assert!(
        triage
            .record(
                "old",
                &saved(&[("team", "retired")]),
                &BTreeMap::new(),
                &BTreeMap::new(),
                None,
                0
            )
            .is_ok()
    );
    assert_eq!(triage.settled(), 0);

    // A field that also takes other values keeps them, and an empty choice is no value at all.
    let kept = saved(&[
        ("team", ""),
        ("channel", "chat"),
        ("summary", "card declined"),
    ]);
    let stored = triage
        .settle("r", &kept, &Draft::new(), SettledBy::Person, 0)
        .unwrap();
    assert_eq!(stored.values["channel"], "chat");
    assert_eq!(triage.settled(), 1);
}

#[test]
fn fields_settled_together_are_shown_together_or_not_at_all() {
    let mut owner = Field::choice("owner", ["kim", "lee"]);
    owner.together = Some("assign".into());
    let mut team = Field::choice("team", ["x", "y", "z"]);
    team.together = Some("assign".into());
    // Neither is a clue for the other, so the thresholds are chosen on what a new record holds.
    owner.evidence = Some(false);
    team.evidence = Some(false);
    let form = Form {
        fields: vec![
            Field::new("customer", FieldKind::Text),
            Field::new("site", FieldKind::Text),
            owner,
            team,
        ],
    };
    let fields = form.resolve(Inference::ClosedChoices).unwrap();
    let mut intake = Engine::new("intake", fields, engine::Tune::default()).unwrap();
    // Acme's owner is always kim, but its team goes either way; Beta's are always lee and z. Each customer has its
    // own site, a second clue.
    let history: Vec<_> = (0..80)
        .map(|i| {
            let (customer, site, owner, team) = match i % 4 {
                0 => ("Acme", "east", "kim", "x"),
                1 => ("Beta", "west", "lee", "z"),
                2 => ("Acme", "east", "kim", "y"),
                _ => ("Beta", "west", "lee", "z"),
            };
            let values = saved(&[
                ("customer", customer),
                ("site", site),
                ("owner", owner),
                ("team", team),
            ]);
            let settled = Draft::new().settle(["owner", "team"], &values, SettledBy::Person);
            engine::record(&format!("r{i}"), intake.fields(), &values, &settled, i)
        })
        .collect();
    intake.tune(&history);
    let none = BTreeMap::new();

    // Both sure: both shown.
    let beta = intake
        .propose(
            "b",
            &saved(&[("customer", "Beta"), ("site", "west")]),
            &none,
        )
        .unwrap();
    assert_eq!(beta.iter().filter(|p| p.suggestion.is_some()).count(), 2);
    assert!(beta.iter().all(|p| p.together.as_deref() == Some("assign")));
    // Drawn to be checked, the owner's answer is held back, and the team's with it: a person settling the owner with
    // nothing in view is not shown the team suggested alongside it. Only the owner is the check.
    let mut draft = Draft::new();
    draft.hold("owner", 0.05);
    assert_eq!(draft.hidden(&beta), ["owner", "team"]);
    assert_eq!(draft.held("team"), None);
    assert!(Draft::new().hidden(&beta).is_empty());

    // The team unsure: the sure owner is held back with it, naming the field that held it.
    let acme = saved(&[("customer", "Acme"), ("site", "east")]);
    let shown = intake.propose("a", &acme, &none).unwrap();
    let owner = shown.iter().find(|p| p.field == "owner").unwrap();
    assert_eq!(owner.suggestion, None);
    assert!(!owner.prefill);
    assert_eq!(owner.abstain, Some(lowline::Abstain::Together));
    assert_eq!(owner.with, ["team"]);
    let team = shown.iter().find(|p| p.field == "team").unwrap();
    assert!(team.suggestion.is_none());
    assert_ne!(team.abstain, Some(lowline::Abstain::Together));
    // Asked for alone, untyped, the owner says the same.
    let alone = intake
        .propose_field("a", &acme, &none, "owner", None)
        .unwrap()
        .unwrap();
    assert_eq!(alone.abstain, Some(lowline::Abstain::Together));

    // Once the person has settled the team, the group is the owner alone: shown.
    let typed = saved(&[("customer", "Acme"), ("site", "east"), ("team", "y")]);
    let shown = intake.propose("a", &typed, &none).unwrap();
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].suggestion.as_ref().unwrap().value, "kim");
}

#[test]
fn a_field_waiting_on_its_group_holds_nothing_back() {
    let mut industry = Field::choice("industry", ["finance", "retail", "health"]);
    industry.together = Some("coding".into());
    let mut occupation = Field::choice("occupation", ["analyst", "clerk", "nurse", "teller"]);
    occupation.together = Some("coding".into());
    let form = Form {
        fields: vec![Field::new("company", FieldKind::Text), industry, occupation],
    };
    let fields = form.resolve(Inference::ClosedChoices).unwrap();
    let mut coding = Engine::new("coding", fields, engine::Tune::default()).unwrap();
    // A company always has one industry; its occupation follows from the company within that industry, so the
    // occupation is keyed by both and waits on the industry.
    let history: Vec<_> = (0..150)
        .map(|i| {
            let (company, industry, occupation) = match i % 5 {
                0 => ("bank", "finance", "analyst"),
                1 => ("acme", "retail", "clerk"),
                2 => ("clinic", "health", "nurse"),
                3 => ("branch", "finance", "teller"),
                _ => ("branch", "finance", "analyst"),
            };
            let values = saved(&[
                ("company", company),
                ("industry", industry),
                ("occupation", occupation),
            ]);
            let settled =
                Draft::new().settle(["industry", "occupation"], &values, SettledBy::Person);
            engine::record(&format!("r{i}"), coding.fields(), &values, &settled, i)
        })
        .collect();
    coding.tune(&history);
    let none = BTreeMap::new();
    // Every field it rests on keys the occupation, the industry with them.
    let occupation_keys = coding
        .report()
        .unwrap()
        .iter()
        .find(|r| r.field == "occupation")
        .unwrap();
    assert_eq!(occupation_keys.key_fields, None);

    // A new record of the bank: the occupation waits on the industry, still open, that keys it — so the sure industry
    // is shown, not held back with it.
    let bank = saved(&[("company", "bank")]);
    let shown = coding.propose("n", &bank, &none).unwrap();
    let industry = shown.iter().find(|p| p.field == "industry").unwrap();
    let occupation = shown.iter().find(|p| p.field == "occupation").unwrap();
    assert!(occupation.suggestion.is_none());
    assert_ne!(occupation.abstain, Some(lowline::Abstain::Together));
    assert_eq!(industry.abstain, None);
    assert_eq!(industry.suggestion.as_ref().unwrap().value, "finance");
    assert!(industry.with.is_empty());
    // Once the industry is settled the occupation is answered.
    let next = coding
        .propose(
            "n",
            &saved(&[("company", "bank"), ("industry", "finance")]),
            &none,
        )
        .unwrap();
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].suggestion.as_ref().unwrap().value, "analyst");

    // A branch's occupation goes either way even in finance: unsure, not waiting — the sure industry is held with it.
    let shown = coding
        .propose("m", &saved(&[("company", "branch")]), &none)
        .unwrap();
    let industry = shown.iter().find(|p| p.field == "industry").unwrap();
    assert_eq!(industry.abstain, Some(lowline::Abstain::Together));
    assert_eq!(industry.with, ["occupation"]);
}

/// A host keeps the tuning it was given and puts it back after a restart, often across an upgrade of the decider. A
/// tuning chosen by the Gil before this one, written without the settings that Gil has since added, is read, and what
/// it holds answers as it did.
#[cfg(feature = "serde")]
#[test]
fn a_tuning_stored_before_the_decider_gained_settings_is_read_and_put_back() {
    let form = Form {
        fields: vec![
            Field::new("customer", FieldKind::Text),
            Field::choice("owner", ["kim", "lee"]),
        ],
    };
    let fields = form.resolve(Inference::ClosedChoices).unwrap();
    let mut intake = Engine::new("intake", fields.clone(), engine::Tune::default()).unwrap();
    let records = alternating(&intake, 40);
    let tuned = intake.tune(&records).clone();
    let typed = saved(&[("customer", "Beta")]);
    let shown = intake.propose("new", &typed, &BTreeMap::new()).unwrap();

    // What the previous decider wrote: no settings for the first record of a batch, an older version.
    let mut stored = serde_json::to_value(&tuned).unwrap();
    for attribute in stored["tuning"]["attributes"].as_array_mut().unwrap() {
        let attribute = attribute.as_object_mut().unwrap();
        attribute.retain(|name, _| !name.starts_with("first_"));
    }
    let tuned_before: lowline::gil::Tuned = serde_json::from_value(stored).unwrap();

    let mut restarted = Engine::new("intake", fields, engine::Tune::default()).unwrap();
    restarted.learn(&records);
    restarted.restore(Some(tuned_before));
    assert_eq!(restarted.stale(), None);
    assert_eq!(
        restarted.propose("new", &typed, &BTreeMap::new()).unwrap(),
        shown
    );
}

#[test]
fn below_the_minimum_the_report_says_how_many_lookups_found_an_answer() {
    let form = Form {
        fields: vec![
            Field::new("customer", FieldKind::Text),
            Field::choice("owner", ["kim", "lee"]),
        ],
    };
    let fields = form.resolve(Inference::ClosedChoices).unwrap();
    let mut intake = Engine::new("intake", fields, engine::Tune::default()).unwrap();
    // Eight records: Acme's and Beta's first are unseen, so six of the seven lookups find a value — short of ten.
    let records = alternating(&intake, 8);
    let report = intake.tune(&records).report[0].clone();
    assert_eq!(report.lookups, 7);
    assert_eq!((report.key, report.closest), (None, None));
    assert!(report.candidates < engine::Tune::default().minimum_answered);
    assert_eq!(report.candidates, 6);
    assert_eq!(report.effective_answered, 6.0);

    // Ten candidates, the last a check drawn one time in twenty: it stands for twenty records, so together they are
    // worth about two answers (29² ÷ 409), not the ten the count would say.
    let mut records = alternating(&intake, 11);
    let values = saved(&[("customer", "Beta"), ("owner", "lee")]);
    let mut draft = Draft::new();
    draft.hold("owner", 0.05);
    let settled = draft.settle(["owner"], &values, SettledBy::Person);
    records.push(engine::record(
        "check",
        intake.fields(),
        &values,
        &settled,
        11,
    ));
    let report = intake.tune(&records).report[0].clone();
    assert_eq!((report.candidates, report.checks), (10, 1));
    assert_eq!((report.key, report.closest), (None, None));
    assert!((report.effective_answered - 841.0 / 409.0).abs() < 1e-9);

    // Past the minimum, the count stays: every answered lookup is among them.
    let records = alternating(&intake, 40);
    let report = intake.tune(&records).report[0].clone();
    let key = report.key.expect("the records back each owner");
    assert!(key.answered <= report.candidates && report.candidates <= report.lookups);
}

#[test]
fn a_field_held_back_by_a_value_not_to_miss_says_so() {
    let shown = |must_catch: &[&str]| {
        let mut owner = Field::choice("owner", ["kim", "lee"]);
        owner.must_catch = must_catch.iter().map(|v| v.to_string()).collect();
        let form = Form {
            fields: vec![Field::new("customer", FieldKind::Text), owner],
        };
        let fields = form.resolve(Inference::ClosedChoices).unwrap();
        let mut intake = Engine::new("intake", fields, engine::Tune::default()).unwrap();
        // Acme's owner is kim, but for one record that was lee's.
        let history: Vec<_> = (0..40)
            .map(|i| {
                let owner = if i == 20 { "lee" } else { "kim" };
                let values = saved(&[("customer", "Acme"), ("owner", owner)]);
                let settled = Draft::new().settle(["owner"], &values, SettledBy::Person);
                engine::record(&format!("r{i}"), intake.fields(), &values, &settled, i)
            })
            .collect();
        let catching = intake.tune(&history).report[0].catching;
        assert_eq!(catching.is_some(), !must_catch.is_empty());
        // One key field: the choice of keys lets nothing through that every field would hold back.
        assert!(catching.is_none_or(|c| c.missed == c.missed_by_all_fields && c.released == 0.0));
        let typed = saved(&[("customer", "Acme")]);
        intake
            .propose("new", &typed, &BTreeMap::new())
            .unwrap()
            .remove(0)
    };

    // Nothing named as not to miss: the records back kim.
    assert_eq!(
        shown(&[]).suggestion.map(|s| s.value).as_deref(),
        Some("kim")
    );
    // Lee must not be missed: nothing is shown, and the reason is that, not doubt.
    let held = shown(&["lee"]);
    assert_eq!(held.suggestion, None);
    assert_eq!(held.abstain, Some(lowline::Abstain::MustCatch));
}
