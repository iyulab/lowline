//! A C ABI over the Lowline engine ([`lowline::gil::Engine`]), for the .NET host.
//!
//! One handle, a [`LowlineEngine`], holds one form's round with the decider: the records settled for it learned, its
//! decided fields answered, a person's save settled and learned from, and its thresholds chosen again when they no
//! longer stand. Everything crosses as JSON in the engine's `serde` form; records are Gil's, one per line. Nothing
//! calls back into the host and nothing is stored: the host stores each record and tuning it is handed back, and hands
//! them in again when it starts. The engine keeps no clock — a time is given in 100-nanosecond ticks since the Unix
//! epoch, UTC.
//!
//! Threads: a function that takes the handle as `*const` only reads it, and may run on several threads at once; one
//! that takes it as `*mut` changes it, and needs it to itself — a host that shares a handle across threads holds a
//! reader–writer lock, shared for the first kind and exclusive for the second.
//!
//! Every function returns a status — [`LOWLINE_OK`], or a code whose message [`lowline_last_error`] copies out — and no
//! panic crosses the boundary. A function with a text result keeps it on the calling thread for
//! [`lowline_last_result`] and writes its length to `result_len`. Input the engine refuses comes back as
//! [`LOWLINE_INVALID_INPUT`] before anything changes; when it is about one field, [`lowline_last_refused`] names the
//! field and why. A [`LOWLINE_PANIC`] from a call that changes the handle is a
//! defect that may have stopped the change halfway: the engine is broken, and every later call with it returns
//! [`LOWLINE_BROKEN`] until it is freed. [`lowline_abi_version`] says which version of this interface the library
//! speaks.
//!
//! The statuses and the rules for text, buffers and handles are those of the Gil decider's C ABI; both libraries take
//! them from the `iyulab-ffi-support` crate.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

use gil::decider::ExternalCandidate;
use gil::schema::Record;
use gil::tuning::Tuning;
use lowline::gil::{Engine, Prior, Refused, RefusedReason, Revisions, Tune, Tuned};
use lowline::{
    Attestation, Draft, FieldValue, Form, FormdownSchema, Inference, SettledBy, SettlementKind,
};
use serde::Deserialize;

pub use ffi_support::Utf8 as LowlineStr;
use ffi_support::{Failure, argument, input, release, text};

/// Keeps `text` as this call's result and writes its length in bytes to `result_len` — the shape every function of this
/// interface reports a text result in.
///
/// # Safety
/// `result_len` is null or points to one writable `usize`.
unsafe fn set_result(text: String, result_len: *mut usize) -> Result<(), Failure> {
    // SAFETY: forwarded from the caller.
    unsafe { ffi_support::write(result_len, text.len(), "result_len") }?;
    ffi_support::set_result(text);
    Ok(())
}

thread_local! {
    /// What the last call on this thread refused about one field, as JSON; empty when it refused nothing of the kind.
    static LAST_REFUSED: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Runs one call as [`ffi_support::call`] does, and clears what [`lowline_last_refused`] gives with the last error.
fn call(body: impl FnOnce() -> Result<(), Failure>) -> i32 {
    LAST_REFUSED.with(|r| r.borrow_mut().clear());
    ffi_support::call(body)
}

/// Input refused about one field: the message as any refused input's, and the field and reason kept for
/// [`lowline_last_refused`].
fn refused(refused: Refused) -> Failure {
    LAST_REFUSED.with(|r| *r.borrow_mut() = written(&refused));
    input(refused.to_string())
}

/// Hands `value` out as a new handle through `out`.
///
/// # Safety
/// `out` is null or points to one writable pointer.
unsafe fn hand_out<T>(out: *mut *mut T, value: T) -> Result<(), Failure> {
    // SAFETY: forwarded from the caller.
    unsafe { ffi_support::hand_out(out, value, "out") }
}

/// The call succeeded.
pub const LOWLINE_OK: i32 = ffi_support::OK;
/// The engine refused its input (a form it cannot resolve, a record that does not read); the message says what.
pub const LOWLINE_INVALID_INPUT: i32 = ffi_support::INVALID_INPUT;
/// The call itself was malformed: a null pointer, text that is not UTF-8.
pub const LOWLINE_INVALID_ARGUMENT: i32 = ffi_support::INVALID_ARGUMENT;
/// The engine panicked — a defect — reported instead of unwinding into the caller.
pub const LOWLINE_PANIC: i32 = ffi_support::PANIC;
/// Kept for the numbering shared with Gil's C ABI; no function here returns it.
pub const LOWLINE_BUFFER_TOO_SMALL: i32 = ffi_support::BUFFER_TOO_SMALL;
/// The engine is broken: an earlier call that changed it panicked partway. Free it and build it again.
pub const LOWLINE_BROKEN: i32 = ffi_support::BROKEN;

/// The version of this interface — its functions and statuses, and the JSON they read and write. It changes whenever
/// a binding built for one version would misread the library of another.
pub const LOWLINE_ABI_VERSION: u32 = 12;

/// [`lowline_engine_settle`]: a person saved the record.
pub const LOWLINE_SETTLED_BY_PERSON: u8 = 0;
/// [`lowline_engine_settle`]: the application saved it on its own — an import, another program's values.
pub const LOWLINE_SETTLED_BY_APPLICATION: u8 = 1;

/// One form's engine.
pub struct LowlineEngine {
    engine: Engine,
    broken: AtomicBool,
}

// The functions that only read the handle may share it across threads (see the module's threads paragraph).
const _: () = {
    const fn shared<T: Sync>() {}
    shared::<LowlineEngine>();
};

/// What [`lowline_engine_new`] reads: the schema name, the form — as the engine's `Form`, or as the JSON formdown's
/// `getSchema()` gives — and, optionally, how fields are decided when the form does not say and how thresholds are
/// chosen.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Definition {
    name: String,
    #[serde(default)]
    form: Option<Form>,
    #[serde(default)]
    formdown: Option<FormdownSchema>,
    #[serde(default)]
    inference: Inference,
    #[serde(default)]
    tune: Tune,
    /// The version of the form's code lists the records it settles are written under.
    #[serde(default)]
    form_version: Option<String>,
    /// What changed between the editions of the form's code lists.
    #[serde(default)]
    revisions: Option<Revisions>,
}

/// The engine behind a handle, refused when null or broken.
///
/// # Safety
/// `engine` is null or a live handle that no other thread changes during the call.
unsafe fn live<'a>(engine: *const LowlineEngine) -> Result<&'a LowlineEngine, Failure> {
    // SAFETY: forwarded from the caller.
    let found = unsafe { engine.as_ref() }.ok_or_else(|| argument("engine is null"))?;
    if found.broken.load(Ordering::Relaxed) {
        return Err(Failure(
            LOWLINE_BROKEN,
            "the engine is broken: an earlier call that changed it panicked partway; free it and build it again"
                .to_owned(),
        ));
    }
    Ok(found)
}

/// As [`live`], exclusively.
///
/// # Safety
/// `engine` is null or a live handle that nothing else refers to during the call.
unsafe fn live_mut<'a>(engine: *mut LowlineEngine) -> Result<&'a mut Engine, Failure> {
    // SAFETY: forwarded from the caller.
    unsafe { live(engine) }?;
    // SAFETY: non-null (checked above), and the caller guarantees exclusive use.
    Ok(&mut unsafe { &mut *engine }.engine)
}

/// Runs a call that changes `engine`, marking it broken when the call panics.
///
/// # Safety
/// `engine` is null or a live handle that nothing else refers to during the call.
unsafe fn changing(
    engine: *mut LowlineEngine,
    body: impl FnOnce(&mut Engine) -> Result<(), Failure>,
) -> i32 {
    // SAFETY: forwarded from the caller.
    let status = call(|| body(unsafe { live_mut(engine) }?));
    if status == LOWLINE_PANIC
        // SAFETY: forwarded from the caller.
        && let Some(found) = unsafe { engine.as_ref() }
    {
        found.broken.store(true, Ordering::Relaxed);
    }
    status
}

/// Settled records from JSON lines — one Gil record per line, blank lines skipped — each checked against the engine's
/// form: a value for a field the form does not have, a set for a field that takes one value, or a value outside the sets for a
/// decided field that takes several, refuses the whole text.
fn records(engine: &Engine, lines: &str) -> Result<Vec<Record>, Failure> {
    let read: Vec<Record> = lines
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(at, line)| {
            serde_json::from_str(line)
                .map_err(|e| input(format!("record line {} does not read: {e}", at + 1)))
        })
        .collect::<Result<_, _>>()?;
    let attributes = engine.schema().attributes();
    for record in &read {
        let misplaced = |field: &String, reason| {
            refused(Refused {
                record: Some(record.id.clone()),
                field: field.clone(),
                reason,
                value: None,
            })
        };
        let takes_several = |name: &String| {
            attributes
                .iter()
                .find(|a| &a.name == name)
                .map(|a| a.multiple)
                .ok_or_else(|| misplaced(name, RefusedReason::NotOnForm))
        };
        for name in record.values.keys() {
            if takes_several(name)? {
                return Err(misplaced(name, RefusedReason::TakesSeveral));
            }
        }
        for name in record.sets.keys() {
            if !takes_several(name)? {
                return Err(misplaced(name, RefusedReason::TakesOne));
            }
        }
    }
    Ok(read)
}

/// The choices this person may pick, by field: a JSON object, or empty text for none.
fn choices(allowed: &str) -> Result<BTreeMap<String, Vec<String>>, Failure> {
    if allowed.trim().is_empty() {
        Ok(BTreeMap::new())
    } else {
        json(allowed, "allowed")
    }
}

fn json<T: for<'de> Deserialize<'de>>(text: &str, what: &str) -> Result<T, Failure> {
    serde_json::from_str(text).map_err(|e| input(format!("{what} does not read: {e}")))
}

/// The tuning a host stored: none for empty text, and none for one another version of the engine stored in a shape this
/// one does not read — before the replays were kept with it, or with something added since — which is chosen again, as
/// one never chosen. Two versions can share one store while a host is upgraded, or after it goes back to the older one.
fn stored_tuning(text: &str) -> Result<Option<Tuned>, Failure> {
    if text.trim().is_empty() || serde_json::from_str::<Tuning>(text).is_ok() {
        return Ok(None);
    }
    match json::<Tuned>(text, "tuning") {
        Ok(tuned) => Ok(Some(tuned)),
        Err(refused) => {
            let stored = serde_json::from_str::<serde_json::Value>(text).unwrap_or_default();
            if stored["tuning"].is_object() {
                Ok(None)
            } else {
                Err(refused)
            }
        }
    }
}

fn written(value: &impl serde::Serialize) -> String {
    serde_json::to_string(value).expect("the engine's types serialize")
}

/// The version of this interface the library speaks ([`LOWLINE_ABI_VERSION`]) — what a binding checks before its
/// first call.
#[unsafe(no_mangle)]
pub extern "C" fn lowline_abi_version() -> u32 {
    LOWLINE_ABI_VERSION
}

/// Copies the message of the last refused call on this thread into `buffer` as UTF-8 (no terminator) and returns its
/// full length in bytes — call with a capacity of 0 to learn the length. Nothing is written when it does not fit. An
/// empty message means the last call succeeded.
///
/// # Safety
/// `buffer` is null with `capacity` 0, or points to `capacity` writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_last_error(buffer: *mut u8, capacity: usize) -> usize {
    // SAFETY: forwarded from the caller.
    unsafe { ffi_support::copy_last_error(buffer, capacity) }
}

/// Copies what the last call on this thread refused about one field into `buffer`, as [`lowline_last_error`] copies the
/// message, and returns its full length: JSON, `{ "record", "field", "reason", "value" }` — the record it was given for
/// (absent for an attestation), the field, why (`notOnForm`, `takesOne`, `takesSeveral`, `notAChoice`, `notDecided`,
/// `checkWithoutProbability`, `checkProbability`, `settledAndChecked`) and what was given where that says more (absent
/// otherwise). Empty when the last call succeeded, or was refused for something that is not about one field — a text
/// that does not read, a form that does not resolve. Only a [`LOWLINE_INVALID_INPUT`] has one.
///
/// # Safety
/// `buffer` is null with `capacity` 0, or points to `capacity` writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_last_refused(buffer: *mut u8, capacity: usize) -> usize {
    LAST_REFUSED.with(|refused| {
        let refused = refused.borrow();
        if !buffer.is_null() && capacity >= refused.len() {
            // SAFETY: the caller guarantees `capacity` writable bytes, and the text fits.
            unsafe { std::ptr::copy_nonoverlapping(refused.as_ptr(), buffer, refused.len()) };
        }
        refused.len()
    })
}

/// Copies the text result of the last call on this thread (the length that call wrote to its `result_len`) into
/// `buffer` as UTF-8 (no terminator) and returns its full length. Nothing is written when it does not fit; the result
/// stays until the thread's next call.
///
/// # Safety
/// `buffer` is null with `capacity` 0, or points to `capacity` writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_last_result(buffer: *mut u8, capacity: usize) -> usize {
    // SAFETY: forwarded from the caller.
    unsafe { ffi_support::copy_last_result(buffer, capacity) }
}

/// An engine for the form `definition` describes, handed out through `out`: a JSON object with `name` (what the
/// decider's memories are kept under — two forms of one host take different names), the form as `form` (the engine's
/// `Form`) or as `formdown` (what formdown's `getSchema()` gives), and optionally `inference` (`"closed-choices"`, the
/// default, or `"declared-only"`) and `tune` (`targetPrecision`, `minimumAnswered`, `similarMinimumAnswered`, `rule`;
/// each left out takes its default) and `formVersion` (the version of the form's code lists, which every record it
/// settles carries — it changes when a value comes to mean something else, not when a label does; it changes no suggestion by itself) and
/// `revisions` (what changed between those editions: `editions`, oldest first, `null` for records that name none, and
/// `changes`, each a `field`, the edition it came `at` and its `codes`, a code to what it became or `null`), by which
/// records settled before a change teach by today's codes. It answers nothing until records are learned and its thresholds chosen.
///
/// # Safety
/// `definition` is valid for the call; `out` points to one writable pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_engine_new(
    definition: LowlineStr,
    out: *mut *mut LowlineEngine,
) -> i32 {
    call(|| {
        if out.is_null() {
            return Err(argument("out is null"));
        }
        // SAFETY: forwarded from the caller.
        let definition: Definition =
            json(unsafe { text(definition, "definition") }?, "definition")?;
        let form = match (definition.form, definition.formdown) {
            (Some(form), None) => form,
            (None, Some(formdown)) => Form::from(formdown),
            _ => {
                return Err(input(
                    "definition gives the form as one of `form` or `formdown`",
                ));
            }
        };
        let fields = form
            .resolve(definition.inference)
            .map_err(|e| input(format!("the form does not resolve: {e}")))?;
        let mut engine = Engine::new(&definition.name, fields, definition.tune).map_err(input)?;
        if let Some(version) = definition.form_version {
            engine = engine.with_form_version(version);
        }
        if let Some(revisions) = definition.revisions {
            engine = engine.with_revisions(revisions).map_err(input)?;
        }
        // SAFETY: forwarded from the caller.
        unsafe {
            hand_out(
                out,
                LowlineEngine {
                    engine,
                    broken: AtomicBool::new(false),
                },
            )
        }
    })
}

/// Frees an engine; null does nothing.
///
/// # Safety
/// `engine` is null or a live handle, freed once and not used after.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_engine_free(engine: *mut LowlineEngine) {
    // SAFETY: forwarded from the caller.
    unsafe { release(engine) }
}

/// How many records the engine holds, one per record id; 0 for null. Not how many taught it: a field the application
/// settled on its own is held but teaches nothing.
///
/// # Safety
/// `engine` is null or a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_engine_settled(engine: *const LowlineEngine) -> usize {
    // SAFETY: forwarded from the caller.
    unsafe { engine.as_ref() }.map_or(0, |e| e.engine.settled())
}

/// Learns settled records — the stored ones at start-up, or ones settled elsewhere since — given as JSON lines, one
/// Gil record per line. A record whose id was learned before replaces what that one taught.
///
/// # Safety
/// `engine` is a live handle used by nothing else during the call; `records` is valid for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_engine_learn(
    engine: *mut LowlineEngine,
    records: LowlineStr,
) -> i32 {
    // SAFETY: forwarded from the caller.
    unsafe {
        changing(engine, |engine| {
            let read = self::records(engine, text(records, "records")?)?;
            engine.learn(&read);
            Ok(())
        })
    }
}

/// Forgets the records whose ids are given — a JSON array of strings — so the engine answers as if they had never been
/// learned: records deleted since. An id it never learned is passed by.
///
/// # Safety
/// `engine` is a live handle used by nothing else during the call; `ids` is valid for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_engine_forget(engine: *mut LowlineEngine, ids: LowlineStr) -> i32 {
    // SAFETY: forwarded from the caller.
    unsafe {
        changing(engine, |engine| {
            let ids: Vec<String> = serde_json::from_str(text(ids, "ids")?)
                .map_err(|e| input(format!("ids do not read as a JSON array of strings: {e}")))?;
            engine.forget(&ids);
            Ok(())
        })
    }
}

/// Puts back a tuning the host stored — what [`lowline_engine_tune`] handed back: Gil's tuning and how each field's
/// replays went, as JSON — setting its thresholds on the engine's schema. Empty text leaves the engine untuned, and so
/// does a tuning another version of the engine stored in a shape this one does not read: it is then stale as
/// `"untuned"`, to be chosen again. Text that is no tuning at all is refused ([`LOWLINE_INVALID_INPUT`]). Restore it
/// after learning the stored records, so that whether it still stands is judged on them.
///
/// # Safety
/// `engine` is a live handle used by nothing else during the call; `tuning` is valid for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_engine_restore(
    engine: *mut LowlineEngine,
    tuning: LowlineStr,
) -> i32 {
    // SAFETY: forwarded from the caller.
    unsafe {
        changing(engine, |engine| {
            let tuning = text(tuning, "tuning")?;
            engine.restore(stored_tuning(tuning)?);
            Ok(())
        })
    }
}

/// Puts back a prior for one decided field — its thresholds measured on records kept elsewhere, as JSON (what
/// [`lowline_engine_prior`] hands back) — to answer the field with while its own thresholds do not stand. Its promises
/// are the field's, with its source beside them in the report and in each proposal (`prior`).
///
/// The result says whether it was put back: `null`, or — with nothing changed — why not, as JSON tagged by `kind`:
/// `{"kind": "scale", "field", "measured", "current"}` for a prior measured on another score scale than this engine's
/// Gil scores on (each a number; `measured` 0 for one that did not record it), `{"kind": "notDecided", "field"}` for a field the form does not decide, and
/// `{"kind": "doesNotFit", "field", "why"}` for one keyed on fields the form does not have. A refusal is an answer, not
/// a failed call: the status is [`LOWLINE_OK`]. A prior that is not JSON of that shape is [`LOWLINE_INVALID_INPUT`].
///
/// # Safety
/// `engine` is a live handle used by nothing else during the call; `prior` is valid for the call; `result_len` points
/// to one writable `usize`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_engine_restore_prior(
    engine: *mut LowlineEngine,
    prior: LowlineStr,
    result_len: *mut usize,
) -> i32 {
    // SAFETY: forwarded from the caller.
    unsafe {
        changing(engine, |engine| {
            let prior: Prior = json(text(prior, "prior")?, "prior")?;
            let refused = engine.restore_prior(prior).err();
            set_result(written(&refused), result_len)
        })
    }
}

/// The field's thresholds as a prior measured on this engine's records, described as `source`, as JSON — for a host
/// making a sample to ship with the form — or `null` while the field's own thresholds do not stand.
///
/// # Safety
/// `engine` is a live handle; `field` and `source` are valid for the call; `result_len` points to one writable `usize`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_engine_prior(
    engine: *const LowlineEngine,
    field: LowlineStr,
    source: LowlineStr,
    result_len: *mut usize,
) -> i32 {
    call(|| {
        // SAFETY: forwarded from the caller, for every pointer below.
        let engine = &unsafe { live(engine) }?.engine;
        let field = unsafe { text(field, "field") }?;
        let source = unsafe { text(source, "source") }?;
        unsafe { set_result(written(&engine.prior(field, source)), result_len) }
    })
}

/// Why the thresholds should be chosen again, as JSON: `null` while they stand, `"untuned"` when none were chosen or
/// restored, `{"tuning": …}` with Gil's reason — another version of it, a changed form, settings it was asked with,
/// or the learned records grown or shrunk by a tenth since the choice — or `"tune"` when only settings of the engine's
/// own differ from the ones the tuning was chosen under.
///
/// # Safety
/// `engine` is a live handle; `result_len` points to one writable `usize`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_engine_stale(
    engine: *const LowlineEngine,
    result_len: *mut usize,
) -> i32 {
    call(|| {
        // SAFETY: forwarded from the caller.
        let engine = &unsafe { live(engine) }?.engine;
        // SAFETY: forwarded from the caller.
        unsafe { set_result(written(&engine.stale()), result_len) }
    })
}

/// What the answers came to on `records` — the settled records as the host stores them, JSON lines as
/// [`lowline_engine_learn`] reads — counted without content, by decided field, as JSON: `{ field: { decisions, answered,
/// accepted, corrected, rejected, filled, checked, checked_right, entered, entered_over_answer, accepted_other,
/// corrected_other, promised, promise_sum, right_weight, judged_weight, first_checks, first_checks_right,
/// first_checks_without_answer, audits, promise_display: [{ probability, shown_accepted, shown_corrected,
/// hidden_accepted, hidden_corrected }] } }`. Nothing is learned or changed.
///
/// # Safety
/// `engine` is a live handle; `records` is valid for the call; `result_len` points to one writable `usize`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_engine_usage(
    engine: *const LowlineEngine,
    records: LowlineStr,
    result_len: *mut usize,
) -> i32 {
    call(|| {
        // SAFETY: forwarded from the caller, for every pointer below.
        let engine = &unsafe { live(engine) }?.engine;
        let read = self::records(engine, unsafe { text(records, "records") }?)?;
        unsafe { set_result(written(&engine.usage(&read)), result_len) }
    })
}

/// The settled `records` — JSON lines as [`lowline_engine_learn`] reads — cut by the ISO week and form version each
/// decision was first settled in, with each cut's usage counts, as JSON: `{ decisions, cuts: [{ week, form_version,
/// usage: { field: counts as lowline_engine_usage writes them } }] }`. No value, text, settler or record id is in it;
/// the engine opens no connection. Nothing is learned or changed.
///
/// # Safety
/// `engine` is a live handle; `records` is valid for the call; `result_len` points to one writable `usize`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_engine_aggregate(
    engine: *const LowlineEngine,
    records: LowlineStr,
    result_len: *mut usize,
) -> i32 {
    call(|| {
        // SAFETY: forwarded from the caller, for every pointer below.
        let engine = &unsafe { live(engine) }?.engine;
        let read = self::records(engine, unsafe { text(records, "records") }?)?;
        unsafe { set_result(written(&engine.aggregate(&read)), result_len) }
    })
}

/// The counts of the settled `records` — JSON lines as [`lowline_engine_learn`] reads — for the ISO weeks over by `now`
/// (100-nanosecond ticks since the Unix epoch, UTC), to hand on as `source`, as JSON: `{ format, source, engine, gil,
/// decisions, cuts: [{ week, form_version, usage }], coarse: [field], unkept: [{ week, field, right, judged }] }`, the cuts as [`lowline_engine_aggregate`] writes them but with
/// each form version and field a number. It takes the place of the one before it from the same source. The library sends
/// it nowhere. Nothing is learned or changed.
///
/// # Safety
/// `engine` is a live handle; `records` and `source` are valid for the call; `result_len` points to one writable `usize`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_engine_share(
    engine: *const LowlineEngine,
    records: LowlineStr,
    source: LowlineStr,
    now: i64,
    result_len: *mut usize,
) -> i32 {
    call(|| {
        // SAFETY: forwarded from the caller, for every pointer below.
        let engine = &unsafe { live(engine) }?.engine;
        let read = self::records(engine, unsafe { text(records, "records") }?)?;
        let source = unsafe { text(source, "source") }?;
        unsafe { set_result(written(&engine.share(&read, source, now)), result_len) }
    })
}

/// Experimental. The decided fields whose suggestions stopped keeping their promise on the settled `records` — all of
/// them, JSON lines as [`lowline_engine_learn`] reads, in any order — as JSON: `[{ field, right, judged,
/// targetPrecision }]`, empty while every field keeps it ([`Engine::unkept`]). Nothing is learned or changed.
///
/// # Safety
/// `engine` is a live handle; `records` is valid for the call; `result_len` points to one writable `usize`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_engine_unkept(
    engine: *const LowlineEngine,
    records: LowlineStr,
    result_len: *mut usize,
) -> i32 {
    call(|| {
        // SAFETY: forwarded from the caller, for every pointer below.
        let engine = &unsafe { live(engine) }?.engine;
        let read = self::records(engine, unsafe { text(records, "records") }?)?;
        unsafe { set_result(written(&engine.unkept(&read)), result_len) }
    })
}

/// Experimental. How the suggestions of each decided field came back on the settled `records` (JSON lines as
/// [`lowline_engine_learn`] reads, in any order), value by settled value, as JSON: `[{ field, value, right, judged, unjudged,
/// givenInstead, before, since }]`, `givenInstead` left out when none was wrong ([`Engine::realized_values`]). Nothing is
/// learned or changed.
///
/// # Safety
/// `engine` is a live handle; `records` is valid for the call; `result_len` points to one writable `usize`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_engine_realized_values(
    engine: *const LowlineEngine,
    records: LowlineStr,
    result_len: *mut usize,
) -> i32 {
    call(|| {
        // SAFETY: forwarded from the caller, for every pointer below.
        let engine = &unsafe { live(engine) }?.engine;
        let read = self::records(engine, unsafe { text(records, "records") }?)?;
        unsafe { set_result(written(&engine.realized_values(&read)), result_len) }
    })
}

/// The values the settled `records` (JSON lines as [`lowline_engine_learn`] reads, in any order) hold for a closed choice
/// field that are not among its choices, read by today's codes, as JSON: `[{ field, value, records }]`, empty while there
/// is none ([`Engine::unlisted`]). Nothing is learned or changed.
///
/// # Safety
/// `engine` is a live handle; `records` is valid for the call; `result_len` points to one writable `usize`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_engine_unlisted(
    engine: *const LowlineEngine,
    records: LowlineStr,
    result_len: *mut usize,
) -> i32 {
    call(|| {
        // SAFETY: forwarded from the caller, for every pointer below.
        let engine = &unsafe { live(engine) }?.engine;
        let read = self::records(engine, unsafe { text(records, "records") }?)?;
        unsafe { set_result(written(&engine.unlisted(&read)), result_len) }
    })
}

/// Chooses the decided fields' thresholds again on the settled records — all of them, as the host stores them, JSON
/// lines as [`lowline_engine_learn`] reads — and learns them; the result is the tuning to store, Gil's as JSON.
///
/// # Safety
/// `engine` is a live handle used by nothing else during the call; `records` is valid for the call; `result_len`
/// points to one writable `usize`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_engine_tune(
    engine: *mut LowlineEngine,
    records: LowlineStr,
    result_len: *mut usize,
) -> i32 {
    // SAFETY: forwarded from the caller.
    unsafe {
        changing(engine, |engine| {
            let read = self::records(engine, text(records, "records")?)?;
            let tuning = written(engine.tune(&read));
            set_result(tuning, result_len)
        })
    }
}

/// The tuning [`lowline_engine_tune`] would choose on `records`, leaving the engine as it is: it only reads the engine,
/// so proposals go on alongside it — a host chooses on a worker this way and puts the result in with
/// [`lowline_engine_restore`]. The records should be the ones the engine has learned.
///
/// # Safety
/// `engine` is a live handle; `records` is valid for the call; `result_len` points to one writable `usize`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_engine_choose(
    engine: *const LowlineEngine,
    records: LowlineStr,
    result_len: *mut usize,
) -> i32 {
    call(|| {
        // SAFETY: forwarded from the caller, for every pointer below.
        let engine = &unsafe { live(engine) }?.engine;
        let read = self::records(engine, unsafe { text(records, "records") }?)?;
        unsafe { set_result(written(&engine.choose(&read)), result_len) }
    })
}

/// What to show for each decided field of record `id` that is still open, given its `values` so far — a JSON object
/// of a text, or a list of texts for a field that takes several, by field. `allowed` is a JSON object of the choices
/// this person may pick now, by field (empty text for none); a field it leaves out may take any value. The result is a
/// JSON array of proposals in the form's order: the suggestion and what it rests on, or why there is none. Refused for a
/// value in a shape its field does not take: a list of several for one that takes one, a text for a decided field that
/// takes several.
///
/// # Safety
/// `engine` is a live handle; the texts are valid for the call; `result_len` points to one writable `usize`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_engine_propose(
    engine: *const LowlineEngine,
    id: LowlineStr,
    values: LowlineStr,
    allowed: LowlineStr,
    result_len: *mut usize,
) -> i32 {
    call(|| {
        // SAFETY: forwarded from the caller, for every pointer below.
        let engine = &unsafe { live(engine) }?.engine;
        let id = unsafe { text(id, "id") }?;
        let values: BTreeMap<String, FieldValue> =
            json(unsafe { text(values, "values") }?, "values")?;
        let allowed = choices(unsafe { text(allowed, "allowed") }?)?;
        let proposals = engine.propose(id, &values, &allowed).map_err(refused)?;
        unsafe { set_result(written(&proposals), result_len) }
    })
}

/// What to show for the one decided field `field` of record `id`, given its `values` so far and `typed`, the text a
/// person has typed into it so far (empty text for none) — `values` and `allowed` as [`lowline_engine_propose`] reads
/// them. With text typed, only a value that begins with it is suggested, held to the threshold chosen for that many
/// characters. The result is the proposal as JSON, or `null` when `field` is not a decided field still open.
///
/// # Safety
/// `engine` is a live handle; the texts are valid for the call; `result_len` points to one writable `usize`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_engine_propose_field(
    engine: *const LowlineEngine,
    id: LowlineStr,
    values: LowlineStr,
    allowed: LowlineStr,
    field: LowlineStr,
    typed: LowlineStr,
    result_len: *mut usize,
) -> i32 {
    call(|| {
        // SAFETY: forwarded from the caller, for every pointer below.
        let engine = &unsafe { live(engine) }?.engine;
        let id = unsafe { text(id, "id") }?;
        let values: BTreeMap<String, FieldValue> =
            json(unsafe { text(values, "values") }?, "values")?;
        let allowed = choices(unsafe { text(allowed, "allowed") }?)?;
        let field = unsafe { text(field, "field") }?;
        let typed = unsafe { text(typed, "typed") }?;
        let proposal = engine
            .propose_field(id, &values, &allowed, field, Some(typed))
            .map_err(refused)?;
        unsafe { set_result(written(&proposal), result_len) }
    })
}

/// The fields a host's model may fill for a record holding `values` (as [`lowline_engine_propose`] reads them), with
/// `allowed` as it reads it: a JSON array of `{ name, kind, choices }` — the fields still empty that take one value,
/// with a closed choice field's choices narrowed to those this person may pick.
///
/// # Safety
/// `engine` is a live handle; the texts are valid for the call; `result_len` points to one writable `usize`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_engine_describe(
    engine: *const LowlineEngine,
    values: LowlineStr,
    allowed: LowlineStr,
    result_len: *mut usize,
) -> i32 {
    call(|| {
        // SAFETY: forwarded from the caller, for every pointer below.
        let engine = &unsafe { live(engine) }?.engine;
        let values: BTreeMap<String, FieldValue> =
            json(unsafe { text(values, "values") }?, "values")?;
        let allowed = choices(unsafe { text(allowed, "allowed") }?)?;
        unsafe { set_result(written(&engine.describe(&values, &allowed)), result_len) }
    })
}

/// What to show for each field the host's model answered — `answered`, a JSON object of its values by field — for a
/// record holding `values`: a JSON array of proposals, each a suggestion from elsewhere that is never put in on its
/// own, or why there is none (`not-a-choice`, `not-allowed`, `malformed`).
///
/// # Safety
/// `engine` is a live handle; the texts are valid for the call; `result_len` points to one writable `usize`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_engine_fill(
    engine: *const LowlineEngine,
    values: LowlineStr,
    allowed: LowlineStr,
    answered: LowlineStr,
    result_len: *mut usize,
) -> i32 {
    call(|| {
        // SAFETY: forwarded from the caller, for every pointer below.
        let engine = &unsafe { live(engine) }?.engine;
        let values: BTreeMap<String, FieldValue> =
            json(unsafe { text(values, "values") }?, "values")?;
        let allowed = choices(unsafe { text(allowed, "allowed") }?)?;
        let answered: BTreeMap<String, FieldValue> =
            json(unsafe { text(answered, "answered") }?, "answered")?;
        unsafe {
            set_result(
                written(&engine.fill(&values, &allowed, &answered)),
                result_len,
            )
        }
    })
}

/// What to show for the decided field `field` of record `id` once the host's model has judged what a proposal asked
/// for (`needs-judgement`, with the fields and values to read in its `asks`). `values` and `allowed` are as
/// [`lowline_engine_propose`] reads them; `ranked` is a JSON array of the model's values, best first, each
/// `{ value, probability, trusted }`. The result is the proposal as JSON — the judgement shown as the decider's answer
/// when it is trusted and among the choices — or `null` when `field` is not a decided field still open.
///
/// # Safety
/// `engine` is a live handle; the texts are valid for the call; `result_len` points to one writable `usize`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_engine_offer(
    engine: *const LowlineEngine,
    id: LowlineStr,
    values: LowlineStr,
    allowed: LowlineStr,
    field: LowlineStr,
    ranked: LowlineStr,
    result_len: *mut usize,
) -> i32 {
    call(|| {
        // SAFETY: forwarded from the caller, for every pointer below.
        let engine = &unsafe { live(engine) }?.engine;
        let id = unsafe { text(id, "id") }?;
        let values: BTreeMap<String, FieldValue> =
            json(unsafe { text(values, "values") }?, "values")?;
        let allowed = choices(unsafe { text(allowed, "allowed") }?)?;
        let field = unsafe { text(field, "field") }?;
        let ranked: Vec<ExternalCandidate> = json(unsafe { text(ranked, "ranked") }?, "ranked")?;
        let offered = engine
            .offer(id, &values, &allowed, field, &ranked)
            .map_err(refused)?;
        unsafe { set_result(written(&offered), result_len) }
    })
}

/// Settles record `id` as saved — its `saved` values (as [`lowline_engine_propose`] reads them) and `draft`, the JSON
/// of the account kept while it was written (empty text for a record written with nothing shown) — and `attest`,
/// what the host vouches for in place of the draft's own word on who settled it, its batch and which fields were drawn
/// for a check (`{ "by", "batch", "held": { field: probability } }`; empty text leaves the draft's word standing, and
/// given at all it replaces the draft's `by`, `batch` and checks even where it names none) — `by` a person or
/// the application (`LOWLINE_SETTLED_BY_…`) at `settled_at`, learns it, and gives back the record to store: one Gil
/// record as JSON, the line [`lowline_engine_learn`] reads back. Refused, with nothing learned, for a value the form does
/// not hold: a field it does not have, several values for one that takes one, a value none of a choice field's choices —
/// for a draft that says a suggestion was shown or held back for a field it does not have,
/// and for an `attest` that says a field was drawn for a check which the form does not decide, or with a probability
/// that is not above 0 and at most 1.
///
/// # Safety
/// `engine` is a live handle used by nothing else during the call; the texts are valid for the call; `result_len`
/// points to one writable `usize`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_engine_settle(
    engine: *mut LowlineEngine,
    id: LowlineStr,
    saved: LowlineStr,
    draft: LowlineStr,
    attest: LowlineStr,
    by: u8,
    settled_at: i64,
    result_len: *mut usize,
) -> i32 {
    // SAFETY: forwarded from the caller, for every pointer below.
    unsafe {
        changing(engine, |engine| {
            let id = text(id, "id")?;
            let saved: BTreeMap<String, FieldValue> = json(text(saved, "saved")?, "saved")?;
            let draft = text(draft, "draft")?;
            let mut draft: Draft = if draft.trim().is_empty() {
                Draft::new()
            } else {
                json(draft, "draft")?
            };
            let attest = text(attest, "attest")?;
            if !attest.trim().is_empty() {
                let attestation: Attestation = json(attest, "attest")?;
                engine.attest(&mut draft, &attestation).map_err(refused)?;
            }
            let by = match by {
                LOWLINE_SETTLED_BY_PERSON => SettledBy::Person,
                LOWLINE_SETTLED_BY_APPLICATION => SettledBy::Application,
                other => {
                    return Err(argument(format!(
                        "by is {other}, neither a person nor the application"
                    )));
                }
            };
            if result_len.is_null() {
                return Err(argument("result_len is null"));
            }
            let record = engine
                .settle(id, &saved, &draft, by, settled_at)
                .map_err(refused)?;
            set_result(written(&record), result_len)
        })
    }
}

/// The record to store for `id`, settled elsewhere — for a host that builds the engine's store from records kept
/// somewhere of its own: its `saved` values (as [`lowline_engine_propose`] reads them), `settled`, a JSON object of
/// how each decided field was settled (`"Accept"`, `"Correct"`, `"Enter"`, `"Fill"`, … — empty text for none; a decided
/// field left out was settled by a person with nothing in view), `checks`, a JSON object of the fields whose answer was
/// held back for a check while it was written, each with the probability it was drawn with (empty text for none), `draft`, the account of what
/// was shown as [`lowline_engine_settle`] reads it (empty text for none), and `settled_at`. One Gil record as JSON, the line [`lowline_engine_learn`] reads; nothing is learned. Refused for a
/// value, settlement or check the form does not hold, and for a check said in `settled`.
///
/// # Safety
/// `engine` is a live handle; the texts are valid for the call; `result_len` points to one writable `usize`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_engine_record(
    engine: *const LowlineEngine,
    id: LowlineStr,
    saved: LowlineStr,
    settled: LowlineStr,
    checks: LowlineStr,
    draft: LowlineStr,
    settled_at: i64,
    result_len: *mut usize,
) -> i32 {
    call(|| {
        // SAFETY: forwarded from the caller, for every pointer below.
        let engine = &unsafe { live(engine) }?.engine;
        let id = unsafe { text(id, "id") }?;
        let saved: BTreeMap<String, FieldValue> = json(unsafe { text(saved, "saved") }?, "saved")?;
        let settled = unsafe { text(settled, "settled") }?;
        let settled: BTreeMap<String, SettlementKind> = if settled.trim().is_empty() {
            BTreeMap::new()
        } else {
            json(settled, "settled")?
        };
        let checks = unsafe { text(checks, "checks") }?;
        let checks: BTreeMap<String, f64> = if checks.trim().is_empty() {
            BTreeMap::new()
        } else {
            json(checks, "checks")?
        };
        let draft = unsafe { text(draft, "draft") }?;
        let draft: Option<Draft> = if draft.trim().is_empty() {
            None
        } else {
            Some(json(draft, "draft")?)
        };
        let record = engine
            .record(id, &saved, &settled, &checks, draft.as_ref(), settled_at)
            .map_err(refused)?;
        unsafe { set_result(written(&record), result_len) }
    })
}

/// How each decided field's replays went when the thresholds were chosen, as JSON — an array of reports in the form's
/// order, each the field's thresholds with what the replay saw at them, a field answered from a prior with what the
/// prior promises and where it was measured (`prior`) — or `null` while none were chosen or restored and no prior is in
/// use.
///
/// # Safety
/// `engine` is a live handle; `result_len` points to one writable `usize`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lowline_engine_report(
    engine: *const LowlineEngine,
    result_len: *mut usize,
) -> i32 {
    call(|| {
        // SAFETY: forwarded from the caller, for every pointer below.
        let engine = &unsafe { live(engine) }?.engine;
        unsafe { set_result(written(&engine.report()), result_len) }
    })
}
