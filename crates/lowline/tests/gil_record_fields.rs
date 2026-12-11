//! What a settled record carries beyond how each field was settled: the answer in view with its layer and promise, the
//! time each field took, who settled it, the order its values arrived in, its batch and the form's version.
#![cfg(all(feature = "gil", feature = "serde"))]

use std::collections::BTreeMap;

use lowline::gil::Engine;
use lowline::{
    Audit, Draft, Field, FieldKind, FieldValue, Form, Inference, SettledBy, gil as engine,
};

fn saved(pairs: &[(&str, &str)]) -> BTreeMap<String, FieldValue> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), FieldValue::from(*v)))
        .collect()
}

/// An engine for a customer and its owner, with forty settled records and its thresholds chosen.
fn intake() -> Engine {
    let form = Form {
        fields: vec![
            Field::new("customer", FieldKind::Text),
            Field::choice("owner", ["kim", "lee"]),
        ],
    };
    let fields = form.resolve(Inference::ClosedChoices).unwrap();
    let mut intake = Engine::new("intake", fields, engine::Tune::default())
        .unwrap()
        .with_form_version("owners-2");
    let history: Vec<gil::schema::Record> = (0..40)
        .map(|n| {
            let (customer, owner) = if n % 2 == 0 {
                ("Acme", "kim")
            } else {
                ("Beta", "lee")
            };
            let values = saved(&[("customer", customer), ("owner", owner)]);
            let settled = Draft::new().settle(["owner"], &values, SettledBy::Person);
            engine::record(&format!("h{n}"), intake.fields(), &values, &settled, n)
        })
        .collect();
    intake.tune(&history);
    intake
}

#[test]
fn a_person_taking_an_answer_leaves_what_was_in_view_and_what_the_draft_reported() {
    let mut intake = intake();
    let typed = saved(&[("customer", "Acme")]);
    let shown = intake.propose("new", &typed, &BTreeMap::new()).unwrap();
    let proposal = &shown[0];
    assert_eq!(proposal.suggestion.as_ref().unwrap().value, "kim");

    let mut draft = Draft::new();
    draft.open_at(1_000);
    draft.arrived("customer");
    draft.reach("owner", 4_000);
    assert!(draft.show_proposed(proposal));
    draft.reach("owner", 4_500); // only the first report counts
    draft.arrived("owner");
    draft.save_at(6_500);
    draft.settled_by("person-7");
    draft.in_batch("import-3");

    let values = saved(&[("customer", "Acme"), ("owner", "kim")]);
    let stored = intake
        .settle("new", &values, &draft, SettledBy::Person, 40)
        .unwrap();

    assert_eq!(stored.suggested["owner"], "kim");
    assert_eq!(stored.sources["owner"], gil::decider::Source::KeyMemory);
    assert_eq!(stored.promises.get("owner"), proposal.promise.as_ref());
    assert_eq!(stored.settle_ms["owner"], 2_500);
    assert_eq!(stored.open_ms, Some(5_500));
    assert_eq!(stored.settled_by["owner"], "person-7");
    assert_eq!(
        stored.arrival.as_deref(),
        Some(&["customer".to_owned(), "owner".to_owned()][..])
    );
    assert_eq!(stored.batch.as_deref(), Some("import-3"));
    assert_eq!(stored.form_version.as_deref(), Some("owners-2"));

    // The engine counts what the stored lines say, without their content.
    let counted = intake.usage(std::slice::from_ref(&stored));
    assert_eq!(
        (
            counted["owner"].decisions,
            counted["owner"].answered,
            counted["owner"].accepted
        ),
        (1, 1, 1)
    );

    // Gil counts the line it is handed back the same as the decision the engine would have built.
    let from_line = gil::usage::usage(intake.schema(), std::slice::from_ref(&stored));
    let settlements = draft.settle(["owner"], &values, SettledBy::Person);
    let from_decision = gil::usage::usage(
        intake.schema(),
        &[engine::decision(proposal, settlements.first())],
    );
    assert_eq!(
        (
            from_line["owner"].answered,
            from_line["owner"].accepted,
            from_line["owner"].promised
        ),
        (
            from_decision["owner"].answered,
            from_decision["owner"].accepted,
            from_decision["owner"].promised
        )
    );
}

#[test]
fn a_draft_that_reported_nothing_adds_nothing_to_the_line() {
    let mut intake = intake();
    let values = saved(&[("customer", "Acme"), ("owner", "lee")]);
    let stored = intake
        .settle("plain", &values, &Draft::new(), SettledBy::Person, 41)
        .unwrap();
    assert!(stored.suggested.is_empty() && stored.sources.is_empty() && stored.promises.is_empty());
    assert!(stored.settle_ms.is_empty() && stored.settled_by.is_empty());
    assert_eq!(
        (stored.open_ms, stored.arrival, stored.batch),
        (None, None, None)
    );
}

#[test]
fn a_show_without_a_layer_writes_no_layer() {
    let mut intake = intake();
    let mut draft = Draft::new();
    draft.show("owner", lowline::Suggestion::new("kim"));
    let values = saved(&[("customer", "Acme"), ("owner", "kim")]);
    let stored = intake
        .settle("old-host", &values, &draft, SettledBy::Person, 42)
        .unwrap();
    assert_eq!(stored.suggested["owner"], "kim");
    assert!(stored.sources.is_empty() && stored.promises.is_empty());
}

#[test]
fn a_check_keeps_the_answer_the_person_was_not_shown() {
    let mut intake = intake();
    let typed = saved(&[("customer", "Acme")]);
    let shown = intake.propose("chk", &typed, &BTreeMap::new()).unwrap();
    let proposal = &shown[0];

    let mut draft = Draft::new();
    assert!(draft.hold_proposed(proposal, 0.25));
    draft.reach("owner", 100);
    draft.save_at(900);
    draft.settled_by("person-2");
    let values = saved(&[("customer", "Acme"), ("owner", "kim")]);
    let stored = intake
        .settle("chk", &values, &draft, SettledBy::Person, 43)
        .unwrap();

    assert_eq!(
        stored.settlements["owner"],
        gil::schema::SettlementKind::Check
    );
    assert_eq!(stored.probabilities["owner"], 0.25);
    assert_eq!(stored.suggested["owner"], "kim");
    assert_eq!(stored.sources["owner"], gil::decider::Source::KeyMemory);
    assert_eq!(stored.settle_ms["owner"], 800);

    let counts = gil::usage::usage(intake.schema(), &[stored]);
    let owner = &counts["owner"];
    assert_eq!((owner.checked, owner.checked_right), (1, 1));
    assert_eq!(owner.judged_weight, 4.0);
}

#[test]
fn the_application_settling_on_its_own_names_nobody_and_shows_nothing() {
    let mut intake = intake();
    let mut draft = Draft::new();
    draft.settled_by("importer");
    draft.in_batch("file-9");
    let values = saved(&[("customer", "Beta"), ("owner", "lee")]);
    let stored = intake
        .settle("imp", &values, &draft, SettledBy::Application, 44)
        .unwrap();
    assert!(stored.suggested.is_empty() && stored.settled_by.is_empty());
    assert_eq!(stored.batch.as_deref(), Some("file-9"));
}

#[test]
fn the_draft_reads_and_writes_the_new_parts_and_leaves_them_out_when_empty() {
    assert_eq!(
        serde_json::to_value(Draft::new()).unwrap(),
        serde_json::json!({ "opened": {}, "fields": {} })
    );
    let mut draft = Draft::new();
    draft.open_at(1);
    draft.save_at(9);
    draft.reach("owner", 3);
    draft.arrived("owner");
    draft.settled_by("p");
    draft.in_batch("b");
    let json = serde_json::to_value(&draft).unwrap();
    assert_eq!(json["opened_at"], 1);
    assert_eq!(json["saved_at"], 9);
    assert_eq!(json["fields"]["owner"]["at"], 3);
    assert_eq!(json["arrival"], serde_json::json!(["owner"]));
    assert_eq!(
        (json["by"].as_str(), json["batch"].as_str()),
        (Some("p"), Some("b"))
    );
    let back: Draft = serde_json::from_value(json).unwrap();
    assert_eq!(back, draft);
}

#[test]
fn a_record_drawn_for_audit_is_settled_again_by_another_person_as_checks() {
    let audit = Audit { rate: 0.1 };
    assert_eq!(audit.draw(0.05), Some(0.1));
    assert_eq!(audit.draw(0.1), None);
    assert_eq!(Audit::default().draw(0.0), None);

    let mut intake = intake();
    let values = saved(&[("customer", "Acme"), ("owner", "kim")]);
    let first = intake
        .settle(
            "a-1",
            &values,
            &{
                let mut d = Draft::new();
                d.settled_by("person-1");
                d
            },
            SettledBy::Person,
            50,
        )
        .unwrap();
    assert_eq!(first.settled_by["owner"], "person-1");

    // Drawn: the record is opened with nothing, the decider's answer held back, and a second person settles it.
    let q = audit.draw(0.01).unwrap();
    let proposal = intake
        .propose("a-1", &saved(&[("customer", "Acme")]), &BTreeMap::new())
        .unwrap()
        .remove(0);
    let mut again = Draft::new();
    assert!(again.hold_proposed(&proposal, q));
    again.settled_by("person-2");
    let second = intake
        .settle("a-1", &values, &again, SettledBy::Person, 99)
        .unwrap();

    assert_eq!(second.id, first.id);
    assert!(second.settled_at > first.settled_at);
    assert_eq!(
        second.settlements["owner"],
        gil::schema::SettlementKind::Check
    );
    assert_eq!(second.probabilities["owner"], 0.1);
    assert_eq!(second.settled_by["owner"], "person-2");
    assert_eq!(second.suggested["owner"], "kim");
    let owner = &gil::usage::usage(intake.schema(), &[first, second])["owner"];
    assert_eq!((owner.checked, owner.checked_right), (1, 1));
}

#[test]
fn a_record_made_elsewhere_carries_what_the_draft_reported_without_the_form_version() {
    let mut intake = intake();
    let typed = saved(&[("customer", "Acme")]);
    let shown = intake
        .propose("elsewhere", &typed, &BTreeMap::new())
        .unwrap();
    let proposal = &shown[0];

    let mut draft = Draft::new();
    draft.reach("owner", 4_000);
    assert!(draft.show_proposed(proposal));
    draft.save_at(6_500);

    let values = saved(&[("customer", "Acme"), ("owner", "kim")]);
    let settled = BTreeMap::from([("owner".to_owned(), lowline::SettlementKind::Accept)]);
    let made = intake
        .record(
            "elsewhere",
            &values,
            &settled,
            &BTreeMap::new(),
            Some(&draft),
            40,
        )
        .unwrap();
    assert_eq!(intake.settled(), 40, "nothing is learned");

    assert_eq!(made.suggested["owner"], "kim");
    assert_eq!(made.sources["owner"], gil::decider::Source::KeyMemory);
    assert_eq!(made.promises.get("owner"), proposal.promise.as_ref());
    assert_eq!(made.settle_ms["owner"], 2_500);
    assert_eq!(made.form_version, None);

    // The same draft settled by the engine gives the same line, but for the version.
    let settled_here = intake
        .settle("elsewhere", &values, &draft, SettledBy::Person, 40)
        .unwrap();
    let mut without_version = settled_here.clone();
    without_version.form_version = None;
    assert_eq!(
        serde_json::to_value(&made).unwrap(),
        serde_json::to_value(&without_version).unwrap()
    );

    // Without a draft the line is what it was.
    let plain = intake
        .record("plain", &values, &settled, &BTreeMap::new(), None, 41)
        .unwrap();
    assert!(plain.suggested.is_empty() && plain.sources.is_empty() && plain.promises.is_empty());
}

#[test]
fn the_hosts_attestation_replaces_who_settled_the_batch_and_the_checks_a_draft_reports() {
    let mut intake = intake();
    let typed = saved(&[("customer", "Acme")]);
    let shown = intake.propose("new", &typed, &BTreeMap::new()).unwrap();
    let proposal = &shown[0];

    // The form says it showed the answer, and who settled; the host says it drew the field for a check.
    let mut draft = Draft::new();
    assert!(draft.show_proposed(proposal));
    draft.settled_by("screen-1");
    draft.in_batch("screen-batch");
    draft
        .attest(&lowline::Attestation {
            by: Some("server-9".to_owned()),
            batch: None,
            held: BTreeMap::from([("owner".to_owned(), 0.05)]),
        })
        .unwrap();

    let values = saved(&[("customer", "Acme"), ("owner", "lee")]);
    let stored = intake
        .settle("new", &values, &draft, SettledBy::Person, 40)
        .unwrap();
    assert_eq!(
        stored.settlements["owner"],
        gil::schema::SettlementKind::Check
    );
    assert_eq!(stored.probabilities["owner"], 0.05);
    // The answer the form reported is the one the host's draw held back.
    assert_eq!(stored.suggested["owner"], "kim");
    assert_eq!(stored.settled_by["owner"], "server-9");
    assert_eq!(stored.batch, None);

    // A check the form reported and the host did not draw is no check.
    let mut held = Draft::new();
    held.hold_proposed(proposal, 0.05);
    held.attest(&lowline::Attestation::default()).unwrap();
    assert_eq!(held.held("owner"), None);
    assert_eq!(held.in_view("owner"), None);

    // A draw that is no probability is refused and the draft is left as it was.
    let mut kept = Draft::new();
    kept.settled_by("screen-1");
    let refused = kept.attest(&lowline::Attestation {
        held: BTreeMap::from([("owner".to_owned(), 0.0)]),
        ..Default::default()
    });
    assert!(refused.is_err());
    assert_eq!(kept.by(), Some("screen-1"));
}

#[test]
fn the_hosts_attestation_names_only_fields_the_form_decides() {
    let intake = intake();

    // A field the form does not have, or has but does not decide, is refused — it would otherwise be dropped without
    // a trace, and a typo would turn the check the host believes it drew into a record without one. The draft is left
    // as it was.
    for name in ["nope", "customer"] {
        let mut draft = Draft::new();
        draft.settled_by("screen-1");
        let refused = intake
            .attest(
                &mut draft,
                &lowline::Attestation {
                    by: Some("server-9".to_owned()),
                    batch: Some("b".to_owned()),
                    held: BTreeMap::from([(name.to_owned(), 0.5)]),
                },
            )
            .unwrap_err();
        assert!(
            refused.field == *name
                && refused.record.is_none()
                && refused.reason == lowline::gil::RefusedReason::NotDecided,
            "{refused}"
        );
        assert_eq!(draft.by(), Some("screen-1"), "{name}");
        assert_eq!(draft.held(name), None, "{name}");
    }

    // Not a number is no probability, and the form's decided field takes a real one.
    let mut draft = Draft::new();
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let attested = lowline::Attestation {
            held: BTreeMap::from([("owner".to_owned(), bad)]),
            ..Default::default()
        };
        assert!(intake.attest(&mut draft, &attested).is_err(), "{bad}");
    }
    let attested = lowline::Attestation {
        by: Some("server-9".to_owned()),
        held: BTreeMap::from([("owner".to_owned(), 0.05)]),
        ..Default::default()
    };
    intake.attest(&mut draft, &attested).unwrap();
    assert_eq!(draft.held("owner"), Some(0.05));
    assert_eq!(draft.by(), Some("server-9"));
}

#[test]
fn whether_the_promise_was_displayed_rides_on_the_line_for_an_answer_shown() {
    let mut intake = intake();
    let typed = saved(&[("customer", "Acme")]);
    let proposal = intake.propose("shown", &typed, &BTreeMap::new()).unwrap()[0].clone();
    assert!(
        proposal.promise.is_some(),
        "the owner's answer carries a promise"
    );

    let drawn = lowline::PromiseDisplay { rate: 0.5 }
        .draw(&proposal, 0.75)
        .unwrap();
    assert_eq!(
        drawn,
        lowline::PromiseShown {
            shown: false,
            probability: 0.5
        }
    );
    let mut draft = Draft::new();
    assert!(
        !draft.show_promise("owner", drawn),
        "nothing is shown yet, so there is no promise to display"
    );
    assert!(draft.show_proposed(&proposal));
    let impossible = lowline::PromiseShown {
        shown: true,
        probability: 0.0,
    };
    assert!(!draft.show_promise("owner", impossible));
    assert_eq!(draft.promise_shown("owner"), None);
    assert!(draft.show_promise("owner", drawn));

    let values = saved(&[("customer", "Acme"), ("owner", "lee")]);
    let stored = intake
        .settle("shown", &values, &draft, SettledBy::Person, 43)
        .unwrap();
    assert_eq!(
        stored.promise_shown.get("owner"),
        Some(&gil::schema::PromiseShown {
            shown: false,
            probability: 0.5
        })
    );

    // The line Gil reads back says the same.
    let line = serde_json::to_string(&stored).unwrap();
    let read: gil::schema::Record = serde_json::from_str(&line).unwrap();
    assert_eq!(read.promise_shown, stored.promise_shown);
}

#[test]
fn a_check_and_another_suggestion_leave_no_word_on_the_promise() {
    let mut intake = intake();
    let typed = saved(&[("customer", "Acme")]);
    let proposal = intake.propose("checked", &typed, &BTreeMap::new()).unwrap()[0].clone();

    // Shown with its promise displayed, then the host's word makes it a check: the answer was not displayed at all.
    let mut draft = Draft::new();
    draft.show_proposed(&proposal);
    draft.show_promise("owner", lowline::PromiseShown::always());
    intake
        .attest(
            &mut draft,
            &lowline::Attestation {
                held: BTreeMap::from([("owner".to_owned(), 0.25)]),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(draft.promise_shown("owner"), None);
    let values = saved(&[("customer", "Acme"), ("owner", "kim")]);
    let stored = intake
        .settle("checked", &values, &draft, SettledBy::Person, 44)
        .unwrap();
    assert!(stored.promise_shown.is_empty());

    // The same suggestion shown again keeps the report; another one drops it.
    let mut draft = Draft::new();
    draft.show_proposed(&proposal);
    draft.show_promise("owner", lowline::PromiseShown::never());
    draft.show_proposed(&proposal);
    assert_eq!(
        draft.promise_shown("owner"),
        Some(lowline::PromiseShown::never())
    );
    draft.show("owner", lowline::Suggestion::new("lee"));
    assert_eq!(draft.promise_shown("owner"), None);
}

#[test]
fn the_draw_answers_only_for_a_promise_to_display() {
    let intake = intake();
    let typed = saved(&[("customer", "Acme")]);
    let proposal = intake.propose("draw", &typed, &BTreeMap::new()).unwrap()[0].clone();
    let display = lowline::PromiseDisplay { rate: 0.25 };
    assert_eq!(
        display.draw(&proposal, 0.1),
        lowline::PromiseShown::new(true, 0.25)
    );
    assert_eq!(
        display.draw(&proposal, 0.25),
        lowline::PromiseShown::new(false, 0.25)
    );
    assert_eq!(
        lowline::PromiseDisplay { rate: 1.0 }.draw(&proposal, 0.99),
        Some(lowline::PromiseShown::always())
    );
    assert_eq!(
        lowline::PromiseDisplay { rate: 0.0 }.draw(&proposal, 0.0),
        Some(lowline::PromiseShown::never())
    );
    assert_eq!(
        lowline::PromiseDisplay { rate: 1.5 }.draw(&proposal, 0.0),
        None
    );

    let unpromised = lowline::Proposal {
        promise: None,
        ..proposal.clone()
    };
    assert_eq!(display.draw(&unpromised, 0.0), None);
    let elsewhere = lowline::Proposal {
        suggestion: Some(lowline::Suggestion::other("kim")),
        ..proposal
    };
    assert_eq!(display.draw(&elsewhere, 0.0), None);
}

#[test]
fn a_draft_from_the_page_refuses_a_draw_its_probability_rules_out() {
    let read = |json: &str| serde_json::from_str::<Draft>(json);
    assert!(
        read(r#"{"fields":{"owner":{"shown":{"value":"kim"},"promise_shown":{"shown":true,"probability":0.5}}}}"#)
            .is_ok()
    );
    for impossible in [
        r#"{"fields":{"owner":{"shown":{"value":"kim"},"promise_shown":{"shown":true,"probability":0}}}}"#,
        r#"{"fields":{"owner":{"shown":{"value":"kim"},"promise_shown":{"shown":false,"probability":1}}}}"#,
        r#"{"fields":{"owner":{"shown":{"value":"kim"},"promise_shown":{"shown":true,"probability":1.5}}}}"#,
        r#"{"fields":{"owner":{"held":0}}}"#,
        r#"{"fields":{"owner":{"held":1.5}}}"#,
        r#"{"fields":{"owner":{"held":-0.25}}}"#,
    ] {
        assert!(read(impossible).is_err(), "{impossible}");
    }
    assert!(read(r#"{"fields":{"owner":{"held":0.05}}}"#).is_ok());
    assert!(read(r#"{"fields":{"owner":{"held":null}}}"#).is_ok());
}
