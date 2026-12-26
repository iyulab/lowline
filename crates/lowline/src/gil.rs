//! The engine's form and settlements in the decider's vocabulary — [Gil](https://crates.io/crates/iyulab-gil).
//!
//! A host that answers with Gil hands it the [`gil::schema::Schema`] made from the resolved form ([`schema()`]) and, when
//! a record is saved, the settlement of each decided field ([`Settlement::to_gil`]). What Gil answers for a field becomes
//! the [`Proposal`] the host shows ([`proposal`]). [`Engine`] does all of it for one form, keeping the schema and the
//! memories between calls, so that a host only stores what it is handed back.
//!
//! The modules of Gil whose types are taken or handed back here are here too, under their own names — `lowline::gil::replay`
//! is `gil::replay` — so a host names those types with no dependency on Gil of its own, whose version could differ from the
//! one the engine uses. The [`SettlementKind`](gil::schema::SettlementKind) a [`Record`] holds is Gil's;
//! [`crate::SettlementKind`] is what a form reports, and turns into it:
//!
//! ```
//! use lowline::gil::{Record, Tune, replay::ThresholdRule, schema::SettlementKind};
//!
//! let mut record = Record { id: "r1".into(), ..Record::default() };
//! record.values.insert("owner".into(), "ops".into());
//! record.settlements.insert("owner".into(), SettlementKind::Enter);
//! assert_eq!(record.settlements["owner"], lowline::SettlementKind::Enter.into());
//!
//! let tune = Tune { rule: ThresholdRule::EveryBand, ..Tune::default() };
//! assert_eq!(tune.target_precision, Tune::default().target_precision);
//! ```

mod aggregate;
mod engine;
mod realized;
mod revisions;
mod shared;
mod unkept;
mod unlisted;

pub use aggregate::{Aggregate, Cut, aggregate};
pub use engine::{Engine, Stale};
/// A record line as the host stores it — what [`record`], [`decision`] and [`Engine`] hand back, and what [`aggregate`],
/// [`tune`] and [`Engine`] read. With the `serde` feature it reads from and writes to the line's JSON, so a host keeping
/// its lines needs no dependency on Gil of its own (and none whose version could differ from the one the engine uses).
pub use gil::schema::Record;
/// The modules of Gil whose types this module takes or hands back, under their own names (see [the module's
/// documentation](self)).
pub use gil::{decider, replay, schema, tuning, usage};
pub use realized::RealizedValue;
pub use revisions::{Revision, Revisions};
pub use shared::{FORMAT as SHARED_FORMAT, SharedCounts, SharedCut, SharedUnkept, share};
pub use unkept::Unkept;
pub use unlisted::Unlisted;

use crate::policy::Policy;
#[cfg(test)]
use crate::proposal::Recheck;
use crate::proposal::{Abstain, Basis, Layer, Proposal};
use crate::provenance::{Settlement, SettlementKind, Suggestion};
use crate::schema::{FieldKind, ResolvedField, Role};

/// The Gil schema named `name` for a resolved form, checked as Gil checks one.
///
/// Each field becomes an attribute in the form's order: its role, whether it is evidence, its policy, and — for a
/// decided field that takes one value — the choices of a closed choice field as its candidates, its coarse level and
/// the values it must not miss. A decided field that takes several values takes several in Gil. An observed field
/// that takes several is one attribute whose value is the field's values together, as one clue: Gil takes several
/// values only for a decided attribute. A field's parent is not handed over — Gil learns from the records which values
/// go with which.
///
/// The error is Gil's, naming the first rule the form breaks for it — a form with no decided field among them.
pub fn schema(name: &str, fields: &[ResolvedField]) -> Result<gil::schema::Schema, String> {
    gil::schema::Schema::new(name, fields.iter().map(attribute).collect())
}

fn attribute(resolved: &ResolvedField) -> gil::schema::Attribute {
    let field = &resolved.field;
    let decided = resolved.role == Role::Decided;
    let decided_one = decided && !field.multiple;
    let mut attribute = gil::schema::Attribute::new(
        &field.name,
        match resolved.role {
            Role::Decided => gil::schema::AttributeRole::Decided,
            Role::Observed => gil::schema::AttributeRole::Observed,
        },
    );
    attribute.multiple = decided && field.multiple;
    attribute.use_as_evidence = resolved.evidence;
    attribute.policy = match resolved.policy {
        Policy::Offer => gil::schema::AttributePolicy::Suggest,
        Policy::Confirm => gil::schema::AttributePolicy::ConfirmRequired,
        Policy::Off => gil::schema::AttributePolicy::Off,
    };
    if decided && field.kind == FieldKind::Choice && field.is_closed_choice() {
        attribute.candidates = Some(field.choices.clone());
    }
    if decided_one {
        attribute.coarse = field
            .coarse
            .filter(|prefix| *prefix > 0)
            .map(|prefix| gil::schema::CoarseLevel::by_prefix(prefix as usize));
        if !field.must_catch.is_empty() {
            attribute.must_catch = Some(field.must_catch.clone());
        }
    }
    attribute
}

/// How a decided field's thresholds are chosen ([`tune`]). By default: a precision of 0.8 — answering pays when a wrong
/// value costs about five entries — over at least ten answers, the similar records layer trusted only where its promise
/// rests on at least thirty answers, every band of answers held to the target, counted on the values people settled
/// with nothing in view and on checks ([`Counting::Unprompted`]).
///
/// With `serde`, a field left out takes its default.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default, rename_all = "camelCase"))]
pub struct Tune {
    pub target_precision: f64,
    pub minimum_answered: usize,
    /// How many independent answers the similar records layer's promise must rest on before it is trusted at all.
    ///
    /// The default of thirty is a gate the desktop app set before turning the layer on, and kept after replaying a
    /// year and more of settled records of several forms through it: over a whole replay the layer's answers kept
    /// close to their promise, while the stretches that promised more than they kept were the ones just past the gate,
    /// on few answers. A lower gate lets the layer answer sooner at that cost; a host with its own replays may move it.
    pub similar_minimum_answered: f64,
    pub rule: gil::replay::ThresholdRule,
    /// The most characters typed into a field written out as free text that thresholds are chosen for, one length at a
    /// time — a suggestion asked for while a person types ([`crate::gil::Engine::propose_field`]) is held to the
    /// threshold for that many characters. Three by default; zero chooses none, and typing then answers nothing.
    pub typed_longest: usize,
    /// Which settlements a field's precision is counted on.
    pub counting: Counting,
}

/// Which settlements a decided field's precision is counted on when its thresholds are chosen.
///
/// Neither choice is right for every host. Counting only what people settled with nothing in view keeps the
/// suggestions from vouching for themselves — but the records it counts are then those the engine did not answer, so
/// without checks ([`crate::Recheck`]) it never meets its own misses: where people take or correct what it offers, it
/// can promise more than it keeps, and the values left to count run out on the fields it answers best. Counting every
/// value a person settled sees those misses, at the cost that a wrong suggestion a person takes counts as right.
///
/// A field that takes several values is always counted on every value a person settled: it is settled as a set
/// whether or not a suggestion was in view, so the settlements say nothing of what was entered unprompted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum Counting {
    /// Values settled with nothing in view, and checks ([`COUNTED`]) — for a host that draws checks.
    #[default]
    Unprompted,
    /// Every value a person settled ([`SETTLED`]): taken from a suggestion, changed, entered, kept — not one the
    /// application put in on its own.
    Settled,
    /// Per field, every value a person settled ([`Counting::Settled`]) until `checks` checks of the field are among
    /// the records, then values settled with nothing in view and checks ([`Counting::Unprompted`]) — for a host that
    /// draws checks rarely: a field is not left with nothing to count while its checks gather, and once they have, its
    /// suggestions no longer vouch for themselves.
    SettledUntilChecked { checks: usize },
}

impl Counting {
    /// How a field is counted with `checked` checks of it among the records: [`Counting::Unprompted`] or
    /// [`Counting::Settled`].
    pub fn resolve(self, checked: usize) -> Counting {
        match self {
            Counting::SettledUntilChecked { checks } if checked < checks => Counting::Settled,
            Counting::SettledUntilChecked { .. } => Counting::Unprompted,
            resolved => resolved,
        }
    }

    /// The settlements counted for a field with `checked` checks of it among the records.
    pub fn kinds(self, checked: usize) -> &'static [gil::schema::SettlementKind] {
        match self.resolve(checked) {
            Counting::Settled => SETTLED,
            _ => COUNTED,
        }
    }
}

impl Tune {
    /// What a tuning chosen under these settings was asked with, as Gil compares it ([`gil::tuning::Tuning::stale`]):
    /// the target, the fewest answers, the rule, and the settlements counted on a field that has no checks yet. A
    /// field's counting can resolve differently once its checks gather ([`Counting::SettledUntilChecked`]), and
    /// `similar_minimum_answered` and `typed_longest` are this crate's settings, not Gil's: none of them are compared
    /// here — [`crate::gil::Engine::stale`] compares the whole of the settings itself ([`Tuned::tune`]).
    pub fn asked(&self) -> gil::replay::Choice<'static> {
        gil::replay::Choice {
            target_precision: self.target_precision,
            minimum_answered: self.minimum_answered,
            counting: Some(self.counting.kinds(0)),
            uncounted_batches: &[],
        }
    }
}

impl Default for Tune {
    fn default() -> Self {
        Self {
            target_precision: 0.8,
            minimum_answered: 10,
            similar_minimum_answered: 30.0,
            rule: gil::replay::ThresholdRule::EveryBand,
            typed_longest: 3,
            counting: Counting::Unprompted,
        }
    }
}

/// What [`tune`] chose: the tuning the decider answers with — what a host stores and puts back — and how each decided
/// field's replays went, for a host to show how far the records have come.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct Tuned {
    pub tuning: gil::tuning::Tuning,
    pub report: Vec<FieldReport>,
    /// The settings the thresholds were chosen under. Gil compares what it was asked with
    /// ([`gil::tuning::Tuning::stale`]); [`crate::gil::Engine::stale`] compares the rest — this crate's own settings,
    /// and the number of checks set in [`Counting::SettledUntilChecked`]. A field whose own checks gather past that
    /// number since the choice, so that it would be counted otherwise, is not seen: that waits for the records to grow
    /// by a tenth. `None` for a tuning stored by a release that did not keep them: it is chosen again, once.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub tune: Option<Tune>,
    /// What tells the revisions the thresholds were chosen under from others ([`crate::gil::Engine::with_revisions`]);
    /// `None` when there were none.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub revisions: Option<String>,
}

/// How one decided field's replays went when its thresholds were chosen. Each choice is the threshold with what the
/// replay saw at it — its precision, the share of lookups answered, the answers and lookups — and the precision to
/// expect of the next answers (`promise`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct FieldReport {
    pub field: String,
    /// How many settled records the thresholds were chosen on — the records the report speaks for. Records settled
    /// since are learned and answered from, but not in the replay until the thresholds are chosen again.
    #[cfg_attr(feature = "serde", serde(default))]
    pub chosen_on: usize,
    /// How many lookups the replay of values settled alongside made: one per record settled with a value for the
    /// field, after the first.
    pub lookups: usize,
    /// How many of those lookups found a candidate at any score: the most a threshold could answer.
    #[cfg_attr(feature = "serde", serde(default))]
    pub candidates: usize,
    /// How many independent answers those candidates are worth — what [`Tune::minimum_answered`] is judged on, so while
    /// `closest` is `None` it says how far the records came toward it. The same as `candidates` while every answer
    /// weighs the same; fewer with checks among them, each standing for the records it was drawn from. 0 when no lookup
    /// found a candidate, and in a report stored before the field was there.
    #[cfg_attr(feature = "serde", serde(default))]
    pub effective_answered: f64,
    /// The threshold at which values settled alongside answer; `None` while none was right often enough.
    pub key: Option<gil::replay::ThresholdChoice>,
    /// When `key` is `None`, the closest the replay came: the most precise threshold that still gathered enough
    /// answers; `None` when too few were answered at any threshold to say.
    pub closest: Option<gil::replay::ThresholdChoice>,
    /// The fields chosen to key it; `None` when every field it rests on does.
    pub key_fields: Option<Vec<String>>,
    /// For a field with values it must not miss ([`crate::Field::must_catch`]): how many answers the replay gave where one
    /// of them was settled (`missed`), the same with every field it rests on as its keys (`missed_by_all_fields`), and
    /// how many records those would have held back were answered with the keys chosen (`released`). Keys that miss more
    /// are not chosen; answers released with nothing missed are, and are counted here for the host to judge.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub catching: Option<gil::replay::Catching>,
    /// For a free text field, the threshold for one, two, … characters typed — `None` where none was right often
    /// enough; `None` for any other field.
    pub typed: Option<Vec<Option<gil::replay::ThresholdChoice>>>,
    /// For a field with a coarse level, the threshold at which its class is suggested where its value is not.
    pub coarse: Option<gil::replay::ThresholdChoice>,
    /// For a field with a coarse level, the threshold at which its class is suggested from the similar records layer —
    /// only where that layer is trusted for it ([`Tune::similar_minimum_answered`]); `None` for any other field. A class
    /// is promised by the layer that backs it: `coarse` for one the keys back, this for one the similar records do.
    #[cfg_attr(feature = "serde", serde(default))]
    pub coarse_similar: Option<gil::replay::ThresholdChoice>,
    /// The threshold at which the similar records layer answers the lookups values settled alongside leave, whether
    /// trusted or not; see `similar_offered`.
    pub similar: Option<gil::replay::ThresholdChoice>,
    /// Whether the similar records layer is offered: its promise rests on at least [`Tune::similar_minimum_answered`]
    /// answers.
    pub similar_offered: bool,
    /// How many of the latest records each choice's `promise` is the precision over.
    pub promise_over: usize,
    /// How many checks of the field ([`crate::Recheck`]) are among the records.
    #[cfg_attr(feature = "serde", serde(default))]
    pub checks: usize,
    /// How the field's precision was counted: [`Counting::Unprompted`] or [`Counting::Settled`] — for
    /// [`Counting::SettledUntilChecked`], which of the two its checks so far made it.
    #[cfg_attr(feature = "serde", serde(default))]
    pub counting: Counting,
    /// For a judgement from outside the records: the score from which it is trusted, chosen from the cases it answered
    /// and people settled (its `promise` is the precision to expect of the next answers at or above it). `None` while
    /// too few cases are settled for one to stand — the judgement is then trusted by its own measure, with no promise.
    #[cfg_attr(feature = "serde", serde(default))]
    pub judgement: Option<gil::replay::ThresholdChoice>,
    /// For a field answered from a [`Prior`] — thresholds measured on records kept elsewhere, put back with
    /// [`Engine::restore_prior`] — while its own thresholds above do not stand: what the prior promises and where it
    /// was measured. Its answers carry these promises. `None` for a field answered from its own thresholds, or not at
    /// all.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub prior: Option<PriorPromises>,
}

impl FieldReport {
    /// The report of a field no thresholds were chosen for on the engine's own records, answered from a prior.
    fn unchosen(field: &str, prior: PriorPromises) -> Self {
        Self {
            field: field.to_owned(),
            chosen_on: 0,
            lookups: 0,
            candidates: 0,
            effective_answered: 0.0,
            key: None,
            closest: None,
            key_fields: None,
            catching: None,
            typed: None,
            coarse: None,
            coarse_similar: None,
            similar: None,
            similar_offered: false,
            promise_over: gil::replay::RECENT_RECORDS,
            checks: 0,
            counting: Counting::default(),
            judgement: None,
            prior: Some(prior),
        }
    }

    /// Whether the replay chose a threshold the field is answered at: values settled alongside, a length typed, or the
    /// similar records layer where it is offered. A field whose thresholds do not stand is not answered from its own
    /// records — the place a [`Prior`] answers it from instead.
    pub fn stands(&self) -> bool {
        self.key.is_some()
            || self
                .typed
                .as_ref()
                .is_some_and(|typed| typed.iter().any(Option::is_some))
            || (self.similar_offered && self.similar.is_some())
    }
}

/// What a [`Prior`] promises for the next answers, by the layer they come from, and where it was measured: the precision
/// its replay saw over its latest records at each threshold it chose. A layer it chose no threshold for promises
/// nothing.
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct PriorPromises {
    /// What it was measured on, in the host's words — said with every promise made under it.
    pub source: String,
    /// How many settled records it was measured on.
    pub records: usize,
    /// For values settled alongside.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub key: Option<f64>,
    /// For a free text field, for one, two, … characters typed.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub typed: Option<Vec<Option<f64>>>,
    /// For the similar records layer, where it was offered.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub similar: Option<f64>,
    /// For a class the keys back.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub coarse: Option<f64>,
    /// For a class the similar records back.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub coarse_similar: Option<f64>,
}

/// One decided field's thresholds measured on records kept elsewhere — a sample's, shipped with a form — for an engine
/// to answer that field with while its own records have not chosen thresholds that stand ([`Engine::restore_prior`]).
/// The answers made under it carry its promises, with its source beside them ([`crate::Proposal::prior`]). It is plain
/// data, this crate's own, for the host to keep with the form; [`Engine::prior`] takes one out of an engine whose own
/// thresholds for the field stand.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct Prior {
    /// The decided field it is for.
    pub field: String,
    /// The score scale it was measured on ([`gil::tuning::SCALE`], as the tuning it was taken from recorded it; 0 for
    /// one that did not). Its thresholds are scores on that scale, so a prior from another scale is not put back. A
    /// release of Gil that leaves every score as it was keeps the scale, and the prior with it.
    pub scale: u32,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub key_fields: Option<Vec<String>>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub key_concentrations: std::collections::BTreeMap<String, f64>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub key_threshold: Option<f64>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub typed_key_thresholds: Option<Vec<Option<f64>>>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub memory_threshold: Option<f64>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub memory_floor: Option<f64>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub coarse_key_threshold: Option<f64>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub coarse_memory_threshold: Option<f64>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub coarse_memory_floor: Option<f64>,
    /// What it promises and where it was measured.
    pub promises: PriorPromises,
}

impl Prior {
    /// `attribute` answering as the prior says: its keys and thresholds put on it, the rest left as it is.
    fn put_on(&self, attribute: &mut gil::schema::Attribute) {
        attribute.key_fields.clone_from(&self.key_fields);
        attribute
            .key_concentrations
            .clone_from(&self.key_concentrations);
        attribute.key_threshold = self.key_threshold;
        attribute
            .typed_key_thresholds
            .clone_from(&self.typed_key_thresholds);
        attribute.memory_threshold = self.memory_threshold;
        attribute.memory_floor = self.memory_floor;
        if let Some(level) = attribute.coarse.as_mut() {
            level.key_threshold = self.coarse_key_threshold;
            level.memory_threshold = self.coarse_memory_threshold;
            level.memory_floor = self.coarse_memory_floor;
        }
    }
}

/// Why the engine refused what it was given about one field — nothing was learned or changed. A host puts it beside the
/// field, in its own words: `reason` says what was wrong, `field` where. [`std::fmt::Display`] is the engine's own
/// sentence, for a log.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub struct Refused {
    /// The record it was given for; `None` for an attestation, which names none.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub record: Option<String>,
    /// The field, by its name in the form — or the name given, when the form has no such field.
    pub field: String,
    pub reason: RefusedReason,
    /// What was given, when it says more than the reason: the value that is none of the choices
    /// ([`RefusedReason::NotAChoice`]), or the number that is no probability ([`RefusedReason::CheckProbability`]).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub value: Option<String>,
}

/// What was wrong with what the engine was given about a field ([`Refused`]). The first four are about a value, which a
/// person may have given; the rest are about how the host says the field was settled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
#[non_exhaustive]
pub enum RefusedReason {
    /// The form has no such field: a value was given for it, or the draft says a suggestion was shown or held back for it.
    NotOnForm,
    /// Several values for a field that takes one.
    TakesOne,
    /// A text for a decided field that takes several values.
    TakesSeveral,
    /// A value that is none of the field's choices.
    NotAChoice,
    /// A settlement or a check of a field the form does not decide.
    NotDecided,
    /// A check said among the settlements, without the probability it was drawn with.
    CheckWithoutProbability,
    /// A check drawn with a number that is not a probability above 0 and at most 1.
    CheckProbability,
    /// The field is said to be both settled and checked.
    SettledAndChecked,
}

impl Refused {
    /// About `field` of the record `record`, or of an attestation, which names none.
    pub(crate) fn new(record: Option<&str>, field: &str, reason: RefusedReason) -> Self {
        Self {
            record: record.map(str::to_owned),
            field: field.to_owned(),
            reason,
            value: None,
        }
    }

    /// With what was given.
    pub(crate) fn given(self, value: impl ToString) -> Self {
        Self {
            value: Some(value.to_string()),
            ..self
        }
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.record {
            Some(record) => write!(f, "record '{record}' ")?,
            None => write!(f, "the attestation ")?,
        }
        let field = &self.field;
        let value = self.value.as_deref().unwrap_or_default();
        match self.reason {
            RefusedReason::NotOnForm => {
                write!(f, "names '{field}', which the form does not have")
            }
            RefusedReason::TakesOne => {
                write!(f, "has several values for '{field}', which takes one")
            }
            RefusedReason::TakesSeveral => write!(
                f,
                "has a text for '{field}', which takes several values: give a list"
            ),
            RefusedReason::NotAChoice => write!(
                f,
                "has '{value}' for '{field}', which is none of its choices"
            ),
            RefusedReason::NotDecided => write!(
                f,
                "says how '{field}' was settled or checked, which the form does not decide"
            ),
            RefusedReason::CheckWithoutProbability => write!(
                f,
                "settles '{field}' as a check, which carries the probability it was drawn with — give it in the checks"
            ),
            RefusedReason::CheckProbability => write!(
                f,
                "checks '{field}' drawn with {value}, not a probability above 0 and at most 1"
            ),
            RefusedReason::SettledAndChecked => {
                write!(f, "both settles and checks '{field}'")
            }
        }
    }
}

impl std::error::Error for Refused {}

/// Why [`Engine::restore_prior`] did not put a prior back — nothing changed. A host shows the person which it was in its
/// own words: the kind says it, the fields name what to show beside it. With the `serde` feature it reads and writes as
/// JSON tagged by `kind` (`scale`, `notDecided`, `doesNotFit`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(
        tag = "kind",
        rename_all = "camelCase",
        rename_all_fields = "camelCase"
    )
)]
pub enum PriorRefused {
    /// Measured on another score scale than this engine's Gil scores on: the thresholds would be read on scores that
    /// mean something else. A sample measured again with this engine's Gil is put back.
    Scale {
        field: String,
        /// The scale it was measured on (0: not recorded).
        measured: u32,
        /// The scale this engine scores on.
        current: u32,
    },
    /// For a field the form does not decide — one it does not have, or one a person fills in.
    NotDecided { field: String },
    /// For a field the form decides, but not as the prior was measured: it is keyed on fields the form does not have.
    DoesNotFit {
        field: String,
        /// What the form could not take, in the engine's words.
        why: String,
    },
}

impl PriorRefused {
    /// The field the prior was for.
    pub fn field(&self) -> &str {
        match self {
            Self::Scale { field, .. }
            | Self::NotDecided { field }
            | Self::DoesNotFit { field, .. } => field,
        }
    }
}

impl std::fmt::Display for PriorRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Scale {
                field,
                measured,
                current,
            } => write!(
                f,
                "the prior for '{field}' was measured on score scale {measured}; this engine scores on {current}"
            ),
            Self::NotDecided { field } => {
                write!(
                    f,
                    "the form does not decide '{field}', which the prior is for"
                )
            }
            Self::DoesNotFit { field, why } => {
                write!(f, "the prior for '{field}' does not fit the form: {why}")
            }
        }
    }
}

impl std::error::Error for PriorRefused {}

/// Chooses the thresholds of `schema`'s decided attributes on the settled `records`, sets them on the schema and
/// answers the [`Tuned`] that keeps them — the [`gil::tuning::Tuning`] a host stores and puts back with
/// `Tuning::apply` and chooses again once `Tuning::stale` says so (including when there is no tuning yet), with how
/// each field's replays went. `fields` is the resolved form
/// the schema was made from. Precision is counted on the settlements [`Tune::counting`] names. Records are replayed in settlement
/// order, through default memories — a host that answers with differently configured memories chooses with those
/// instead.
///
/// Each decided field is chosen for in the order a suggestion leans on what is chosen before it:
///
/// 1. how readily each field's keys are believed after a few settlements — a field naming the very thing decided keeps
///    the value its keys were first seen with, a broad one mixes values, and every score below is on that scale;
/// 2. the fields that key it — where a few decide a field of many values the rest only add to every value's score —
///    with its key threshold; for a field written out as free text, counted by its answers before and while typing;
/// 3. for a field that takes one value, its key and similar records thresholds together, keyed as just chosen, the
///    similar records layer trusted only where its promise rests on [`Tune::similar_minimum_answered`] answers;
/// 4. for a free text field, the threshold for each length typed, on the key threshold the field ended with;
/// 5. for a field with a coarse level, the class's thresholds on the lookups its value leaves — the similar records
///    layer held to the same gate.
///
/// Where a replay chooses nothing, the field is not answered until enough records are settled.
pub fn tune(
    schema: &mut gil::schema::Schema,
    fields: &[ResolvedField],
    records: &[gil::schema::Record],
    tune: &Tune,
) -> Tuned {
    // As the engine learns them: a decided field held as white space alone settled nothing.
    let mut ordered: Vec<gil::schema::Record> = records
        .iter()
        .map(|r| without_blanks(schema, r).into_owned())
        .collect();
    ordered.sort_by_key(|r| r.settled_at);
    let decided: Vec<(String, bool)> = schema
        .attributes()
        .iter()
        .filter(|a| a.role == gil::schema::AttributeRole::Decided)
        .map(|a| (a.name.clone(), a.multiple))
        .collect();

    let mut promises = Vec::new();
    let mut report = Vec::new();
    for (name, multiple) in decided {
        // Chosen afresh: what an earlier choice set is not evidence for this one.
        edit(schema, &name, |attribute| {
            attribute.key_fields = None;
            attribute.key_concentrations.clear();
            attribute.key_threshold = None;
            attribute.typed_key_thresholds = None;
            attribute.memory_threshold = None;
            attribute.memory_floor = None;
            if let Some(coarse) = attribute.coarse.as_mut() {
                coarse.key_threshold = None;
                coarse.memory_threshold = None;
                coarse.memory_floor = None;
            }
        });
        let concentrations = gil::replay::select_key_concentrations(
            &mut gil::key_memory::KeyMemory::default(),
            schema,
            &name,
            &ordered,
        );
        edit(schema, &name, |a| a.key_concentrations = concentrations);

        let checks = ordered
            .iter()
            .filter(|r| r.settlements.get(&name) == Some(&gil::schema::SettlementKind::Check))
            .count();
        // A field that takes several is settled as a set whether or not a suggestion was in view, so nothing is left
        // to count on but every value a person settled.
        let counting = if multiple {
            Counting::Settled
        } else {
            tune.counting.resolve(checks)
        };
        let choice = gil::replay::Choice {
            target_precision: tune.target_precision,
            minimum_answered: tune.minimum_answered,
            counting: Some(counting.kinds(checks)),
            uncounted_batches: &[],
        };

        let typed_longest = if typeable(fields, &name) {
            tune.typed_longest
        } else {
            0
        };
        let keyed = gil::replay::select_key_fields(schema, &name, &ordered, choice, typed_longest);
        edit(schema, &name, |attribute| {
            attribute.key_fields = keyed.key_fields.clone();
            attribute.key_threshold = keyed.chosen.chosen.as_ref().map(|c| c.threshold);
        });
        let mut field = FieldReport {
            field: name.clone(),
            chosen_on: ordered.len(),
            lookups: keyed.chosen.lookups,
            candidates: keyed.chosen.candidates,
            effective_answered: effective(&keyed.chosen),
            key: keyed.chosen.chosen.clone(),
            closest: None,
            key_fields: keyed.key_fields.clone(),
            catching: keyed.catching,
            typed: None,
            coarse: None,
            coarse_similar: None,
            similar: None,
            similar_offered: false,
            promise_over: gil::replay::RECENT_RECORDS,
            checks,
            counting,
            judgement: None,
            prior: None,
        };
        if multiple {
            field.closest = closest(&keyed.chosen);
            report.push(field);
            continue;
        }

        let layers = gil::replay::select_layers(
            &mut gil::key_memory::KeyMemory::default(),
            &mut gil::lexical_memory::LexicalMemory::default(),
            schema,
            &name,
            &ordered,
            choice,
            gil::replay::LayerOptions {
                rule: tune.rule,
                // The keys were picked on these records too: what that flatters comes off the layers' promise.
                key_optimism: keyed.chosen.chosen.as_ref().map_or(0.0, |c| c.optimism),
                ..Default::default()
            },
        );
        let similar = trusted(&layers, tune);
        edit(schema, &name, |attribute| {
            attribute.key_threshold = layers.key.chosen.as_ref().map(|c| c.threshold);
            attribute.memory_threshold = similar.map(|c| c.threshold);
            attribute.memory_floor = similar.and_then(|c| c.similarity_floor);
        });
        field.lookups = layers.key.lookups;
        field.candidates = layers.key.candidates;
        field.effective_answered = effective(&layers.key);
        field.key = layers.key.chosen.clone();
        field.closest = closest(&layers.key);
        field.similar = layers.memory.chosen.clone();
        field.similar_offered = similar.is_some();
        // A judgement from outside the records is measured on the cases it answered: the records say how often it was
        // right at each score, as they say it of their own layers.
        let judged = gil::replay::scored_decisions(&ordered, &name);
        if !judged.is_empty() {
            field.judgement = gil::replay::select_score_threshold(&judged, choice).chosen;
        }

        if typed_longest > 0 {
            let typed = gil::replay::select_typed_key_thresholds(
                &mut gil::key_memory::KeyMemory::default(),
                schema,
                &name,
                &ordered,
                choice,
                typed_longest,
            );
            edit(schema, &name, |a| {
                a.typed_key_thresholds = Some(typed.thresholds())
            });
            field.typed = Some(typed.by_length.iter().map(|r| r.chosen.clone()).collect());
        }

        if schema
            .attributes()
            .iter()
            .any(|a| a.name == name && a.coarse.is_some())
        {
            let classed = gil::replay::select_coarse(
                &mut gil::key_memory::KeyMemory::default(),
                &mut gil::lexical_memory::LexicalMemory::default(),
                schema,
                &name,
                &ordered,
                choice,
            );
            let similar = trusted(&classed, tune);
            edit(schema, &name, |attribute| {
                let coarse = attribute.coarse.as_mut().expect("a coarse level");
                coarse.key_threshold = classed.key.chosen.as_ref().map(|c| c.threshold);
                coarse.memory_threshold = similar.map(|c| c.threshold);
                coarse.memory_floor = similar.and_then(|c| c.similarity_floor);
            });
            field.coarse = classed.key.chosen.clone();
            field.coarse_similar = similar.cloned();
        }
        report.push(field);
        promises.push((name, layers));
    }

    let settled = gil::tuning::Settled::count(schema, &ordered, &tune.asked());
    let mut tuning = gil::tuning::Tuning::capture(schema, settled, &tune.asked(), tune.rule);
    for (name, layers) in &promises {
        tuning.promise(name, layers);
    }
    // A similar records threshold left untrusted promises nothing.
    for tuned in &mut tuning.attributes {
        if tuned.memory_threshold.is_none() {
            tuned.memory_promise = None;
        }
    }
    Tuned {
        tuning,
        report,
        tune: Some(*tune),
        revisions: None,
    }
}

/// The closest a replay that chose nothing came; `None` when it chose one.
fn closest(replay: &gil::replay::ThresholdReplay) -> Option<gil::replay::ThresholdChoice> {
    replay
        .chosen
        .is_none()
        .then(|| replay.most_precise.clone())
        .flatten()
}

/// How many independent answers every candidate of a replay is worth together — the number its minimum is judged on.
fn effective(replay: &gil::replay::ThresholdReplay) -> f64 {
    replay.reach.as_ref().map_or(0.0, |r| r.effective_answered)
}

/// The similar records layer's choice, when its promise rests on enough answers to be trusted.
fn trusted<'a>(
    layers: &'a gil::replay::LayerThresholds,
    tune: &Tune,
) -> Option<&'a gil::replay::ThresholdChoice> {
    layers
        .memory
        .chosen
        .as_ref()
        .filter(|c| c.promise_answered >= tune.similar_minimum_answered)
}

/// Whether a person writes the field's one value out as free text — the field a suggestion is asked for again with
/// each character typed.
fn typeable(fields: &[ResolvedField], name: &str) -> bool {
    fields.iter().any(|f| {
        f.field.name == name
            && f.field.kind == FieldKind::Text
            && !f.field.multiple
            && f.field.choices.is_empty()
    })
}

/// Makes `change` to the attribute named `name` — a threshold or key setting a replay chose on this schema, which
/// keeps it valid.
fn edit(
    schema: &mut gil::schema::Schema,
    name: &str,
    change: impl FnOnce(&mut gil::schema::Attribute),
) {
    let mut attributes = schema.attributes().to_vec();
    change(
        attributes
            .iter_mut()
            .find(|a| a.name == name)
            .expect("an attribute of the schema"),
    );
    *schema = gil::schema::Schema::new(schema.name(), attributes)
        .expect("a setting a replay chose keeps the schema valid");
}

/// A saved record as Gil keeps it: its values by field, a decided field that takes several as a set, an observed one
/// that takes several as one value — its values sorted and joined with `", "`, the attribute [`schema()`] made of it —
/// and how each decided field was settled. `settled_at` is in 100-nanosecond ticks since the Unix epoch, UTC. Empty
/// values are left out.
pub fn record(
    id: &str,
    fields: &[ResolvedField],
    saved: &std::collections::BTreeMap<String, crate::FieldValue>,
    settlements: &[Settlement],
    settled_at: i64,
) -> gil::schema::Record {
    let mut record = gil::schema::Record {
        id: id.to_owned(),
        settled_at,
        ..Default::default()
    };
    for resolved in fields {
        let name = &resolved.field.name;
        let Some(value) = saved.get(name).filter(|v| !v.is_blank()) else {
            continue;
        };
        match value {
            crate::FieldValue::One(one) => {
                record.values.insert(name.clone(), one.clone());
            }
            crate::FieldValue::Many(_) if resolved.role == Role::Decided => {
                record
                    .sets
                    .insert(name.clone(), value.set().unwrap_or_default());
            }
            crate::FieldValue::Many(_) => {
                record
                    .values
                    .insert(name.clone(), value.set().unwrap_or_default().join(", "));
            }
        }
    }
    for settlement in settlements {
        record
            .settlements
            .insert(settlement.field.clone(), settlement.kind.into());
        if let Some(probability) = settlement.probability {
            record
                .probabilities
                .insert(settlement.field.clone(), probability);
        }
    }
    record
}

/// Writes into `record` what `draft` knows of how the settlements in it came about, beyond their kinds — the optional
/// fields of Gil's record line: for each field a person settled, the answer in view (`suggested`, its layer in
/// `sources` when the host reported it, its promise in `promises` — kept apart in `promises_carried` when it was a
/// prior's — the answer held back for a check counts as in view —
/// and, for an answer shown, whether that promise was displayed in `promise_shown`) and the time to settle
/// it (`settle_ms`), who settled it (`settled_by`); for the record, how long it was open (`open_ms`), the order its
/// values arrived in (`arrival`) and its batch. Whatever the host did not report is left out. A record the application
/// settled on its own has nobody to name and nothing in view, so only its record-level fields are written.
pub fn annotate(
    record: &mut gil::schema::Record,
    draft: &crate::Draft,
    settlements: &[Settlement],
    by: crate::SettledBy,
) {
    let person = by == crate::SettledBy::Person;
    for settlement in settlements {
        let field = &settlement.field;
        if person {
            if let Some(shown) = draft.in_view(field) {
                record.suggested.insert(field.clone(), shown.value.clone());
                if shown.origin == crate::provenance::Origin::Decider {
                    // A host that reported no layer gets none written: a layer is a claim about where the answer
                    // came from, and the record does not make it up.
                    if let Some(layer) = draft.layer(field) {
                        record.sources.insert(field.clone(), source(layer));
                    }
                    if let Some(promise) = draft.promise(field) {
                        record.promises.insert(field.clone(), promise);
                        // A prior's promise was measured on records kept elsewhere: counted apart from the field's own.
                        if draft.prior(field).is_some() {
                            record.promises_carried.insert(field.clone());
                        }
                        // Whether the promise was displayed is read only for an answer that was: a check's answer was
                        // held back, its promise with it.
                        if settlement.kind != SettlementKind::Check
                            && let Some(shown) = draft.promise_shown(field)
                            && let Some(shown) =
                                gil::schema::PromiseShown::new(shown.shown, shown.probability)
                        {
                            record.promise_shown.insert(field.clone(), shown);
                        }
                    }
                    // A judgement's score is read only for a field whose answer came from a judgement.
                    if draft.layer(field) == Some(crate::Layer::Judgement)
                        && let Some(score) = draft.score(field).filter(|score| score.is_finite())
                    {
                        record.scores.insert(field.clone(), score);
                    }
                }
            }
            if let Some(id) = draft.by() {
                record.settled_by.insert(field.clone(), id.to_owned());
            }
        }
        if let Some(ms) = draft.settle_ms(field) {
            record.settle_ms.insert(field.clone(), ms);
        }
    }
    record.open_ms = draft.open_ms();
    if !draft.arrival().is_empty() {
        record.arrival = Some(draft.arrival().to_vec());
    }
    record.batch = draft.batch().map(str::to_owned);
}

/// What to show for a decided field, from Gil's answer for its attribute.
///
/// The first candidate, when Gil trusts it; else the class Gil trusts, as a class suggestion; else nothing, and why —
/// with what a judgement from outside the records would read when Gil asks for one. `allowed`, when the host gives it,
/// is the choices this person may pick now (the host's permissions and active filters): a value outside them is not
/// suggested, nor moved to a nearby choice, and a class is suggested only when one of them lies in it.
pub fn proposal(
    field: &ResolvedField,
    answer: &gil::decider::Answer,
    allowed: Option<&[String]>,
) -> Proposal {
    let together = (field.policy != Policy::Off)
        .then(|| field.field.together.clone())
        .flatten();
    Proposal {
        together,
        several: field.field.multiple,
        ..answered(field, answer, allowed)
    }
}

fn answered(
    field: &ResolvedField,
    answer: &gil::decider::Answer,
    allowed: Option<&[String]>,
) -> Proposal {
    let name = field.field.name.as_str();
    if field.policy == Policy::Off || answer.policy == gil::schema::AttributePolicy::Off {
        return Proposal::abstain(name, Abstain::Off);
    }

    let may_pick = |value: &str| allowed.is_none_or(|a| a.iter().any(|c| c == value));
    if let Some(first) = answer.candidates.first().filter(|c| c.trusted) {
        if !may_pick(&first.value) {
            return Proposal::abstain(name, Abstain::NotAllowed);
        }
        let suggestion = Suggestion::new(first.value.clone());
        let mut proposal = Proposal::suggest(
            name,
            suggestion,
            layer(first.source),
            basis(first),
            field.policy,
        );
        // The judgement's own score, kept on the record so the engine can choose from the records the score it is
        // trusted from. The records' layers have no such scale.
        if first.source == gil::decider::Source::External {
            proposal.score = Some(first.score);
        }
        return proposal;
    }
    if let Some(class) = answer.coarse.as_ref().filter(|c| c.trusted) {
        if allowed.is_some_and(|a| !a.iter().any(|c| c.starts_with(&class.value))) {
            return Proposal::abstain(name, Abstain::NotAllowed);
        }
        let suggestion = Suggestion::class(class.value.clone());
        return Proposal::suggest(
            name,
            suggestion,
            layer(class.source),
            basis(class),
            field.policy,
        );
    }
    if let Some(asks) = &answer.needs_external {
        return Proposal {
            asks: asks.clone(),
            ..Proposal::abstain(name, Abstain::NeedsJudgement)
        };
    }
    let why = if answer.caught {
        Abstain::MustCatch
    } else if answer.candidates.is_empty() {
        Abstain::NoEvidence
    } else {
        Abstain::Unsure
    };
    Proposal::abstain(name, why)
}

fn layer(source: gil::decider::Source) -> Option<Layer> {
    match source {
        gil::decider::Source::KeyMemory => Some(Layer::Key),
        gil::decider::Source::SimilarRecord => Some(Layer::Similar),
        gil::decider::Source::External => Some(Layer::Judgement),
        gil::decider::Source::None => None,
    }
}

fn basis(candidate: &gil::decider::Candidate) -> Vec<Basis> {
    candidate
        .evidence
        .iter()
        .map(|evidence| match evidence {
            gil::decider::Evidence::Key { key, record } => Basis::Value {
                field: key.attribute.clone(),
                value: key.value.clone(),
                record: record.clone(),
            },
            gil::decider::Evidence::Record { id, similarity } => Basis::Record {
                id: id.clone(),
                similarity: *similarity,
            },
        })
        .collect()
}

/// The settlements a field's precision is counted on when its thresholds are chosen — Gil's
/// [`gil::replay::Choice::counting`]: values settled with no suggestion in view, and checks ([`crate::Recheck`]).
/// Counting every settlement would count values people took from the suggestions themselves, so a field whose
/// suggestions are easily taken would promise more than it keeps.
pub const COUNTED: &[gil::schema::SettlementKind] = &[
    gil::schema::SettlementKind::Enter,
    gil::schema::SettlementKind::Check,
];

/// The settlements [`Counting::Settled`] counts: every value a person settled — all but [`gil::schema::SettlementKind::Fill`]
/// (and the kinds that leave no value).
pub const SETTLED: &[gil::schema::SettlementKind] = &[
    gil::schema::SettlementKind::Accept,
    gil::schema::SettlementKind::Correct,
    gil::schema::SettlementKind::Restore,
    gil::schema::SettlementKind::Set,
    gil::schema::SettlementKind::Enter,
    gil::schema::SettlementKind::Check,
    gil::schema::SettlementKind::AcceptOther,
    gil::schema::SettlementKind::CorrectOther,
];

/// One decision as Gil's [`gil::usage::usage`] counts it, written as the record line Gil keeps: the proposal shown for the
/// field — the answer, the layer it came from and what it promised — and how the field was settled, if it was. The
/// answer is the decider's suggestion shown — a class counts as answered, and a value taken within it as accepted, as
/// [`crate::Draft::settle`] settles it. A field settled with no proposal shown is a decision with no answer: pass
/// [`Proposal::abstain`]. A rejected suggestion is an answer shown and no settlement: Gil counts a turned-down answer
/// that way, so a [`SettlementKind::Reject`] is left out of the record's settlements. The answer's promise
/// ([`Proposal::promise`]) is carried, so the counts set the precision the answers realized beside what they promised.
pub fn decision(proposal: &Proposal, settlement: Option<&Settlement>) -> gil::schema::Record {
    let field = &proposal.field;
    let mut record = gil::schema::Record::default();
    if let Some(shown) = proposal
        .suggestion
        .as_ref()
        .filter(|s| s.origin == crate::provenance::Origin::Decider)
    {
        record.suggested.insert(field.clone(), shown.value.clone());
        // `usage` counts an answer by the record naming a layer, not by which; an answer whose layer is not known (a
        // proposal built without one) is named as the similar-record layer, the one a host cannot tell from the rest.
        record.sources.insert(
            field.clone(),
            proposal
                .layer
                .map_or(gil::decider::Source::SimilarRecord, source),
        );
        if let Some(promise) = proposal.promise {
            record.promises.insert(field.clone(), promise);
        }
        if proposal.layer == Some(crate::Layer::Judgement)
            && let Some(score) = proposal.score.filter(|score| score.is_finite())
        {
            record.scores.insert(field.clone(), score);
        }
    }
    if let Some(settlement) = settlement.filter(|s| s.kind != SettlementKind::Reject) {
        record
            .settlements
            .insert(field.clone(), settlement.kind.into());
        if let Some(value) = settlement.value.as_deref() {
            record.values.insert(field.clone(), value.to_owned());
        }
        if let Some(probability) = settlement.probability {
            record.probabilities.insert(field.clone(), probability);
        }
    }
    record
}

/// The layer of Gil's decider an answer came from, as a record line names it.
fn source(layer: Layer) -> gil::decider::Source {
    match layer {
        Layer::Key => gil::decider::Source::KeyMemory,
        Layer::Similar => gil::decider::Source::SimilarRecord,
        Layer::Judgement => gil::decider::Source::External,
    }
}

impl From<SettlementKind> for gil::schema::SettlementKind {
    fn from(kind: SettlementKind) -> Self {
        match kind {
            SettlementKind::Accept => Self::Accept,
            SettlementKind::Correct => Self::Correct,
            SettlementKind::Reject => Self::Reject,
            SettlementKind::Revert => Self::Revert,
            SettlementKind::Restore => Self::Restore,
            SettlementKind::Set => Self::Set,
            SettlementKind::Enter => Self::Enter,
            SettlementKind::Fill => Self::Fill,
            SettlementKind::AcceptOther => Self::AcceptOther,
            SettlementKind::CorrectOther => Self::CorrectOther,
            SettlementKind::Check => Self::Check,
        }
    }
}

impl Settlement {
    /// This settlement as Gil takes it for the field's attribute. A field that takes several values is settled — or
    /// restored — with its set of values.
    pub fn to_gil(&self) -> gil::schema::Settlement {
        use gil::schema::Settlement as Gil;
        let value = self.value.as_deref().unwrap_or_default();
        let values = || self.values.iter().flatten().map(String::as_str);
        match self.kind {
            SettlementKind::Accept => Gil::accept(value),
            SettlementKind::Correct => Gil::correct(value),
            SettlementKind::AcceptOther => Gil::accept_other(value),
            SettlementKind::CorrectOther => Gil::correct_other(value),
            SettlementKind::Enter => Gil::enter(value),
            SettlementKind::Fill => Gil::fill(value),
            SettlementKind::Reject => Gil::reject(),
            SettlementKind::Revert => Gil::revert(),
            SettlementKind::Set => Gil::set(values()),
            SettlementKind::Restore if self.values.is_some() => Gil::restore_set(values()),
            SettlementKind::Restore => Gil::restore(value),
            SettlementKind::Check => Gil::check(value, self.probability.unwrap_or(1.0)),
        }
    }
}

/// `record` as Gil learns it: a decided attribute held as white space alone — a value, a set element, or a settlement
/// left without either — is left out, as settling nothing.
pub(crate) fn without_blanks<'a>(
    schema: &gil::schema::Schema,
    record: &'a gil::schema::Record,
) -> std::borrow::Cow<'a, gil::schema::Record> {
    let decided = |name: &str| {
        schema
            .attributes()
            .iter()
            .any(|a| a.name == name && a.role == gil::schema::AttributeRole::Decided)
    };
    let blank = |text: &String| text.trim().is_empty();
    let blank_value = |(name, value): (&String, &String)| decided(name) && blank(value);
    let blank_set = |(name, set): (&String, &Vec<String>)| decided(name) && set.iter().any(blank);
    if !record.values.iter().any(blank_value) && !record.sets.iter().any(blank_set) {
        return std::borrow::Cow::Borrowed(record);
    }
    let mut learned = record.clone();
    learned
        .values
        .retain(|name, value| !(decided(name) && blank(value)));
    for (name, set) in &mut learned.sets {
        if decided(name) {
            set.retain(|text| !blank(text));
        }
    }
    learned.sets.retain(|_, set| !set.is_empty());
    let settled =
        |name: &String| learned.values.contains_key(name) || learned.sets.contains_key(name);
    let left: Vec<String> = learned
        .settlements
        .keys()
        .filter(|name| decided(name) && !settled(name))
        .cloned()
        .collect();
    for name in left {
        learned.settlements.remove(&name);
    }
    std::borrow::Cow::Owned(learned)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::provenance::{Draft, SettledBy};
    use crate::schema::{Field, Form, Inference};
    use crate::value::FieldValue;
    use gil::schema::{AttributePolicy, AttributeRole};

    fn resolved(fields: Vec<Field>) -> Vec<ResolvedField> {
        Form { fields }.resolve(Inference::ClosedChoices).unwrap()
    }

    #[test]
    fn hands_a_form_over_as_a_gil_schema() {
        let mut code = Field::choice("code", ["P10", "P11", "Q20"]);
        code.coarse = Some(1);
        code.must_catch = vec!["Q20".into()];
        code.policy = Some(Policy::Confirm);
        let mut name = Field::new("name", FieldKind::Text);
        name.evidence = Some(false);
        let mut tags = Field::choice("tags", ["x", "y"]);
        tags.multiple = true;
        tags.role = Some(Role::Observed);
        let schema = schema(
            "intake",
            &resolved(vec![Field::new("note", FieldKind::Text), name, code, tags]),
        )
        .unwrap();

        assert_eq!(schema.name(), "intake");
        let by = |n: &str| schema.attributes().iter().find(|a| a.name == n).unwrap();
        assert_eq!(by("note").role, AttributeRole::Observed);
        assert!(!by("name").use_as_evidence);
        let code = by("code");
        assert_eq!(code.role, AttributeRole::Decided);
        assert_eq!(code.policy, AttributePolicy::ConfirmRequired);
        assert_eq!(
            code.candidates.as_deref(),
            Some(&["P10".to_owned(), "P11".into(), "Q20".into()][..])
        );
        assert_eq!(code.coarse.as_ref().map(|c| c.prefix), Some(1));
        assert_eq!(code.must_catch.as_deref(), Some(&["Q20".to_owned()][..]));
        // Gil takes several values only for a decided attribute.
        assert!(!by("tags").multiple);
        assert_eq!(
            schema
                .attributes()
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>(),
            ["note", "name", "code", "tags"]
        );
    }

    #[test]
    fn a_decided_field_of_several_values_takes_several_and_no_candidates_when_open() {
        let mut topics = Field::choice("topics", ["a", "b"]);
        topics.multiple = true;
        topics.role = Some(Role::Decided);
        let mut owner = Field::choice("owner", ["kim", "lee"]);
        owner.open = true;
        owner.role = Some(Role::Decided);
        let schema = schema("f", &resolved(vec![topics, owner])).unwrap();
        assert!(schema.attributes()[0].multiple);
        assert!(schema.attributes()[0].coarse.is_none());
        assert!(schema.attributes()[1].candidates.is_none());
    }

    #[test]
    fn says_why_gil_will_not_take_a_form() {
        let error = schema("f", &resolved(vec![Field::new("note", FieldKind::Text)])).unwrap_err();
        assert!(error.contains("decided"), "{error}");
    }

    #[test]
    fn settles_each_kind_in_gil_s_words() {
        let mut draft = Draft::reopen([
            ("kept", FieldValue::from("x")),
            ("set", FieldValue::Many(vec!["b".into(), "a".into()])),
        ]);
        draft.show("taken", Suggestion::new("a"));
        draft.show("changed", Suggestion::new("a"));
        draft.show("model", Suggestion::other("m"));
        draft.show("turned", Suggestion::new("a"));
        draft.decline("turned");
        let saved: BTreeMap<String, FieldValue> = [
            ("taken", FieldValue::from("a")),
            ("changed", FieldValue::from("b")),
            ("model", FieldValue::from("m")),
            ("typed", FieldValue::from("t")),
            ("kept", FieldValue::from("x")),
            ("set", FieldValue::Many(vec!["a".into(), "b".into()])),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
        let gil: BTreeMap<String, gil::schema::Settlement> = draft
            .settle(
                [
                    "taken", "changed", "model", "typed", "turned", "kept", "set",
                ],
                &saved,
                SettledBy::Person,
            )
            .iter()
            .map(|s| (s.field.clone(), s.to_gil()))
            .collect();

        use gil::schema::Settlement as G;
        assert_eq!(gil["taken"], G::accept("a"));
        assert_eq!(gil["changed"], G::correct("b"));
        assert_eq!(gil["model"], G::accept_other("m"));
        assert_eq!(gil["typed"], G::enter("t"));
        assert_eq!(gil["turned"], G::reject());
        assert_eq!(gil["kept"], G::restore("x"));
        assert_eq!(gil["set"], G::restore_set(["a", "b"]));
    }

    #[test]
    fn every_kind_has_its_gil_name() {
        for kind in [
            SettlementKind::Accept,
            SettlementKind::Correct,
            SettlementKind::Reject,
            SettlementKind::Revert,
            SettlementKind::Restore,
            SettlementKind::Set,
            SettlementKind::Enter,
            SettlementKind::Fill,
            SettlementKind::AcceptOther,
            SettlementKind::CorrectOther,
            SettlementKind::Check,
        ] {
            let gil: gil::schema::SettlementKind = kind.into();
            assert_eq!(format!("{gil:?}"), format!("{kind:?}"));
        }
    }

    fn answer(candidates: Vec<gil::decider::Candidate>) -> gil::decider::Answer {
        gil::decider::Answer {
            attribute: "owner".into(),
            source: candidates
                .first()
                .map_or(gil::decider::Source::None, |c| c.source),
            candidates,
            coarse: None,
            policy: gil::schema::AttributePolicy::Suggest,
            needs_external: None,
            caught: false,
        }
    }

    fn candidate(value: &str, trusted: bool) -> gil::decider::Candidate {
        gil::decider::Candidate {
            value: value.into(),
            score: 0.9,
            source: gil::decider::Source::KeyMemory,
            evidence: Some(gil::decider::Evidence::Key {
                key: gil::key_memory::Key {
                    attribute: "customer".into(),
                    value: "Acme".into(),
                },
                record: Some("r-9".into()),
            }),
            trusted,
        }
    }

    fn owner(policy: Option<Policy>) -> ResolvedField {
        let mut owner = Field::choice("owner", ["kim", "lee", "park"]);
        owner.policy = policy;
        resolved(vec![Field::new("customer", FieldKind::Text), owner]).remove(1)
    }

    #[test]
    fn shows_the_trusted_value_with_what_it_rests_on() {
        let shown = proposal(&owner(None), &answer(vec![candidate("kim", true)]), None);
        assert_eq!(shown.suggestion, Some(Suggestion::new("kim")));
        assert!(shown.prefill);
        assert_eq!(shown.layer, Some(Layer::Key));
        assert_eq!(
            shown.basis,
            [Basis::Value {
                field: "customer".into(),
                value: "Acme".into(),
                record: Some("r-9".into())
            }]
        );
        assert_eq!(shown.abstain, None);
    }

    #[test]
    fn a_field_to_confirm_is_never_put_in_by_the_host() {
        let shown = proposal(
            &owner(Some(Policy::Confirm)),
            &answer(vec![candidate("kim", true)]),
            None,
        );
        assert!(shown.suggestion.is_some());
        assert!(!shown.prefill);
    }

    #[test]
    fn says_why_nothing_is_shown() {
        let why = |a: gil::decider::Answer, allowed: Option<&[String]>| {
            proposal(&owner(None), &a, allowed).abstain
        };
        assert_eq!(why(answer(vec![]), None), Some(Abstain::NoEvidence));
        assert_eq!(
            why(answer(vec![candidate("kim", false)]), None),
            Some(Abstain::Unsure)
        );
        let mut caught = answer(vec![candidate("kim", false)]);
        caught.caught = true;
        assert_eq!(why(caught, None), Some(Abstain::MustCatch));
        let lee = ["lee".to_owned()];
        assert_eq!(
            why(answer(vec![candidate("kim", true)]), Some(&lee)),
            Some(Abstain::NotAllowed)
        );
        assert_eq!(
            proposal(
                &owner(Some(Policy::Off)),
                &answer(vec![candidate("kim", true)]),
                None
            )
            .abstain,
            Some(Abstain::Off)
        );

        let mut asking = answer(vec![]);
        asking.needs_external = Some(vec![("customer".into(), "Acme".into())]);
        let shown = proposal(&owner(None), &asking, None);
        assert_eq!(shown.abstain, Some(Abstain::NeedsJudgement));
        assert_eq!(shown.asks, [("customer".to_owned(), "Acme".to_owned())]);
    }

    #[test]
    fn offers_the_class_when_only_the_class_is_trusted() {
        let mut classed = answer(vec![candidate("P10", false)]);
        classed.coarse = Some(candidate("P", true));
        let shown = proposal(&owner(None), &classed, None);
        assert_eq!(shown.suggestion, Some(Suggestion::class("P")));
        assert!(!shown.prefill, "a class is not a value to put in");

        let only_q = ["Q20".to_owned()];
        assert_eq!(
            proposal(&owner(None), &classed, Some(&only_q)).abstain,
            Some(Abstain::NotAllowed)
        );
    }

    #[test]
    fn counts_what_the_answers_came_to() {
        let kim = Proposal {
            promise: Some(0.9),
            ..proposal(&owner(None), &answer(vec![candidate("kim", true)]), None)
        };
        let none = Proposal::abstain("owner", Abstain::NoEvidence);
        let mut draft = Draft::new();
        draft.show("owner", kim.suggestion.clone().unwrap());
        let taken = draft.settle(
            ["owner"],
            &[("owner".to_owned(), FieldValue::from("kim"))].into(),
            SettledBy::Person,
        );
        let changed = draft.settle(
            ["owner"],
            &[("owner".to_owned(), FieldValue::from("lee"))].into(),
            SettledBy::Person,
        );
        let typed = Draft::new().settle(
            ["owner"],
            &[("owner".to_owned(), FieldValue::from("park"))].into(),
            SettledBy::Person,
        );

        let form = schema("intake", &[owner(None)]).unwrap();
        let counts = gil::usage::usage(
            &form,
            &[
                decision(&kim, taken.first()),
                decision(&kim, changed.first()),
                decision(&none, typed.first()),
                decision(&kim, None),
            ],
        );
        let owner = &counts["owner"];
        assert_eq!(
            (
                owner.decisions,
                owner.answered,
                owner.accepted,
                owner.corrected,
                owner.entered
            ),
            (4, 3, 1, 1, 1)
        );
        assert_eq!(owner.entered_over_answer, 0);
        // What the answers promised, beside what they came to: one right of two judged.
        assert_eq!((owner.promise(), owner.realized()), (Some(0.9), Some(0.5)));
    }

    #[test]
    fn a_held_answer_settles_as_a_check_and_counts_as_one() {
        let kim = proposal(&owner(None), &answer(vec![candidate("kim", true)]), None);
        let probability = Recheck { rate: 0.25 }.draw(&kim, 0.1).unwrap();
        let mut draft = Draft::new();
        draft.hold("owner", probability);
        let checked = draft.settle(
            ["owner"],
            &[("owner".to_owned(), FieldValue::from("kim"))].into(),
            SettledBy::Person,
        );
        assert_eq!(
            checked[0].to_gil(),
            gil::schema::Settlement::check("kim", 0.25)
        );

        let form = schema("intake", &[owner(None)]).unwrap();
        let counts = gil::usage::usage(&form, &[decision(&kim, checked.first())]);
        let owner = &counts["owner"];
        assert_eq!((owner.checked, owner.checked_right), (1, 1));
        assert_eq!(owner.judged_weight, 4.0);
        assert!(COUNTED.contains(&gil::schema::SettlementKind::Check));
    }
}
