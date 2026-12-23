//! What a host shows for a decided field: one suggestion and what it rests on, or why there is none. The same shape
//! whichever decider answered and wherever the form is drawn, so a host shows, and a person reads, every field the same
//! way.

use crate::policy::Policy;
use crate::provenance::Suggestion;

/// Which part of the records a suggestion came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum Layer {
    /// Values settled together with this record's other values — "records with this customer were handled by Kim".
    Key,
    /// The records most like this one.
    Similar,
    /// A judgement the host made outside the records, such as its model's, that the decider took in.
    Judgement,
}

/// What a suggestion rests on, for the host to show beside it.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(
        tag = "kind",
        rename_all = "kebab-case",
        rename_all_fields = "camelCase"
    )
)]
pub enum Basis {
    /// Another field's value under which the suggested value was settled before.
    Value {
        field: String,
        value: String,
        /// The settled record that settled the suggested value under it last, for a host to open or to read what else
        /// was settled there; never the record asked about. `None` for a class of values. Whether the person may see
        /// that record is the host's to check.
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        record: Option<String>,
    },
    /// A settled record the suggestion came from, and how alike the two are, from 0 to 1.
    Record { id: String, similarity: f64 },
}

/// Why a decided field is shown no suggestion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum Abstain {
    /// The form says the field is never suggested for ([`Policy::Off`]).
    Off,
    /// The records hold nothing that bears on the field yet.
    NoEvidence,
    /// The records lean towards a value, but not as far as the field's threshold trusts.
    Unsure,
    /// The records' value is not among the choices the host allows for this person now. Never moved to a nearby
    /// choice: a value a person may not pick is not suggested.
    NotAllowed,
    /// Nothing in the records bears on the field, and a judgement from outside them — the host's model — could; the
    /// host may ask it ([`Proposal::asks`]).
    NeedsJudgement,
    /// A value from elsewhere — the host's model filling the form ([`crate::fill`]) — that is not one of the field's
    /// choices. Never moved to a nearby choice, and no new choice is made.
    NotAChoice,
    /// A value from elsewhere that the field cannot hold: not a number, a date or a time as the field takes it, or
    /// several values for a field that takes one.
    Malformed,
    /// The records answer the field, but it is settled together with others ([`crate::Field::together`]) and one of
    /// them, still open, is shown no suggestion ([`Proposal::with`]): shown alone, the sure answer would lead a person
    /// settling the unsure one. The field's own answer keeps its threshold and promise; it is only not shown.
    Together,
    /// A value the field must not miss ([`crate::Field::must_catch`]) was settled before under one of this record's
    /// values that key the field, so the records answer nothing here, however sure they are of another value: the person looks for
    /// themselves. The value is not named — naming it would suggest it.
    MustCatch,
}

/// What a host shows for one decided field.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct Proposal {
    pub field: String,
    /// The suggestion to show — hand it to [`crate::Draft::show`] when it is shown. A class ([`crate::Fit::Prefix`])
    /// when only the value's broader class could be suggested.
    pub suggestion: Option<Suggestion>,
    /// Whether the host may put the suggestion in as the field's starting value without a person taking it: only a
    /// value from the records — never a class, never a judgement from outside them — and only for a field whose policy
    /// is [`Policy::Offer`].
    pub prefill: bool,
    /// Where the suggestion came from.
    pub layer: Option<Layer>,
    /// What it rests on, strongest first; empty when the decider gives none.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub basis: Vec<Basis>,
    /// Why there is no suggestion, when there is none.
    pub abstain: Option<Abstain>,
    /// For [`Abstain::NeedsJudgement`]: the fields and values a judgement from outside the records would read, in the
    /// order they arrived.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub asks: Vec<(String, String)>,
    /// For [`Abstain::Together`]: the fields of its group, still open, that are shown no suggestion — in the form's
    /// order.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub with: Vec<String>,
    /// The group of fields settled together the field is in ([`crate::Field::together`]), if any — so a host holding
    /// a field's answer back for a check holds back its group's too ([`crate::Draft::hidden`]).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub together: Option<String>,
    /// How often an answer of this kind for this field has been right — the precision the replay expects of the next
    /// answers at the threshold the suggestion was held to (the layer's `promise` in [`crate::gil::FieldReport`]).
    /// `None` with no suggestion, for a value from elsewhere, for a judgement from outside the records until the score
    /// from which it is trusted was chosen from the settled records ([`crate::gil::FieldReport::judgement`]), and before
    /// the thresholds were chosen.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub promise: Option<f64>,
    /// Where `promise` was measured, when the suggestion was held to a prior's thresholds — measured on records kept
    /// elsewhere and put back until the field's own records choose thresholds that stand (`Engine::restore_prior` in
    /// the `gil` module): the prior's source, for the host to say beside the promise. `None` for the field's own.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub prior: Option<String>,
    /// For a suggestion from [`Layer::Judgement`]: the score the judgement gave it, on the judgement's own scale (the
    /// probability the host's model reported). It is kept on the record the suggestion ends up in
    /// ([`crate::Draft::show_proposed`]), so that the engine can choose, from the settled records, the score from which
    /// the judgement is trusted. `None` for an answer of the records, which have no such scale.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub score: Option<f64>,
    /// Whether the field takes several values. Such a field is settled as a set, which cannot be a check — a check is
    /// one value written with the answer held back — so it is never drawn for one ([`Recheck::draw`]).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "std::ops::Not::not")
    )]
    pub several: bool,
}

impl Proposal {
    /// A field shown nothing, and why.
    pub fn abstain(field: impl Into<String>, why: Abstain) -> Self {
        Self {
            field: field.into(),
            suggestion: None,
            prefill: false,
            layer: None,
            basis: Vec::new(),
            abstain: Some(why),
            asks: Vec::new(),
            with: Vec::new(),
            together: None,
            promise: None,
            prior: None,
            score: None,
            several: false,
        }
    }

    /// A field shown `suggestion`, from `layer` when known, under `policy`. Only an answer the records give may go in
    /// unasked: a judgement from outside them ([`Layer::Judgement`]) is shown for a person to take, whatever the policy.
    pub fn suggest(
        field: impl Into<String>,
        suggestion: Suggestion,
        layer: Option<Layer>,
        basis: Vec<Basis>,
        policy: Policy,
    ) -> Self {
        let prefill = policy.may_prefill()
            && suggestion.fit == crate::provenance::Fit::Exact
            && layer != Some(Layer::Judgement);
        Self {
            field: field.into(),
            suggestion: Some(suggestion),
            prefill,
            layer,
            basis,
            abstain: None,
            asks: Vec::new(),
            with: Vec::new(),
            together: None,
            promise: None,
            prior: None,
            score: None,
            several: false,
        }
    }
}

#[cfg(all(test, feature = "serde"))]
mod tests {
    use super::*;

    /// The shape a host reads, in any language: field names, kinds and abstain reasons as written here.
    #[test]
    fn reads_and_writes_as_the_protocol_says() {
        let shown = Proposal::suggest(
            "owner",
            Suggestion::new("kim"),
            Some(Layer::Key),
            vec![
                Basis::Value {
                    field: "customer".into(),
                    value: "Acme".into(),
                    record: Some("r-9".into()),
                },
                // A class of values names no record; the field is left out, as before there was one.
                Basis::Value {
                    field: "customer".into(),
                    value: "Acme".into(),
                    record: None,
                },
                Basis::Record {
                    id: "r-7".into(),
                    similarity: 0.5,
                },
            ],
            Policy::Offer,
        );
        let json = serde_json::to_value(&shown).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "field": "owner",
                "suggestion": { "value": "kim", "origin": "decider", "fit": "exact" },
                "prefill": true,
                "layer": "key",
                "basis": [
                    { "kind": "value", "field": "customer", "value": "Acme", "record": "r-9" },
                    { "kind": "value", "field": "customer", "value": "Acme" },
                    { "kind": "record", "id": "r-7", "similarity": 0.5 }
                ],
                "abstain": null
            })
        );
        assert_eq!(serde_json::from_value::<Proposal>(json).unwrap(), shown);

        let asking = Proposal {
            asks: vec![("customer".into(), "Acme".into())],
            ..Proposal::abstain("owner", Abstain::NeedsJudgement)
        };
        let json = serde_json::to_value(&asking).unwrap();
        assert_eq!(json["abstain"], "needs-judgement");
        assert_eq!(json["asks"], serde_json::json!([["customer", "Acme"]]));
        assert_eq!(
            serde_json::to_value(Abstain::NotAllowed).unwrap(),
            "not-allowed"
        );

        let held = Proposal {
            with: vec!["occupation".into()],
            ..Proposal::abstain("industry", Abstain::Together)
        };
        let json = serde_json::to_value(&held).unwrap();
        assert_eq!(json["abstain"], "together");
        assert_eq!(json["with"], serde_json::json!(["occupation"]));
        assert_eq!(serde_json::from_value::<Proposal>(json).unwrap(), held);
    }
}

/// How often a decided field whose answer would be shown is drawn instead to be checked: its answer is held back
/// ([`crate::Draft::hold`]) and the value the person settles counts for the field's precision as a value settled with
/// nothing in view, weighted by one ÷ the rate. Without such draws, a field suggested well is settled mostly by taking
/// the suggestion, and the values its precision is counted on — those settled with nothing in view — run out.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Recheck {
    /// The probability of a draw, fixed before it: above 0 and at most 1.
    pub rate: f64,
}

impl Default for Recheck {
    /// One answer in twenty held back.
    fn default() -> Self {
        Self { rate: 0.05 }
    }
}

impl Recheck {
    /// Whether to hold back the answer `proposal` shows, given `roll` — a number drawn uniformly from [0, 1) by the
    /// host, for this field of this record, before looking at the answer. Answers the probability to hand to
    /// [`crate::Draft::hold`] when it is drawn. Only a value the decider suggests is drawn: a class, a suggestion from
    /// elsewhere and a field shown nothing are left as they are.
    pub fn draw(&self, proposal: &Proposal, roll: f64) -> Option<f64> {
        let checkable = proposal.suggestion.as_ref().is_some_and(|s| {
            s.origin == crate::provenance::Origin::Decider && s.fit == crate::provenance::Fit::Exact
        });
        (checkable && !proposal.several && self.rate > 0.0 && self.rate <= 1.0 && roll < self.rate)
            .then_some(self.rate)
    }
}

/// How often the promise of an answer shown is displayed beside it — the precision to expect of it
/// ([`Proposal::promise`]). Drawn at random for each answer, before it is looked at, the records can tell how displaying
/// the promise changes what people settle; the draw is reported with [`crate::Draft::show_promise`]. A host that always
/// displays it draws with 1, one that never does with 0 ([`crate::PromiseShown::always`], [`crate::PromiseShown::never`]
/// say so without a draw).
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PromiseDisplay {
    /// The probability the promise is displayed, fixed before the draw: in [0, 1].
    pub rate: f64,
}

impl PromiseDisplay {
    /// Whether to display the promise of the answer `proposal` shows, given `roll` — a number drawn uniformly from
    /// [0, 1) by the host, for this field of this record, before looking at the answer. Answers what to report with
    /// [`crate::Draft::show_promise`], or `None` when there is no promise to display — no suggestion, one from
    /// something other than the decider, or no promise reported — or the rate is not in [0, 1].
    pub fn draw(&self, proposal: &Proposal, roll: f64) -> Option<crate::PromiseShown> {
        let promised = proposal.promise.is_some()
            && proposal
                .suggestion
                .as_ref()
                .is_some_and(|s| s.origin == crate::provenance::Origin::Decider);
        if !promised {
            return None;
        }
        // At 1 the promise is always displayed and at 0 never, whatever the roll.
        let shown = self.rate > 0.0 && (self.rate >= 1.0 || roll < self.rate);
        crate::PromiseShown::new(shown, self.rate)
    }
}

/// How often a record already settled is drawn to be settled once more by another person, who is shown none of what
/// the first settler or the decider said: its decided fields are held back ([`crate::Draft::hold_proposed`], the
/// probability `draw` answered) and the values the second person settles are checks, so that how well each person
/// settles can be told from the answers alone. The record keeps its id and is settled again later, naming the second
/// person ([`crate::Draft::settled_by`]). Off by default — a form with one person settling it has no one to audit
/// with; which second person to ask, and when, is the host's.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Audit {
    /// The probability a settled record is drawn, fixed before the draw: above 0 and at most 1 to be on; 0 is off.
    pub rate: f64,
}

impl Audit {
    /// Whether to draw the record just settled for audit, given `roll` — a number drawn uniformly from [0, 1) by the
    /// host for this record. Answers the probability to hold its decided fields back with when it is drawn.
    pub fn draw(&self, roll: f64) -> Option<f64> {
        (self.rate > 0.0 && self.rate <= 1.0 && roll < self.rate).then_some(self.rate)
    }
}

#[cfg(test)]
mod recheck_tests {
    use super::*;

    fn kim() -> Proposal {
        Proposal::suggest(
            "owner",
            Suggestion::new("kim"),
            Some(Layer::Key),
            Vec::new(),
            Policy::Offer,
        )
    }

    #[test]
    fn draws_only_a_value_the_decider_would_show() {
        let recheck = Recheck { rate: 0.1 };
        assert_eq!(recheck.draw(&kim(), 0.05), Some(0.1));
        assert_eq!(recheck.draw(&kim(), 0.1), None);
        let class = Proposal::suggest(
            "owner",
            Suggestion::class("k"),
            None,
            Vec::new(),
            Policy::Offer,
        );
        assert_eq!(recheck.draw(&class, 0.0), None);
        let other = Proposal::suggest(
            "owner",
            Suggestion::other("kim"),
            None,
            Vec::new(),
            Policy::Offer,
        );
        assert_eq!(recheck.draw(&other, 0.0), None);
        assert_eq!(
            recheck.draw(&Proposal::abstain("owner", Abstain::Unsure), 0.0),
            None
        );
        let several = Proposal {
            several: true,
            ..kim()
        };
        assert_eq!(recheck.draw(&several, 0.0), None, "a set cannot be a check");
        assert_eq!(Recheck::default().rate, 0.05);
    }
}
