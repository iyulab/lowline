//! The C ABI drives one form's round as a .NET host would — every input as JSON text, every result through the
//! caller's buffer — and it answers as the engine does. Also: a refusal comes back as a status and a message before
//! anything changes, and a malformed call never reaches the engine.

use std::ptr;

use lowline::{Draft, Suggestion};
use lowline_native::*;
use serde_json::{Value, json};

fn s(text: &str) -> LowlineStr {
    LowlineStr {
        ptr: text.as_ptr(),
        len: text.len(),
    }
}

const NONE: LowlineStr = LowlineStr {
    ptr: ptr::null(),
    len: 0,
};

fn copied(copy: unsafe extern "C" fn(*mut u8, usize) -> usize) -> String {
    let len = unsafe { copy(ptr::null_mut(), 0) };
    let mut buffer = vec![0u8; len];
    assert_eq!(unsafe { copy(buffer.as_mut_ptr(), buffer.len()) }, len);
    String::from_utf8(buffer).unwrap()
}

fn last_error() -> String {
    copied(lowline_last_error)
}

fn ok(status: i32) {
    assert_eq!(status, LOWLINE_OK, "{}", last_error());
    assert_eq!(last_error(), "");
}

/// The result of the call just made, read as the length it wrote says.
fn result(len: usize) -> Value {
    let text = copied(lowline_last_result);
    assert_eq!(text.len(), len);
    serde_json::from_str(&text).unwrap()
}

const DEFINITION: &str = r#"{
    "name": "intake",
    "form": { "fields": [
        { "name": "customer", "kind": "text" },
        { "name": "owner", "kind": "choice", "choices": ["kim", "lee"] }
    ] }
}"#;

fn engine() -> *mut LowlineEngine {
    let mut engine = ptr::null_mut();
    ok(unsafe { lowline_engine_new(s(DEFINITION), &mut engine) });
    assert!(!engine.is_null());
    engine
}

/// `n` stored records, settled by a person with nothing in view — Acme's owner kim, Beta's lee — as JSON lines, made
/// through the ABI itself.
fn stored(n: i64) -> String {
    let maker = engine();
    let mut lines = String::new();
    for i in 0..n {
        let (customer, owner) = if i % 2 == 0 {
            ("Acme", "kim")
        } else {
            ("Beta", "lee")
        };
        let saved = json!({ "customer": customer, "owner": owner }).to_string();
        let mut len = 0;
        ok(unsafe {
            lowline_engine_settle(
                maker,
                s(&format!("r{i}")),
                s(&saved),
                NONE,
                NONE,
                LOWLINE_SETTLED_BY_PERSON,
                i,
                &mut len,
            )
        });
        lines.push_str(&copied(lowline_last_result));
        lines.push('\n');
    }
    unsafe { lowline_engine_free(maker) };
    lines
}

fn propose(engine: *const LowlineEngine, values: &Value, allowed: &str) -> Value {
    let mut len = 0;
    ok(unsafe {
        lowline_engine_propose(
            engine,
            s("new"),
            s(&values.to_string()),
            s(allowed),
            &mut len,
        )
    });
    result(len)
}

fn propose_field(engine: *const LowlineEngine, values: &Value, field: &str, typed: &str) -> Value {
    let mut len = 0;
    ok(unsafe {
        lowline_engine_propose_field(
            engine,
            s("new"),
            s(&values.to_string()),
            NONE,
            s(field),
            s(typed),
            &mut len,
        )
    });
    result(len)
}

#[test]
fn a_host_round_through_the_abi() {
    assert_eq!(lowline_abi_version(), LOWLINE_ABI_VERSION);
    let records = stored(40);
    let engine = engine();

    // Start-up: the stored records, no tuning yet — so it is chosen and handed back to store.
    ok(unsafe { lowline_engine_learn(engine, s(&records)) });
    assert_eq!(unsafe { lowline_engine_settled(engine) }, 40);
    // A record deleted since is forgotten, and learned again as it was.
    ok(unsafe { lowline_engine_forget(engine, s(r#"["r0", "never-learned"]"#)) });
    assert_eq!(unsafe { lowline_engine_settled(engine) }, 39);
    assert_eq!(
        unsafe { lowline_engine_forget(engine, s("r0")) },
        LOWLINE_INVALID_INPUT,
        "ids are a JSON array"
    );
    ok(unsafe { lowline_engine_learn(engine, s(&records)) });
    assert_eq!(unsafe { lowline_engine_settled(engine) }, 40);
    ok(unsafe { lowline_engine_restore(engine, NONE) });
    let mut len = 0;
    ok(unsafe { lowline_engine_stale(engine, &mut len) });
    assert_eq!(result(len), json!("untuned"));
    ok(unsafe { lowline_engine_tune(engine, s(&records), &mut len) });
    let tuning = result(len);
    assert_eq!(tuning["tuning"]["settled"], 40);
    assert_eq!(tuning["report"][0]["field"], "owner");
    ok(unsafe { lowline_engine_stale(engine, &mut len) });
    assert_eq!(result(len), Value::Null);

    ok(unsafe { lowline_engine_report(engine, &mut len) });
    let report = result(len);
    assert_eq!(report[0]["field"], "owner");
    assert!(report[0]["key"]["precision"].as_f64().unwrap() >= 0.8);
    // How many lookups found a value at any score: at least those the key answered, at most the lookups.
    let candidates = report[0]["candidates"].as_u64().unwrap();
    assert!(report[0]["key"]["answered"].as_u64().unwrap() <= candidates);
    assert!(candidates <= report[0]["lookups"].as_u64().unwrap());
    // Without checks every answer weighs the same: they are worth their count.
    let effective = report[0]["effectiveAnswered"].as_f64().unwrap();
    assert!((effective - candidates as f64).abs() < 1e-9);

    // A tuning stored before the replays were kept with it is chosen again, as one never chosen.
    let older = crate::engine();
    ok(unsafe { lowline_engine_learn(older, s(&records)) });
    ok(unsafe { lowline_engine_restore(older, s(&tuning["tuning"].to_string())) });
    ok(unsafe { lowline_engine_stale(older, &mut len) });
    assert_eq!(result(len), json!("untuned"));

    // So is one a later engine stored with something this one does not know, put back over one that stands.
    let mut later = tuning.clone();
    later["tuning"]["added_later"] = json!({ "a": 1 });
    ok(unsafe { lowline_engine_restore(older, s(&tuning.to_string())) });
    ok(unsafe { lowline_engine_stale(older, &mut len) });
    assert_eq!(result(len), Value::Null);
    ok(unsafe { lowline_engine_restore(older, s(&later.to_string())) });
    ok(unsafe { lowline_engine_stale(older, &mut len) });
    assert_eq!(result(len), json!("untuned"));
    // Text that is no tuning is the host's mistake, and is refused.
    for wrong in ["{", "[]", "1", r#"{"records":[]}"#] {
        assert_eq!(
            unsafe { lowline_engine_restore(older, s(wrong)) },
            LOWLINE_INVALID_INPUT,
            "{wrong}"
        );
        assert!(last_error().starts_with("tuning does not read"));
    }
    unsafe { lowline_engine_free(older) };

    // A record being written: the owner is suggested, and the host may put it in.
    let shown = propose(engine, &json!({ "customer": "Beta" }), "");
    assert_eq!(shown[0]["field"], "owner");
    assert_eq!(shown[0]["suggestion"]["value"], "lee");
    assert_eq!(shown[0]["prefill"], true);
    // Not for a person who may pick only kim.
    let kim_only = propose(
        engine,
        &json!({ "customer": "Beta" }),
        r#"{"owner":["kim"]}"#,
    );
    assert_eq!(kim_only[0]["suggestion"], Value::Null);
    assert_eq!(kim_only[0]["abstain"], "not-allowed");

    // One field asked for alone, and while a person types into it: a choice field answers nothing while typed into.
    let one = propose_field(engine, &json!({ "customer": "Beta" }), "owner", "");
    assert_eq!(one["suggestion"]["value"], "lee");
    let typed = propose_field(engine, &json!({ "customer": "Beta" }), "owner", "l");
    assert_eq!(typed["abstain"], "unsure");
    assert_eq!(
        propose_field(engine, &json!({ "customer": "Beta" }), "customer", ""),
        Value::Null
    );

    // The person takes it and saves: the record to store says the value was accepted.
    let mut draft = Draft::new();
    draft.show("owner", Suggestion::new("lee"));
    let draft = serde_json::to_string(&draft).unwrap();
    let saved = json!({ "customer": "Beta", "owner": "lee" }).to_string();
    ok(unsafe {
        lowline_engine_settle(
            engine,
            s("new"),
            s(&saved),
            s(&draft),
            NONE,
            LOWLINE_SETTLED_BY_PERSON,
            40,
            &mut len,
        )
    });
    let record = copied(lowline_last_result);
    let read: Value = serde_json::from_str(&record).unwrap();
    assert_eq!(read["id"], "new");
    assert_eq!(read["settlements"]["owner"], "Accept");
    assert_eq!(unsafe { lowline_engine_settled(engine) }, 41);

    // Chosen on a worker while proposals go on: the engine is left as it was until the host restores the result.
    let all = format!(
        "{records}{record}
"
    );
    ok(unsafe { lowline_engine_choose(engine, s(&all), &mut len) });
    let chosen = result(len);
    assert_eq!(chosen["tuning"]["settled"], 41);
    ok(unsafe { lowline_engine_stale(engine, &mut len) });
    assert_eq!(
        result(len),
        Value::Null,
        "41 is less than a tenth more than 40"
    );
    ok(unsafe { lowline_engine_restore(engine, s(&chosen.to_string())) });

    // Started again from storage — the records with the new one, then the tuning — it answers the same.
    let restarted = self::engine();
    let all = format!("{records}{record}\n");
    ok(unsafe { lowline_engine_learn(restarted, s(&all)) });
    ok(unsafe { lowline_engine_restore(restarted, s(&tuning.to_string())) });
    ok(unsafe { lowline_engine_stale(restarted, &mut len) });
    assert_eq!(result(len), Value::Null);
    assert_eq!(
        propose(restarted, &json!({ "customer": "Beta" }), ""),
        shown
    );

    unsafe {
        lowline_engine_free(engine);
        lowline_engine_free(restarted);
        lowline_engine_free(ptr::null_mut());
    }
}

#[test]
fn a_form_written_in_formdown_reads_from_its_schema() {
    let definition = json!({
        "name": "intake",
        "formdown": {
            "customer": { "type": "text" },
            "owner": { "type": "select", "options": [{ "value": "kim" }, { "value": "lee" }] }
        }
    })
    .to_string();
    let mut engine = ptr::null_mut();
    ok(unsafe { lowline_engine_new(s(&definition), &mut engine) });
    let shown = propose(engine, &json!({ "customer": "Acme" }), "");
    assert_eq!(shown[0]["field"], "owner");
    // No record yet: the decider asks for a judgement from outside the records, and says what it would read.
    assert_eq!(shown[0]["abstain"], "needs-judgement");
    assert_eq!(shown[0]["asks"], json!([["customer", "Acme"]]));
    unsafe { lowline_engine_free(engine) };
}

#[test]
fn refusals_come_back_as_a_status_and_a_message_before_anything_changes() {
    let mut out = ptr::null_mut();
    assert_eq!(
        unsafe { lowline_engine_new(s("{"), &mut out) },
        LOWLINE_INVALID_INPUT
    );
    assert!(last_error().starts_with("definition does not read"));
    assert!(out.is_null());
    let no_decided = r#"{"name":"x","form":{"fields":[{"name":"note","kind":"text"}]}}"#;
    assert_eq!(
        unsafe { lowline_engine_new(s(no_decided), &mut out) },
        LOWLINE_INVALID_INPUT
    );
    assert!(!last_error().is_empty());
    let both = r#"{"name":"x","form":{"fields":[]},"formdown":{}}"#;
    assert_eq!(
        unsafe { lowline_engine_new(s(both), &mut out) },
        LOWLINE_INVALID_INPUT
    );
    assert!(out.is_null());

    let engine = engine();
    let foreign = r#"{"id":"r","settled_at":0,"values":{"colour":"red"}}"#;
    assert_eq!(
        unsafe { lowline_engine_learn(engine, s(foreign)) },
        LOWLINE_INVALID_INPUT
    );
    assert_eq!(
        last_error(),
        "record 'r' has a value for 'colour', which the form does not have"
    );
    assert_eq!(unsafe { lowline_engine_settled(engine) }, 0);
    let cut = "\n{\"id\":";
    assert_eq!(
        unsafe { lowline_engine_learn(engine, s(cut)) },
        LOWLINE_INVALID_INPUT
    );
    assert!(last_error().starts_with("record line 2 does not read"));
    // Refused, not broken: the engine still takes calls.
    ok(unsafe { lowline_engine_learn(engine, NONE) });
    unsafe { lowline_engine_free(engine) };
}

#[test]
fn a_malformed_call_never_reaches_the_engine() {
    assert_eq!(
        unsafe { lowline_engine_new(s(DEFINITION), ptr::null_mut()) },
        LOWLINE_INVALID_ARGUMENT
    );
    assert_eq!(last_error(), "out is null");
    assert_eq!(
        unsafe { lowline_engine_learn(ptr::null_mut(), NONE) },
        LOWLINE_INVALID_ARGUMENT
    );
    assert_eq!(last_error(), "engine is null");

    let engine = engine();
    let dangling = LowlineStr {
        ptr: ptr::null(),
        len: 3,
    };
    assert_eq!(
        unsafe { lowline_engine_learn(engine, dangling) },
        LOWLINE_INVALID_ARGUMENT
    );
    assert_eq!(last_error(), "records is null but its length is 3");
    let not_utf8 = [0xffu8, 0xfe];
    let bytes = LowlineStr {
        ptr: not_utf8.as_ptr(),
        len: 2,
    };
    assert_eq!(
        unsafe { lowline_engine_learn(engine, bytes) },
        LOWLINE_INVALID_ARGUMENT
    );
    assert_eq!(last_error(), "records is not UTF-8");
    let mut len = 0;
    assert_eq!(
        unsafe { lowline_engine_settle(engine, s("r"), s("{}"), NONE, NONE, 7, 0, &mut len) },
        LOWLINE_INVALID_ARGUMENT
    );
    assert_eq!(
        unsafe { lowline_engine_stale(engine, ptr::null_mut()) },
        LOWLINE_INVALID_ARGUMENT
    );
    assert_eq!(last_error(), "result_len is null");
    assert_eq!(unsafe { lowline_engine_settled(engine) }, 0);
    unsafe { lowline_engine_free(engine) };
}

#[test]
fn a_form_is_filled_from_what_the_host_model_said() {
    let engine = engine();
    let mut len = 0;
    let values = json!({ "customer": "Acme" }).to_string();
    ok(unsafe { lowline_engine_describe(engine, s(&values), s(r#"{"owner":["lee"]}"#), &mut len) });
    assert_eq!(
        result(len),
        json!([{ "name": "owner", "kind": "choice", "choices": ["lee"] }])
    );

    let answered = json!({ "owner": "lee", "customer": "Beta" }).to_string();
    ok(unsafe { lowline_engine_fill(engine, s(&values), NONE, s(&answered), &mut len) });
    let shown = result(len);
    assert_eq!(
        shown.as_array().unwrap().len(),
        1,
        "the customer already holds a value"
    );
    assert_eq!(
        shown[0]["suggestion"],
        json!({ "value": "lee", "origin": "other", "fit": "exact" })
    );
    assert_eq!(shown[0]["prefill"], false);

    let wrong = json!({ "owner": "park" }).to_string();
    ok(unsafe { lowline_engine_fill(engine, s(&values), NONE, s(&wrong), &mut len) });
    assert_eq!(result(len)[0]["abstain"], "not-a-choice");
    unsafe { lowline_engine_free(engine) };
}

#[test]
fn a_judgement_the_records_asked_for_is_offered_back() {
    let engine = engine();
    let mut len = 0;
    let values = json!({ "customer": "Gamma" }).to_string();
    ok(unsafe { lowline_engine_propose(engine, s("new"), s(&values), NONE, &mut len) });
    let asked = result(len);
    assert_eq!(asked[0]["abstain"], "needs-judgement");
    assert_eq!(asked[0]["asks"], json!([["customer", "Gamma"]]));

    let ranked = json!([{ "value": "lee", "probability": 0.8, "trusted": true }]).to_string();
    ok(unsafe {
        lowline_engine_offer(
            engine,
            s("new"),
            s(&values),
            NONE,
            s("owner"),
            s(&ranked),
            &mut len,
        )
    });
    let shown = result(len);
    assert_eq!(shown["suggestion"]["value"], "lee");
    assert_eq!(shown["suggestion"]["origin"], "decider");
    assert_eq!(shown["layer"], "judgement");

    ok(unsafe {
        lowline_engine_offer(
            engine,
            s("new"),
            s(&values),
            NONE,
            s("customer"),
            s("[]"),
            &mut len,
        )
    });
    assert_eq!(result(len), Value::Null);

    assert_eq!(
        unsafe {
            lowline_engine_offer(
                engine,
                s("new"),
                s(&values),
                NONE,
                s("owner"),
                s("{"),
                &mut len,
            )
        },
        LOWLINE_INVALID_INPUT
    );
    unsafe { lowline_engine_free(engine) };
}

#[test]
fn a_record_settled_elsewhere_is_made_into_the_line_to_store() {
    let engine = engine();
    let saved = json!({ "customer": "Acme", "owner": "kim" }).to_string();
    let mut len = 0;
    ok(unsafe {
        lowline_engine_record(
            engine,
            s("r1"),
            s(&saved),
            s(r#"{"owner":"Accept"}"#),
            s(""),
            s(""),
            7,
            &mut len,
        )
    });
    let line = copied(lowline_last_result);
    let read: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(read["settlements"]["owner"], "Accept");
    assert_eq!(read["settled_at"], 7);
    // Nothing was learned; the line is what learning reads.
    assert_eq!(unsafe { lowline_engine_settled(engine) }, 0);
    ok(unsafe { lowline_engine_learn(engine, s(&line)) });
    assert_eq!(unsafe { lowline_engine_settled(engine) }, 1);

    let status = unsafe {
        lowline_engine_record(
            engine,
            s("r2"),
            s(&saved),
            s(r#"{"customer":"Enter"}"#),
            s(""),
            s(""),
            8,
            &mut len,
        )
    };
    assert_ne!(status, LOWLINE_OK);
    assert!(last_error().contains("does not decide"), "{}", last_error());

    // A field held back for a check while the record was written, with the probability it was drawn with.
    ok(unsafe {
        lowline_engine_record(
            engine,
            s("r3"),
            s(&saved),
            s(""),
            s(r#"{"owner":0.05}"#),
            s(""),
            9,
            &mut len,
        )
    });
    let read: Value = serde_json::from_str(&copied(lowline_last_result)).unwrap();
    assert_eq!(read["settlements"]["owner"], "Check");
    assert_eq!(read["probabilities"]["owner"], 0.05);
    unsafe { lowline_engine_free(engine) };
}

#[test]
fn the_hosts_word_replaces_the_drafts_on_who_settled_and_what_was_checked() {
    let engine = engine();
    let saved = json!({ "customer": "Beta", "owner": "lee" }).to_string();
    // What the screen says of itself: who settled, the batch, and no check at all.
    let draft = json!({ "opened": {}, "fields": {}, "by": "screen-1", "batch": "screen-batch" })
        .to_string();
    let mut len = 0;

    // Left empty, the draft stands.
    ok(unsafe {
        lowline_engine_settle(
            engine,
            s("a"),
            s(&saved),
            s(&draft),
            NONE,
            LOWLINE_SETTLED_BY_PERSON,
            1,
            &mut len,
        )
    });
    let read: Value = serde_json::from_str(&copied(lowline_last_result)).unwrap();
    assert_eq!(read["settled_by"]["owner"], "screen-1");
    assert_eq!(read["batch"], "screen-batch");

    // Given, the host's word replaces the draft's: its settler, no batch, and its draw as the check.
    let attest = json!({ "by": "server-9", "held": { "owner": 0.05 } }).to_string();
    ok(unsafe {
        lowline_engine_settle(
            engine,
            s("b"),
            s(&saved),
            s(&draft),
            s(&attest),
            LOWLINE_SETTLED_BY_PERSON,
            2,
            &mut len,
        )
    });
    let read: Value = serde_json::from_str(&copied(lowline_last_result)).unwrap();
    assert_eq!(read["settled_by"]["owner"], "server-9");
    assert_eq!(read["batch"], Value::Null);
    assert_eq!(read["settlements"]["owner"], "Check");
    assert_eq!(read["probabilities"]["owner"], 0.05);

    // An attestation that names nothing says nothing: the draft's settler and batch are not kept.
    ok(unsafe {
        lowline_engine_settle(
            engine,
            s("c"),
            s(&saved),
            s(&draft),
            s("{}"),
            LOWLINE_SETTLED_BY_PERSON,
            3,
            &mut len,
        )
    });
    let read: Value = serde_json::from_str(&copied(lowline_last_result)).unwrap();
    assert_eq!(read["settled_by"], Value::Null);
    assert_eq!(read["batch"], Value::Null);

    // A draw that is no probability is refused, and nothing is learned.
    let learned = unsafe { lowline_engine_settled(engine) };
    let bad = json!({ "held": { "owner": 1.5 } }).to_string();
    let status = unsafe {
        lowline_engine_settle(
            engine,
            s("d"),
            s(&saved),
            s(&draft),
            s(&bad),
            LOWLINE_SETTLED_BY_PERSON,
            4,
            &mut len,
        )
    };
    assert_ne!(status, LOWLINE_OK);
    assert!(last_error().contains("probability"), "{}", last_error());
    assert_eq!(unsafe { lowline_engine_settled(engine) }, learned);

    // A draw for a field the form does not have, or does not decide, is refused too — a typo must not turn the check
    // the host believes it drew into a record without one — and nothing is learned.
    for (n, name) in ["nope", "customer"].into_iter().enumerate() {
        let typo = json!({ "held": { name: 0.5 } }).to_string();
        let status = unsafe {
            lowline_engine_settle(
                engine,
                s("e"),
                s(&saved),
                s(&draft),
                s(&typo),
                LOWLINE_SETTLED_BY_PERSON,
                5 + n as i64,
                &mut len,
            )
        };
        assert_ne!(status, LOWLINE_OK, "{name}");
        assert!(
            last_error().contains(name) && last_error().contains("does not decide"),
            "{}",
            last_error()
        );
        assert_eq!(unsafe { lowline_engine_settled(engine) }, learned);
    }
    unsafe { lowline_engine_free(engine) };
}

#[test]
fn a_prior_taken_from_one_engine_answers_another_until_its_own_thresholds_stand() {
    let mut len = 0;
    let elsewhere = engine();
    ok(unsafe { lowline_engine_tune(elsewhere, s(&stored(40)), &mut len) });
    ok(unsafe { lowline_engine_prior(elsewhere, s("owner"), s("40 sample records"), &mut len) });
    let prior = result(len);
    assert_eq!(prior["field"], "owner");
    assert_eq!(prior["promises"]["source"], "40 sample records");

    let fresh = engine();
    ok(unsafe { lowline_engine_prior(fresh, s("owner"), s("none"), &mut len) });
    assert_eq!(result(len), Value::Null, "no thresholds of its own to give");
    // A few records of its own — too few to choose thresholds on — and the prior to answer with meanwhile.
    ok(unsafe { lowline_engine_learn(fresh, s(&stored(4))) });
    ok(unsafe { lowline_engine_restore_prior(fresh, s(&prior.to_string()), &mut len) });
    assert_eq!(result(len), Value::Null, "put back");
    let shown = propose(fresh, &json!({ "customer": "Acme" }), "");
    assert_eq!(shown[0]["suggestion"]["value"], "kim");
    assert_eq!(shown[0]["prior"], "40 sample records");
    assert_eq!(shown[0]["promise"], prior["promises"]["key"]);
    ok(unsafe { lowline_engine_report(fresh, &mut len) });
    assert_eq!(result(len)[0]["prior"], prior["promises"]);

    // Its own forty records choose thresholds that stand: the prior is no longer used.
    ok(unsafe { lowline_engine_tune(fresh, s(&stored(40)), &mut len) });
    let shown = propose(fresh, &json!({ "customer": "Acme" }), "");
    assert!(shown[0].get("prior").is_none());

    let mut refused = prior.clone();
    refused["scale"] = json!(gil::tuning::SCALE + 1);
    ok(unsafe { lowline_engine_restore_prior(fresh, s(&refused.to_string()), &mut len) });
    let why = result(len);
    assert_eq!(why["kind"], "scale");
    assert_eq!(why["field"], "owner");
    assert_eq!(why["measured"], gil::tuning::SCALE + 1);
    assert_eq!(why["current"], gil::tuning::SCALE);

    let mut elsewhere_field = prior.clone();
    elsewhere_field["field"] = json!("customer");
    ok(unsafe { lowline_engine_restore_prior(fresh, s(&elsewhere_field.to_string()), &mut len) });
    assert_eq!(
        result(len),
        json!({ "kind": "notDecided", "field": "customer" })
    );

    assert_eq!(
        unsafe { lowline_engine_restore_prior(fresh, s("{\"field\": 1}"), &mut len) },
        LOWLINE_INVALID_INPUT,
        "a prior that does not read is a refused input"
    );

    unsafe {
        lowline_engine_free(elsewhere);
        lowline_engine_free(fresh);
    }
}

/// A form with a decided field that takes one value, one that takes several, and an observed field of each.
const PLACED: &str = r#"{
    "name": "placed",
    "form": { "fields": [
        { "name": "customer", "kind": "text" },
        { "name": "labels", "kind": "choice", "choices": ["x", "y"], "multiple": true, "role": "observed" },
        { "name": "owner", "kind": "choice", "choices": ["kim", "lee"], "role": "decided" },
        { "name": "topics", "kind": "choice", "choices": ["a", "b"], "multiple": true, "role": "decided" }
    ] }
}"#;

#[test]
fn a_value_in_the_wrong_shape_is_refused_as_input_by_every_call_that_takes_values() {
    let mut engine = ptr::null_mut();
    ok(unsafe { lowline_engine_new(s(PLACED), &mut engine) });
    let mut len = 0;
    let mut calls = |values: &str| -> Vec<(&'static str, i32, String, String)> {
        unsafe {
            let propose = lowline_engine_propose(engine, s("n"), s(values), NONE, &mut len);
            let proposed = (last_error(), copied(lowline_last_refused));
            let field = lowline_engine_propose_field(
                engine,
                s("n"),
                s(values),
                NONE,
                s("topics"),
                NONE,
                &mut len,
            );
            let fielded = (last_error(), copied(lowline_last_refused));
            let offer = lowline_engine_offer(
                engine,
                s("n"),
                s(values),
                NONE,
                s("topics"),
                s("[]"),
                &mut len,
            );
            let offered = (last_error(), copied(lowline_last_refused));
            let record =
                lowline_engine_record(engine, s("n"), s(values), NONE, NONE, NONE, 0, &mut len);
            let recorded = (last_error(), copied(lowline_last_refused));
            let settle = lowline_engine_settle(
                engine,
                s("n"),
                s(values),
                NONE,
                NONE,
                LOWLINE_SETTLED_BY_PERSON,
                0,
                &mut len,
            );
            let settled = (last_error(), copied(lowline_last_refused));
            vec![
                ("propose", propose, proposed.0, proposed.1),
                ("propose_field", field, fielded.0, fielded.1),
                ("offer", offer, offered.0, offered.1),
                ("record", record, recorded.0, recorded.1),
                ("settle", settle, settled.0, settled.1),
            ]
        }
    };
    for (values, field, reason) in [
        (r#"{ "owner": ["kim", "lee"] }"#, "owner", "takesOne"),
        (
            r#"{ "customer": ["Acme", "Beta"] }"#,
            "customer",
            "takesOne",
        ),
        (r#"{ "topics": "a" }"#, "topics", "takesSeveral"),
    ] {
        for (call, status, error, refused) in calls(values) {
            assert_eq!(status, LOWLINE_INVALID_INPUT, "{call} {values}: {error}");
            assert!(error.contains(field), "{call} {values}: {error}");
            assert_eq!(
                serde_json::from_str::<Value>(&refused).unwrap(),
                json!({ "record": "n", "field": field, "reason": reason }),
                "{call} {values}"
            );
        }
    }
    for (line, field, reason) in [
        (
            r#"{ "id": "r", "settled_at": 0, "values": { "topics": "a" } }"#,
            "topics",
            "takesSeveral",
        ),
        (
            r#"{ "id": "r", "settled_at": 0, "sets": { "owner": ["kim"] } }"#,
            "owner",
            "takesOne",
        ),
        (
            r#"{ "id": "r", "settled_at": 0, "values": { "gone": "a" } }"#,
            "gone",
            "notOnForm",
        ),
    ] {
        assert_eq!(
            unsafe { lowline_engine_learn(engine, s(line)) },
            LOWLINE_INVALID_INPUT,
            "learn {line}: {}",
            last_error()
        );
        assert_eq!(
            serde_json::from_str::<Value>(&copied(lowline_last_refused)).unwrap(),
            json!({ "record": "r", "field": field, "reason": reason })
        );
    }
    // Nothing was learned, and the engine still takes what the form holds — an empty field in either shape included.
    assert_eq!(unsafe { lowline_engine_settled(engine) }, 0);
    for values in [
        r#"{ "customer": "Acme", "labels": ["x"], "topics": ["a"] }"#,
        r#"{ "customer": "Acme", "owner": "", "topics": "" }"#,
    ] {
        for (call, status, error, refused) in calls(values) {
            assert_eq!(status, LOWLINE_OK, "{call} {values}: {error}");
            assert_eq!(refused, "", "{call} {values}");
        }
    }
    // A refusal that is not about one field names none, also right after one that did.
    for (values, named) in [(r#"{ "topics": "a" }"#, true), ("not JSON", false)] {
        let status =
            unsafe { lowline_engine_propose(engine, s("n"), s(values), NONE, ptr::null_mut()) };
        assert_eq!(status, LOWLINE_INVALID_INPUT, "{values}");
        assert_eq!(!copied(lowline_last_refused).is_empty(), named, "{values}");
    }
    unsafe { lowline_engine_free(engine) };
}
