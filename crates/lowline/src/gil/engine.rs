//! One form's suggestions over the records settled for it, as a host keeps them between calls.

use std::borrow::Cow;
use std::collections::BTreeMap;

use gil::decider::{Decider, ExternalCandidate};
use gil::key_memory::{KeyMemory, Lookup};
use gil::lexical_memory::LexicalMemory;
use gil::schema::{AttributePolicy, AttributeRole, Record, Schema};
use gil::tuning::Tuning;

use super::revisions::Revisions;
use super::{
    FieldReport, Prior, PriorPromises, PriorRefused, Refused, RefusedReason, Tune, Tuned, annotate,
    proposal, record, schema, tune,
};
use crate::proposal::{Layer, Proposal};
use crate::provenance::{Attestation, Draft, Fit, Origin, SettledBy, Settlement, SettlementKind};
use crate::schema::{FieldKind, ResolvedField, Role};
use crate::value::FieldValue;

/// One form's round with the Gil decider, in one place: the records settled for it learned, its decided fields
/// answered and shown, a person's save settled and learned from, and its thresholds chosen again when they no longer
/// stand. Everything a host would otherwise wire from [`schema()`], [`proposal`], [`record`] and [`tune`] by hand.
///
/// The engine keeps what answers — the schema with its thresholds and the memories — but not the records themselves
/// nor anything else that outlives the process. Storing them is the host's: it hands the stored records to
/// [`Engine::learn`] and the stored tuning to [`Engine::restore`] when it starts, stores each record [`Engine::settle`]
/// gives back, and stores the tuning [`Engine::tune`] gives back. A host that keeps records apart — one store per
/// workplace, say — keeps one engine per form and store.
///
/// ```
/// # use std::collections::BTreeMap;
/// use lowline::{Draft, Field, FieldKind, FieldValue, Form, Inference, SettledBy, gil::{Engine, Tune}};
///
/// let form = Form { fields: vec![Field::new("customer", FieldKind::Text), Field::choice("owner", ["kim", "lee"])] };
/// let mut engine = Engine::new("intake", form.resolve(Inference::ClosedChoices).unwrap(), Tune::default()).unwrap();
///
/// // At start-up: the stored records, then the stored tuning — chosen again when it no longer stands.
/// let stored: Vec<gil::schema::Record> = Vec::new();
/// engine.learn(&stored);
/// engine.restore(None);
/// if engine.stale().is_some() {
///     let _to_store = engine.tune(&stored);
/// }
///
/// // A record being written: what to show for its decided fields, then the person's save.
/// let values = BTreeMap::from([("customer".to_owned(), FieldValue::from("Acme"))]);
/// let shown = engine.propose("new", &values, &BTreeMap::new()).unwrap();
/// assert_eq!(shown[0].field, "owner");
/// let saved = BTreeMap::from([
///     ("customer".to_owned(), FieldValue::from("Acme")),
///     ("owner".to_owned(), FieldValue::from("kim")),
/// ]);
/// let _to_store = engine.settle("new", &saved, &Draft::new(), SettledBy::Person, 0).unwrap();
/// assert_eq!(engine.settled(), 1);
/// ```
pub struct Engine {
    fields: Vec<ResolvedField>,
    /// The form's schema with no thresholds chosen: what the own tuning and the priors are put on.
    base: Schema,
    /// `base` with the own tuning and the priors still in use put on it — what the decider answers with.
    schema: Schema,
    decider: Decider,
    tune: Tune,
    tuned: Option<Tuned>,
    /// Priors by field, as restored; each is used while the field's own thresholds do not stand.
    priors: BTreeMap<String, Prior>,
    /// How each decided field's thresholds were chosen, as answered with: the own report, a prior's for a field the
    /// prior answers. `None` while there is neither.
    reports: Option<Vec<FieldReport>>,
    /// By record id, what that record counts toward the choice as Gil counts it ([`gil::tuning::Settled::count`]) — kept
    /// so that a record learned again or forgotten moves the counts [`Engine::stale`] judges without the records.
    learned: BTreeMap<String, gil::tuning::Settled>,
    form_version: Option<String>,
    revisions: Revisions,
}

/// Why an engine's thresholds should be chosen again ([`Engine::stale`]).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "camelCase"))]
pub enum Stale {
    /// None were chosen, or none were restored.
    Untuned,
    /// The tuning no longer stands, for the reason Gil gives.
    Tuning(gil::tuning::Stale),
    /// The tuning was chosen under other settings than the engine's ([`Tune`]) where Gil does not look — this crate's
    /// own settings, or the checks a field is counted differently after — or by a release that did not keep them; or under
    /// other revisions of the code lists ([`Engine::with_revisions`]).
    Tune,
}

impl Engine {
    /// An engine for the resolved form `fields`, under the schema name `name` — the name the decider's memories are kept
    /// under, so two forms of one host take different names. It answers nothing until records are learned and its
    /// thresholds chosen. The error is Gil's, naming the first rule the form breaks for it.
    pub fn new(name: &str, fields: Vec<ResolvedField>, tune: Tune) -> Result<Self, String> {
        let schema = schema(name, &fields)?;
        Ok(Self {
            fields,
            base: schema.clone(),
            schema,
            decider: Decider::new(KeyMemory::default(), Some(LexicalMemory::default())),
            tune,
            tuned: None,
            priors: BTreeMap::new(),
            reports: None,
            learned: BTreeMap::new(),
            form_version: None,
            revisions: Revisions::default(),
        })
    }

    /// The resolved form.
    pub fn fields(&self) -> &[ResolvedField] {
        &self.fields
    }

    /// The schema the decider answers with, its thresholds as last chosen or restored — a prior's for a field it answers.
    pub fn schema(&self) -> &Schema {
        &self.schema
    }

    /// The tuning the thresholds come from, if one was chosen or restored — the engine's own, never a prior's.
    pub fn tuning(&self) -> Option<&Tuning> {
        self.tuned.as_ref().map(|t| &t.tuning)
    }

    /// How each decided field's replays went when the thresholds were chosen — kept with the tuning, so an engine
    /// restored from storage says the same; a field answered from a prior is reported as the prior was measured, its
    /// `prior` naming the source. `None` while none were chosen or restored and no prior is in use.
    pub fn report(&self) -> Option<&[FieldReport]> {
        self.reports.as_deref()
    }

    /// The version of the form's code lists the records it settles are written under: it changes when a value comes to
    /// mean something else (a code renumbered, merged or split), not when only a label or the layout changes. A record
    /// settled by [`Engine::settle`] carries it, so a replay can tell the stretches apart. None by default.
    ///
    /// Naming a version changes no suggestion: what was settled under the earlier one goes on teaching as it did, until
    /// [`Engine::with_revisions`] says what changed.
    #[must_use]
    pub fn with_form_version(mut self, version: impl Into<String>) -> Self {
        self.form_version = Some(version.into());
        self
    }

    /// Says what changed between the editions of the form's code lists, so that records settled before a change teach by
    /// today's codes ([`Revisions`]): their codes are learned as what they became, or left out of the field where they
    /// became no single code. Give it before any record is learned.
    ///
    /// It is read wherever records teach or are judged — [`Engine::learn`], [`Engine::tune`], [`Engine::choose`] and
    /// [`Engine::unkept`], with the weeks of it [`Engine::share`] tells — and for any field of the form, as a decided
    /// value and as a clue for another field. What people did is counted as it was done: [`Engine::usage`] and
    /// [`Engine::aggregate`] read the records as written, and a suggestion taken or changed under an earlier edition stays
    /// taken or changed. A tuning chosen under other revisions is stale ([`Stale::Tune`]).
    ///
    /// # Errors
    /// A sentence saying what is wrong with the revisions: an edition listed twice, a change at an edition not listed or
    /// at the first, a field revised twice at one edition or not on the form, or — when changes are given — the engine's
    /// own form version not among the editions, whose records would later be passed by.
    ///
    /// # Panics
    /// When records were learned already: they were learned without it.
    pub fn with_revisions(mut self, revisions: Revisions) -> Result<Self, String> {
        assert!(
            self.learned.is_empty(),
            "revisions are given before any record is learned"
        );
        revisions.check(|field| self.fields.iter().any(|f| f.field.name == field))?;
        if let Some(version) = &self.form_version
            && !revisions.changes.is_empty()
            && revisions.place(Some(version)).is_none()
        {
            return Err(format!(
                "the form version '{version}' is not among the editions of its revisions"
            ));
        }
        self.revisions = revisions;
        Ok(self)
    }

    /// `records` by today's codes.
    fn revised<'a>(&self, records: &'a [Record]) -> Cow<'a, [Record]> {
        if self.revisions.changes.is_empty() {
            return Cow::Borrowed(records);
        }
        let revised = records
            .iter()
            .map(|r| self.revisions.revise(r).into_owned());
        Cow::Owned(revised.collect())
    }

    /// The version of the form's code lists, when the host gave one.
    pub fn form_version(&self) -> Option<&str> {
        self.form_version.as_deref()
    }

    /// How many records the engine holds: one per record id, a record learned again replacing the earlier one. Not how
    /// many taught it: a field the application settled on its own ([`SettledBy::Application`](crate::SettledBy) — an
    /// import, a file another program wrote) is held but teaches nothing, so a record settled that way counts here and
    /// leaves the field's thresholds as they were.
    pub fn settled(&self) -> usize {
        self.learned.len()
    }

    /// What the learned records count toward a choice, by Gil's rule: the records, and each decided field's settlements
    /// that teach — counted as Gil is asked ([`Tune::asked`]): a field counted otherwise once its checks gather
    /// ([`super::Counting::SettledUntilChecked`]) is counted here as before them, at the choice and now alike.
    fn counted(&self) -> gil::tuning::Settled {
        let mut sum = gil::tuning::Settled::count(
            &self.base,
            std::iter::empty::<&Record>(),
            &self.tune.asked(),
        );
        for one in self.learned.values() {
            sum.records += one.records;
            for (field, count) in &one.attributes {
                *sum.attributes.entry(field.clone()).or_default() += count;
            }
        }
        sum
    }

    /// Learns settled `records` — the stored ones at start-up, or ones settled elsewhere since. A record whose id was
    /// learned before replaces what that one taught.
    ///
    /// A decided field a record holds as white space alone settled nothing, and is learned as not settled: lines stored
    /// before this crate kept blanks out of the records it writes may hold one.
    ///
    /// # Panics
    /// When a record keeps a field where its kind does not belong — a decided field that takes several in `values`, any
    /// other in `sets` (Gil's `Schema::check_placement`). [`Engine::record`] and [`Engine::settle`] make none; records
    /// from anywhere else are checked first.
    pub fn learn(&mut self, records: &[Record]) {
        let revised = self.revised(records);
        let records = revised.as_ref();
        let learned: Vec<_> = records
            .iter()
            .map(|r| super::without_blanks(&self.schema, r))
            .collect();
        let asked = self.tune.asked();
        for record in &learned {
            let counted = gil::tuning::Settled::count(&self.base, [record.as_ref()], &asked);
            self.learned.insert(record.id.clone(), counted);
        }
        if learned.iter().all(|r| matches!(r, Cow::Borrowed(_))) {
            self.decider.rebuild(&self.schema, records);
        } else {
            let owned: Vec<Record> = learned.into_iter().map(Cow::into_owned).collect();
            self.decider.rebuild(&self.schema, &owned);
        }
    }

    /// Forgets the records `ids` taught — records deleted since they were learned — so the engine answers as if they
    /// had never been learned, without learning the rest again. An id it never learned is passed by.
    pub fn forget<S: AsRef<str>>(&mut self, ids: &[S]) {
        for id in ids.iter().map(AsRef::as_ref) {
            if self.learned.remove(id).is_some() {
                self.decider.remove(&self.schema, id);
            }
        }
    }

    /// Puts back a tuning the host stored, setting its thresholds on the schema; `None` leaves the engine untuned.
    /// Whether it still stands is [`Engine::stale`]'s to say — restore it after learning the stored records, so that it
    /// is judged on them. A tuning the form can no longer take — one naming key fields it has dropped — is not put
    /// back: the engine stays untuned, and [`Engine::stale`] says so. Priors restored before or after it are used for
    /// the fields its thresholds do not stand for.
    pub fn restore(&mut self, tuned: Option<Tuned>) {
        self.tuned = tuned.and_then(|mut tuned| {
            let schema = tuned.tuning.apply(&self.base).ok()?;
            // A tuning stored before a class could be promised by the similar records that back it trusts them for a
            // class without saying how often they are right: chosen again, as one never chosen.
            let unpromised = tuned.report.iter().any(|field| {
                field.coarse_similar.is_none()
                    && schema.attributes().iter().any(|a| {
                        a.name == field.field
                            && a.coarse
                                .as_ref()
                                .is_some_and(|c| c.memory_threshold.is_some())
                    })
            });
            if unpromised {
                return None;
            }
            // A tuning stored before reports said what they were chosen on says it in the tuning.
            for field in &mut tuned.report {
                field.chosen_on = tuned.tuning.settled;
            }
            Some(tuned)
        });
        self.answer_with();
    }

    /// Puts back a [`Prior`] for one decided field — thresholds measured on records kept elsewhere — to answer the field
    /// with while its own thresholds do not stand ([`FieldReport::stands`]): before any are chosen, and after a choice
    /// that set none. Once the field's own thresholds stand the prior is no longer used; a later choice that sets none
    /// uses it again, so the engine answers from what the host holds now, not from what it held before. It replaces a
    /// prior restored for the field before. Its promises are the field's, with its source beside them, in the report
    /// and in each proposal. [`Engine::stale`] and [`Engine::choose`] do not read it: the engine's own thresholds are
    /// chosen as if there were none.
    ///
    /// The error says why it was not put back ([`PriorRefused`]): measured on another score scale, for a field the
    /// form does not decide, or keyed on fields the form does not have.
    pub fn restore_prior(&mut self, prior: Prior) -> Result<(), PriorRefused> {
        if prior.scale != gil::tuning::SCALE {
            return Err(PriorRefused::Scale {
                field: prior.field,
                measured: prior.scale,
                current: gil::tuning::SCALE,
            });
        }
        let mut attributes = self.base.attributes().to_vec();
        let Some(attribute) = attributes
            .iter_mut()
            .find(|a| a.name == prior.field && a.role == AttributeRole::Decided)
        else {
            return Err(PriorRefused::NotDecided { field: prior.field });
        };
        prior.put_on(attribute);
        if let Err(why) = Schema::new(self.base.name(), attributes) {
            return Err(PriorRefused::DoesNotFit {
                field: prior.field,
                why: why.to_string(),
            });
        }
        self.priors.insert(prior.field.clone(), prior);
        self.answer_with();
        Ok(())
    }

    /// The field's thresholds as a [`Prior`] measured on this engine's records, described as `source` — for a host
    /// making a sample to ship with the form. `None` while the field's own thresholds do not stand, or for a field the
    /// form does not decide.
    pub fn prior(&self, field: &str, source: impl Into<String>) -> Option<Prior> {
        let tuned = self.tuned.as_ref()?;
        let report = tuned
            .report
            .iter()
            .find(|r| r.field == field && r.stands())?;
        let attribute = tuned
            .tuning
            .attributes
            .iter()
            .find(|a| a.attribute == field)?;
        let promise =
            |choice: &Option<gil::replay::ThresholdChoice>| choice.as_ref().map(|c| c.promise);
        Some(Prior {
            field: field.to_owned(),
            scale: tuned.tuning.scale,
            key_fields: attribute.key_fields.clone(),
            key_concentrations: attribute.key_concentrations.clone(),
            key_threshold: attribute.key_threshold,
            typed_key_thresholds: attribute.typed_key_thresholds.clone(),
            memory_threshold: attribute.memory_threshold,
            memory_floor: attribute.memory_floor,
            coarse_key_threshold: attribute.coarse_key_threshold,
            coarse_memory_threshold: attribute.coarse_memory_threshold,
            coarse_memory_floor: attribute.coarse_memory_floor,
            promises: PriorPromises {
                source: source.into(),
                records: report.chosen_on,
                key: promise(&report.key),
                typed: report
                    .typed
                    .as_ref()
                    .map(|typed| typed.iter().map(promise).collect()),
                similar: report
                    .similar_offered
                    .then(|| promise(&report.similar))
                    .flatten(),
                coarse: promise(&report.coarse),
                coarse_similar: promise(&report.coarse_similar),
            },
        })
    }

    /// Sets the schema and reports the decider answers with from what the engine holds: the base schema, the own
    /// tuning on it, and each prior on a field the own thresholds do not stand for. The same whatever order the tuning
    /// and the priors were restored in. A field a prior answers keeps its own report — its thresholds do not stand —
    /// with the prior's promises beside it.
    fn answer_with(&mut self) {
        let own = self
            .tuned
            .as_ref()
            .and_then(|t| t.tuning.apply(&self.base).ok());
        let mut attributes = own.as_ref().unwrap_or(&self.base).attributes().to_vec();
        let mut reports: Vec<FieldReport> = self
            .tuned
            .as_ref()
            .map(|t| t.report.clone())
            .unwrap_or_default();
        let mut used = false;
        for prior in self.priors.values() {
            if reports.iter().any(|r| r.field == prior.field && r.stands()) {
                continue;
            }
            let Some(attribute) = attributes.iter_mut().find(|a| a.name == prior.field) else {
                continue;
            };
            prior.put_on(attribute);
            match reports.iter_mut().find(|r| r.field == prior.field) {
                Some(own) => own.prior = Some(prior.promises.clone()),
                None => reports.push(FieldReport::unchosen(&prior.field, prior.promises.clone())),
            }
            used = true;
        }
        self.schema = if used {
            Schema::new(self.base.name(), attributes)
                .expect("each prior was checked against the form when restored")
        } else {
            own.unwrap_or_else(|| self.base.clone())
        };
        let order = |field: &str| self.fields.iter().position(|f| f.field.name == field);
        reports.sort_by_key(|r| order(&r.field));
        self.reports = (self.tuned.is_some() || used).then_some(reports);
    }

    /// Why the thresholds should be chosen again, or `None` while they stand: none chosen yet; Gil's reason — another
    /// version of it, a changed form, settings it was asked with, the learned records grown or shrunk by a tenth
    /// since the choice, or one decided field's own settlements that teach grown or shrunk by a tenth (a field with
    /// fewer than `minimum_answered` of them, then and now, is not judged apart); or, where Gil finds none, settings of the engine's own that differ from the ones the tuning was
    /// chosen under ([`Stale::Tune`]).
    pub fn stale(&self) -> Option<Stale> {
        let tuned = match &self.tuned {
            None => return Some(Stale::Untuned),
            Some(tuned) => tuned,
        };
        if let Some(stale) = tuned.tuning.stale(
            &self.base,
            self.counted(),
            &self.tune.asked(),
            self.tune.rule,
        ) {
            return Some(Stale::Tuning(stale));
        }
        (tuned.tune != Some(self.tune) || tuned.revisions != self.revisions.mark())
            .then_some(Stale::Tune)
    }

    /// Chooses the decided fields' thresholds again on the settled `records` — all of them, as the host stores them —
    /// sets them on the schema and answers the tuning for the host to store. The records are learned as well, so an
    /// engine handed them here needs no [`Engine::learn`] for them.
    pub fn tune(&mut self, records: &[Record]) -> &Tuned {
        self.learn(records);
        let tuned = self.choose(records);
        self.restore(Some(tuned));
        self.tuned.as_ref().expect("restored just now")
    }

    /// The tuning [`Engine::tune`] would choose on `records`, leaving the engine as it is — for a host that chooses
    /// while the engine goes on answering (it reads the engine only), then puts the result in with [`Engine::restore`].
    /// The records should be the ones the engine has learned: the tuning stands for as many records as it was chosen
    /// on.
    pub fn choose(&self, records: &[Record]) -> Tuned {
        let mut schema = self.base.clone();
        let mut tuned = tune(
            &mut schema,
            &self.fields,
            &self.revised(records),
            &self.tune,
        );
        tuned.revisions = self.revisions.mark();
        tuned
    }

    /// What the answers came to on `records`, counted without content, by decided field: how often an answer was
    /// offered, how people settled it, and how the precision it realized compares with the one it promised
    /// ([`gil::usage::AttributeUsage`]). The records are the settled lines the host stores, each saying what was in
    /// view and what the person did — [`Engine::settle`] writes that. Nothing about the engine changes.
    pub fn usage(&self, records: &[Record]) -> BTreeMap<String, gil::usage::AttributeUsage> {
        gil::usage::usage(&self.base, records)
    }

    /// The settled `records` cut by the week and form version each decision was first settled in, with each cut's
    /// usage counts ([`super::aggregate`]) — what a host can send on about how its answers went, with no value, text,
    /// settler or record id in it. The engine sends nothing anywhere; nothing about it changes.
    pub fn aggregate(&self, records: &[Record]) -> super::Aggregate {
        super::aggregate(&self.base, records)
    }

    /// The counts of the settled `records` for the weeks over by `now`, to hand on as `source` ([`super::share`]): the
    /// aggregate with the fields and form versions as numbers, and the weeks [`Engine::unkept`] would have spoken in. The engine sends nothing anywhere; nothing about it changes.
    pub fn share(&self, records: &[Record], source: &str, now: i64) -> super::SharedCounts {
        super::shared::share_revised(
            &self.base,
            records,
            &self.revisions,
            source,
            now,
            self.tune.target_precision,
        )
    }

    /// Experimental. The decided fields whose suggestions stopped keeping their promise on the settled `records` — all of
    /// them, as the host stores them, in any order: of a field's last hundred suggestions whose rightness came back (taken,
    /// changed, or held back and checked), fewer were right than [`Tune::target_precision`] less 0.15
    /// ([`gil::keeper::REALIZED_WINDOW`], [`gil::keeper::REALIZED_MARGIN`]). Empty while every field keeps it, or has fewer
    /// than a hundred such suggestions. A field that takes several values is not judged.
    ///
    /// It is what a change of meaning nobody named looks like from the records: a code list was revised, the memory goes on
    /// answering with the old meaning, and people keep changing what it suggests. A run of unusual records can look the
    /// same, so it is a reason to look at the field, not a verdict. It is not a reason to choose the thresholds again
    /// ([`Engine::stale`] does not say it): that does not mend a changed meaning. Saying what changed
    /// ([`Engine::with_revisions`]) does, or forgetting the records settled under the old meaning ([`Engine::forget`]). Nothing about the engine changes, and its suggestions go on as before.
    pub fn unkept(&self, records: &[Record]) -> Vec<super::Unkept> {
        super::unkept::unkept(
            &self.base,
            &self.revised(records),
            self.tune.target_precision,
        )
    }

    /// Experimental. How the suggestions of each decided field that takes one value came back on the settled `records` — all
    /// of them, in any order — value by settled value, by today's codes ([`Engine::with_revisions`]): of the last thirty judged
    /// for the records settled as a value, how many were right, and what was most often suggested in its place. In the
    /// form's order, then by value; a value none of whose records had a suggestion is not listed.
    ///
    /// [`Engine::unkept`] speaks for a field as a whole, and a field can keep its promise while the records of one value are
    /// answered wrongly nearly every time — of a code that has just come into use most of all, for the memory still answers
    /// with the codes used before it. A low share alone does not say that something changed: rare values are often answered
    /// with common ones all along. Read it with `before` and `since`: while `before` is the larger, most of what the memory
    /// holds was settled when the value was not yet in use. It is a report, not a verdict; nothing about the engine changes.
    pub fn realized_values(&self, records: &[Record]) -> Vec<super::RealizedValue> {
        super::realized::values(&self.base, &self.revised(records))
    }

    /// The values the settled `records` hold for a closed choice field that are not among its choices, read by today's
    /// codes ([`Engine::with_revisions`]), with how many records hold each: in the form's order, then by value. It is how
    /// a code left out of the revisions shows when it was withdrawn or renumbered; a code whose number was given another
    /// meaning is still among the choices and does not show. An observed field that takes several values is not looked at:
    /// its record holds them as one clue. Nothing about the engine changes.
    pub fn unlisted(&self, records: &[Record]) -> Vec<super::Unlisted> {
        super::unlisted::unlisted(&self.fields, self.revised(records).iter())
    }

    /// What to show for each decided field of the record `id` that is still open, given its `values` so far — in the
    /// form's order. A decided field that takes one value and already has one is not answered. `allowed` holds, by
    /// field, the choices this person may pick now (the host's permissions and active filters); a field it leaves out
    /// may take any value. The record's own saved version, if it was learned, is not evidence for itself.
    ///
    /// # Errors
    /// [`Refused`], for a value in a shape its field does not take: several values for a field that takes one, or a text for a decided
    /// field that takes several. A field left empty is in neither shape, and a value for a field the form does not have is
    /// passed by.
    pub fn propose(
        &self,
        id: &str,
        values: &BTreeMap<String, FieldValue>,
        allowed: &BTreeMap<String, Vec<String>>,
    ) -> Result<Vec<Proposal>, Refused> {
        self.check_shapes(id, values)?;
        let known = record(id, &self.fields, values, &[], 0);
        let shown = self
            .decider
            .answer(&self.schema, id, &known.values, &known.sets)
            .iter()
            .filter_map(|answer| {
                let field = self
                    .fields
                    .iter()
                    .find(|f| f.field.name == answer.attribute)?;
                Some(self.promised(
                    proposal(
                        field,
                        answer,
                        allowed.get(&answer.attribute).map(Vec::as_slice),
                    ),
                    None,
                ))
            })
            .collect();
        Ok(self.together(id, values, allowed, shown))
    }

    /// `shown` with each group of fields settled together ([`crate::Field::together`]) held back where one of its open
    /// fields has no suggestion: the group's other fields are shown none either ([`crate::Abstain::Together`], naming
    /// the fields without one). A field a person has filled is not open, so it is not counted; a field never suggested
    /// ([`crate::Policy::Off`]) is no part of the group. Nor does a field without one hold the group when it is only
    /// waiting on the group: given the values suggested for the group's other fields, it would be answered — an
    /// occupation the records answer once the industry suggested is settled. The industry is shown, and the occupation
    /// is asked again once a person has settled it.
    fn together(
        &self,
        id: &str,
        values: &BTreeMap<String, FieldValue>,
        allowed: &BTreeMap<String, Vec<String>>,
        mut shown: Vec<Proposal>,
    ) -> Vec<Proposal> {
        let group_of = |name: &str| {
            self.fields
                .iter()
                .find(|f| f.field.name == name && f.policy != crate::Policy::Off)
                .and_then(|f| f.field.together.clone())
        };
        let groups: Vec<Option<String>> = shown.iter().map(|p| group_of(&p.field)).collect();
        let waits_on_group = |field: &str, group: &str| {
            let mut settled = values.clone();
            for (q, g) in shown.iter().zip(&groups) {
                let one = self
                    .fields
                    .iter()
                    .any(|f| f.field.name == q.field && !f.field.multiple);
                if let (Some(suggestion), true, true) =
                    (&q.suggestion, g.as_deref() == Some(group), one)
                {
                    settled.insert(q.field.clone(), FieldValue::One(suggestion.value.clone()));
                }
            }
            if settled.len() == values.len() {
                return false;
            }
            let Some(resolved) = self.fields.iter().find(|f| f.field.name == field) else {
                return false;
            };
            let known = record(id, &self.fields, &settled, &[], 0);
            let answer =
                self.decider
                    .answer_one(&self.schema, id, field, &known.values, &known.sets, None);
            proposal(resolved, &answer, allowed.get(field).map(Vec::as_slice))
                .suggestion
                .is_some()
        };
        let unanswered: Vec<(String, String)> = shown
            .iter()
            .zip(&groups)
            .filter(|(p, _)| p.suggestion.is_none())
            .filter_map(|(p, g)| Some((g.clone()?, p.field.clone())))
            .filter(|(g, field)| !waits_on_group(field, g))
            .collect();
        for (p, group) in shown.iter_mut().zip(&groups) {
            let Some(group) = group else { continue };
            if p.suggestion.is_none() {
                continue;
            }
            let with: Vec<String> = unanswered
                .iter()
                .filter(|(g, _)| g == group)
                .map(|(_, field)| field.clone())
                .collect();
            if !with.is_empty() {
                *p = Proposal {
                    with,
                    together: p.together.clone(),
                    ..Proposal::abstain(p.field.clone(), crate::Abstain::Together)
                };
            }
        }
        shown
    }

    /// `shown` with the promise of the threshold its suggestion was held to, from the report of the thresholds chosen:
    /// the key layer's — or, with `typed` characters typed, the threshold for that many — the coarse level's for a
    /// class (the key layer's or the similar records', whichever backs it), the similar records layer's, a judgement's from
    /// outside the records. Nothing for a judgement before its score threshold was chosen, a value from elsewhere, or
    /// an engine not tuned.
    fn promised(&self, mut shown: Proposal, typed: Option<usize>) -> Proposal {
        let Some(suggestion) = &shown.suggestion else {
            return shown;
        };
        let Some(report) = self
            .reports
            .as_ref()
            .and_then(|reports| reports.iter().find(|r| r.field == shown.field))
        else {
            return shown;
        };
        if let Some(prior) = &report.prior {
            shown.promise = match (suggestion.origin, suggestion.fit, shown.layer) {
                (Origin::Decider, Fit::Prefix, Some(Layer::Key)) => prior.coarse,
                (Origin::Decider, Fit::Prefix, Some(Layer::Similar)) => prior.coarse_similar,
                (Origin::Decider, Fit::Exact, Some(Layer::Key)) => match typed {
                    Some(length) => prior
                        .typed
                        .as_ref()
                        .and_then(|t| t.get(length.checked_sub(1)?).copied().flatten()),
                    None => prior.key,
                },
                (Origin::Decider, Fit::Exact, Some(Layer::Similar)) => prior.similar,
                // A judgement from outside the records is trusted by the field's own records, not the prior's.
                (Origin::Decider, Fit::Exact, Some(Layer::Judgement)) => {
                    shown.promise = report.judgement.as_ref().map(|c| c.promise);
                    return shown;
                }
                _ => None,
            };
            shown.prior = shown.promise.map(|_| prior.source.clone());
            return shown;
        }
        let choice = match (suggestion.origin, suggestion.fit, shown.layer) {
            // A class is promised by the layer that backs it.
            (Origin::Decider, Fit::Prefix, Some(Layer::Key)) => report.coarse.as_ref(),
            (Origin::Decider, Fit::Prefix, Some(Layer::Similar)) => report.coarse_similar.as_ref(),
            (Origin::Decider, Fit::Exact, Some(Layer::Key)) => match typed {
                Some(length) => report
                    .typed
                    .as_ref()
                    .and_then(|t| t.get(length.checked_sub(1)?))
                    .and_then(Option::as_ref),
                None => report.key.as_ref(),
            },
            (Origin::Decider, Fit::Exact, Some(Layer::Similar)) => report.similar.as_ref(),
            (Origin::Decider, Fit::Exact, Some(Layer::Judgement)) => report.judgement.as_ref(),
            _ => None,
        };
        shown.promise = choice.map(|c| c.promise);
        shown
    }

    /// What to show for the one decided field `field` of the record `id`, given its `values` so far and `typed`, the
    /// text a person has typed into it so far — asked again with each character while the field stays open. With text
    /// typed, only a value that begins with it is suggested (ignoring case), from the values settled alongside alone,
    /// held to the threshold chosen for that many characters; a field that is not written out as free text, or typed
    /// past the lengths thresholds were chosen for ([`Tune::typed_longest`]), is answered nothing while typed into
    /// ([`crate::Abstain::Unsure`]). Without text typed it is the field's proposal among [`Engine::propose`]'s. `values`
    /// and `allowed` are as [`Engine::propose`] reads them. `None` when `field` is not a decided field still open.
    ///
    /// # Errors
    /// As [`Engine::propose`].
    pub fn propose_field(
        &self,
        id: &str,
        values: &BTreeMap<String, FieldValue>,
        allowed: &BTreeMap<String, Vec<String>>,
        field: &str,
        typed: Option<&str>,
    ) -> Result<Option<Proposal>, Refused> {
        self.check_shapes(id, values)?;
        let Some((resolved, attribute)) = self.on_form(field) else {
            return Ok(None);
        };
        let known = record(id, &self.fields, values, &[], 0);
        let open = attribute.role == AttributeRole::Decided
            && attribute.policy != AttributePolicy::Off
            && (attribute.multiple || !known.values.contains_key(field));
        if !open {
            return Ok(None);
        }
        let typed = typed.filter(|t| !t.is_empty());
        // Not typed into, a field settled together with others is shown what the group allows.
        if typed.is_none() && resolved.field.together.is_some() {
            return Ok(self
                .propose(id, values, allowed)?
                .into_iter()
                .find(|p| p.field == field));
        }
        if let Some(text) = typed {
            let length = text.chars().count();
            let held = attribute
                .typed_key_thresholds
                .as_ref()
                .and_then(|t| t.get(length - 1))
                .is_some();
            if !held {
                return Ok(Some(Proposal::abstain(field, crate::Abstain::Unsure)));
            }
        }
        let answer =
            self.decider
                .answer_one(&self.schema, id, field, &known.values, &known.sets, typed);
        Ok(Some(self.promised(
            proposal(resolved, &answer, allowed.get(field).map(Vec::as_slice)),
            typed.map(|t| t.chars().count()),
        )))
    }

    /// The fields a host's model may fill for a record holding `values` — see [`crate::fill::describe`].
    pub fn describe(
        &self,
        values: &BTreeMap<String, FieldValue>,
        allowed: &BTreeMap<String, Vec<String>>,
    ) -> Vec<crate::fill::FillField> {
        crate::fill::describe(&self.fields, values, allowed)
    }

    /// What to show for each field the host's model answered — see [`crate::fill::fill`].
    pub fn fill(
        &self,
        values: &BTreeMap<String, FieldValue>,
        allowed: &BTreeMap<String, Vec<String>>,
        answered: &BTreeMap<String, FieldValue>,
    ) -> Vec<Proposal> {
        crate::fill::fill(&self.fields, values, allowed, answered)
    }

    /// What to show for the decided field `field` of the record `id` once the host's model has judged it — the answer to
    /// a proposal that asked for a judgement ([`crate::Abstain::NeedsJudgement`], with the fields and values the model
    /// should read in [`Proposal::asks`]). `ranked` holds the model's values, best first, each with its probability on
    /// the model's own scale and whether the model trusts it. They join the decider's candidates where a judgement
    /// always does — after values a memory trusts, before the guesses — and values outside the field's choices are
    /// left out; a trusted one is shown as the decider's answer from the [`crate::Layer::Judgement`] layer, so a person
    /// taking it settles it as they would any other answer. Where a memory has evidence the judgement changes nothing.
    /// `values` and `allowed` are as [`Engine::propose`] reads them. `None` when `field` is not a decided field still
    /// open: not on the form, not decided, off, or holding its one value already.
    ///
    /// # Errors
    /// As [`Engine::propose`].
    pub fn offer(
        &self,
        id: &str,
        values: &BTreeMap<String, FieldValue>,
        allowed: &BTreeMap<String, Vec<String>>,
        field: &str,
        ranked: &[ExternalCandidate],
    ) -> Result<Option<Proposal>, Refused> {
        self.check_shapes(id, values)?;
        let Some((resolved, attribute)) = self.on_form(field) else {
            return Ok(None);
        };
        let known = record(id, &self.fields, values, &[], 0);
        let open = attribute.role == AttributeRole::Decided
            && attribute.policy != AttributePolicy::Off
            && (attribute.multiple || !known.values.contains_key(field));
        if !open {
            return Ok(None);
        }
        let lookup = Lookup::new(&self.schema, field, &known.values)
            .sets(&known.sets)
            .excluding(Some(id));
        // Once the records say from which score the judgement is right often enough, that score decides what is trusted,
        // whatever the judgement said of itself; before that, the judgement's own measure stands.
        let judged;
        let ranked = match self
            .tuned
            .as_ref()
            .and_then(|t| t.report.iter().find(|r| r.field == field))
            .and_then(|r| r.judgement.as_ref())
        {
            Some(chosen) => {
                judged = ranked
                    .iter()
                    .map(|candidate| ExternalCandidate {
                        trusted: candidate.probability >= chosen.threshold,
                        ..candidate.clone()
                    })
                    .collect::<Vec<_>>();
                &judged[..]
            }
            None => ranked,
        };
        // A blank value is no answer: Gil refuses one.
        let ranked: Vec<ExternalCandidate> = ranked
            .iter()
            .filter(|candidate| !candidate.value.trim().is_empty())
            .cloned()
            .collect();
        let answer = self.decider.offer_external(&lookup, &ranked);
        Ok(Some(self.promised(
            proposal(resolved, &answer, allowed.get(field).map(Vec::as_slice)),
            None,
        )))
    }

    /// The record to store for `id`, settled elsewhere — for a host whose records are kept somewhere of its own (files,
    /// an existing database) and that builds the engine's store from them: its `saved` values, how each decided field
    /// was settled (`settled`, by field — a decided field left out was settled by a person with nothing in view:
    /// [`SettlementKind::Enter`], or [`SettlementKind::Set`] for one that takes several), the fields whose answer was
    /// held back for a check while the record was written (`checks`, by field, with the probability each was drawn
    /// with — as [`Draft::hold`] draws them; settled as [`SettlementKind::Check`]) and when, in 100-nanosecond ticks
    /// since the Unix epoch, UTC. Nothing is learned: hand the records to [`Engine::learn`] together, in settlement
    /// order. A field with no value saved is not settled.
    ///
    /// `draft`, when the host has an account of what was shown, is read as [`Engine::settle`] reads it, for a record a
    /// person settled: the answer in view for each field, the layer and promise reported for it, the time to settle it,
    /// the order values arrived in, who settled it and the batch. Whatever it does not report is left out of the record;
    /// `settled` and `checks` stay the account of how each field was settled. The record is not
    /// stamped with the form's version: the engine knows the version it holds now, not the one the record was settled
    /// under.
    ///
    /// The error ([`Refused`]) names the first thing the form does not hold: a value for a field it does not have, several values
    /// for a field that takes one, a text for a decided field that takes several, a settlement or check for a field it does
    /// not decide, a check drawn with a probability outside (0, 1], a field both settled and checked, a check said in `settled` — it carries the
    /// probability it was drawn with, so it is given in `checks` — or a suggestion in `draft` for a field the form does not have.
    pub fn record(
        &self,
        id: &str,
        saved: &BTreeMap<String, FieldValue>,
        settled: &BTreeMap<String, SettlementKind>,
        checks: &BTreeMap<String, f64>,
        draft: Option<&Draft>,
        settled_at: i64,
    ) -> Result<Record, Refused> {
        self.check_saved(id, saved, false)?;
        if let Some(draft) = draft {
            self.check_draft(id, draft)?;
        }
        for (name, kind) in settled {
            if !self
                .fields
                .iter()
                .any(|f| &f.field.name == name && f.role == Role::Decided)
            {
                return Err(Refused::new(Some(id), name, RefusedReason::NotDecided));
            }
            if *kind == SettlementKind::Check {
                return Err(Refused::new(
                    Some(id),
                    name,
                    RefusedReason::CheckWithoutProbability,
                ));
            }
        }
        for (name, probability) in checks {
            if !self
                .fields
                .iter()
                .any(|f| &f.field.name == name && f.role == Role::Decided)
            {
                return Err(Refused::new(Some(id), name, RefusedReason::NotDecided));
            }
            if !(*probability > 0.0 && *probability <= 1.0) {
                return Err(
                    Refused::new(Some(id), name, RefusedReason::CheckProbability)
                        .given(probability),
                );
            }
            if settled.contains_key(name) {
                return Err(Refused::new(
                    Some(id),
                    name,
                    RefusedReason::SettledAndChecked,
                ));
            }
        }
        let settlements: Vec<Settlement> = self
            .fields
            .iter()
            .filter(|f| f.role == Role::Decided)
            .filter(|f| saved.get(&f.field.name).is_some_and(|v| !v.is_blank()))
            .map(|f| {
                let name = &f.field.name;
                let probability = checks.get(name).copied();
                let kind = match (probability, settled.get(name)) {
                    (Some(_), _) => SettlementKind::Check,
                    (None, Some(kind)) => *kind,
                    (None, None) if f.field.multiple => SettlementKind::Set,
                    (None, None) => SettlementKind::Enter,
                };
                Settlement {
                    field: name.clone(),
                    kind,
                    value: None,
                    values: None,
                    suggested: None,
                    probability,
                }
            })
            .collect();
        let mut made = record(id, &self.fields, saved, &settlements, settled_at);
        if let Some(draft) = draft {
            annotate(&mut made, draft, &settlements, SettledBy::Person);
        }
        Ok(made)
    }

    /// Puts the host's word in `draft` as [`Draft::attest`] does, after checking it against the form: a field the host
    /// says it drew for a check must be one the form decides. A name the form does not decide — a typo, a field the
    /// form does not have, an observed field — is refused, with the draft left as it was; accepted, it would be dropped
    /// without a trace and the check the host believes it recorded would be lost. [`Draft::attest`] alone cannot tell,
    /// since a draft does not know the form.
    ///
    /// # Errors
    /// For a field the form does not decide, and for a probability that is not above 0 and at most 1.
    pub fn attest(&self, draft: &mut Draft, attestation: &Attestation) -> Result<(), Refused> {
        for (name, probability) in &attestation.held {
            if !self
                .fields
                .iter()
                .any(|f| &f.field.name == name && f.role == Role::Decided)
            {
                return Err(Refused::new(None, name, RefusedReason::NotDecided));
            }
            if !(*probability > 0.0 && *probability <= 1.0) {
                return Err(
                    Refused::new(None, name, RefusedReason::CheckProbability).given(probability)
                );
            }
        }
        draft
            .attest(attestation)
            .expect("the probabilities were checked above");
        Ok(())
    }

    /// Settles the record `id` as saved — its `saved` values, and the `draft` that kept what was shown for it and what
    /// happened to that — learns it, and gives back the record for the host to store. `settled_at` is in 100-nanosecond
    /// ticks since the Unix epoch, UTC. The thresholds are not chosen again here: [`Engine::stale`] says when they should
    /// be. A value the form does not hold is refused ([`Refused`]), and nothing is learned: a field it does not have, several values
    /// for a field that takes one, a text for a decided field that takes several, or a value none of a choice field's
    /// choices (unless the field also takes others). So is a draft that says a suggestion was shown or held back for a field
    /// the form does not have.
    pub fn settle(
        &mut self,
        id: &str,
        saved: &BTreeMap<String, FieldValue>,
        draft: &Draft,
        by: SettledBy,
        settled_at: i64,
    ) -> Result<Record, Refused> {
        self.check_saved(id, saved, true)?;
        self.check_draft(id, draft)?;
        let decided = self
            .fields
            .iter()
            .filter(|f| f.role == Role::Decided)
            .map(|f| f.field.name.as_str());
        let settlements = draft.settle(decided, saved, by);
        let mut settled = record(id, &self.fields, saved, &settlements, settled_at);
        annotate(&mut settled, draft, &settlements, by);
        settled.form_version.clone_from(&self.form_version);
        self.learn(std::slice::from_ref(&settled));
        Ok(settled)
    }

    /// The field and its attribute, when the form has `field`.
    fn on_form(&self, field: &str) -> Option<(&ResolvedField, &gil::schema::Attribute)> {
        Some((
            self.fields.iter().find(|f| f.field.name == field)?,
            self.schema.attributes().iter().find(|a| a.name == field)?,
        ))
    }

    /// Refuses a value in a shape its field does not take, which Gil answers with a panic: several values for a field that
    /// takes one, or a text for a decided field that takes several. An observed field that takes several is one clue to
    /// Gil, so a text serves it as well as a set. An empty value is in no shape, and is left out of what Gil is given.
    fn check_shapes(&self, id: &str, values: &BTreeMap<String, FieldValue>) -> Result<(), Refused> {
        for f in &self.fields {
            let name = &f.field.name;
            match values.get(name).filter(|v| !v.is_blank()) {
                Some(FieldValue::Many(_)) if !f.field.multiple => {
                    return Err(Refused::new(Some(id), name, RefusedReason::TakesOne));
                }
                Some(FieldValue::One(_)) if f.field.multiple && f.role == Role::Decided => {
                    return Err(Refused::new(Some(id), name, RefusedReason::TakesSeveral));
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Refuses a draft that says a suggestion was shown or held back for a field the form does not have — a misspelt name.
    /// Read past, it would leave the field that was meant looking as if its value had been entered with nothing in view, and
    /// such values are what a field's precision is counted on.
    fn check_draft(&self, id: &str, draft: &Draft) -> Result<(), Refused> {
        match draft
            .suggested_for()
            .find(|name| !self.fields.iter().any(|f| f.field.name == *name))
        {
            Some(name) => Err(Refused::new(Some(id), name, RefusedReason::NotOnForm)),
            None => Ok(()),
        }
    }

    /// Refuses values the form cannot hold, before anything is learned: a field the form does not have, a value in a shape
    /// its field does not take ([`Engine::check_shapes`]), and — with `choices`, for a save made now — a value of a choice field that is none of
    /// its choices (unless the field also takes others). What a person confirmed is what the engine learns, so a value
    /// outside the form must not be learned as one. A record settled earlier may hold a choice the form has dropped
    /// since: that is its history, not an error, and the engine never suggests it.
    fn check_saved(
        &self,
        id: &str,
        saved: &BTreeMap<String, FieldValue>,
        choices: bool,
    ) -> Result<(), Refused> {
        self.check_shapes(id, saved)?;
        for (name, value) in saved {
            let Some(field) = self.fields.iter().find(|f| &f.field.name == name) else {
                return Err(Refused::new(Some(id), name, RefusedReason::NotOnForm));
            };
            let field = &field.field;
            if !choices || field.kind != FieldKind::Choice || field.open || field.choices.is_empty()
            {
                continue;
            }
            let texts = match value {
                FieldValue::One(one) => std::slice::from_ref(one),
                FieldValue::Many(many) => many.as_slice(),
            };
            if let Some(outside) = texts
                .iter()
                .find(|t| !t.trim().is_empty() && !field.choices.contains(t))
            {
                return Err(Refused::new(Some(id), name, RefusedReason::NotAChoice).given(outside));
            }
        }
        Ok(())
    }
}
