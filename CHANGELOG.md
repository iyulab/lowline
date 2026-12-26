# Changelog

All notable changes to this project are written here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.20.1] - 2026-12-26

### Security

- `<lowline-form>` asks for formdown 0.31.2 or later. Before it, a form shown with `body-html="escape"` could still run a
  script from an attribute of one of its fields, or cover the page with one. The one-file bundle in the package
  carries the new version. If you use `escape`, take this version, or update `@formdown/ui` in your lock file.

## [0.20.0] - 2026-12-26

### Added

- Rust: `lowline::gil` hands on the modules of Gil whose types it takes or returns — `decider`, `replay`, `schema`, `tuning`
  and `usage` — so a host fills `Record::settlements` (`lowline::gil::schema::SettlementKind`) or sets `Tune::rule` without a
  dependency on Gil of its own.
- How suggestions came back, value by settled value (experimental): how many of the last thirty judged were right, what was
  most often suggested in the value's place, and how many records were settled before and since it came into use. A field can
  keep its promise while one value's records are answered wrongly. Rust `Engine::realized_values`, C ABI
  `lowline_engine_realized_values`, .NET `LowlineEngine.RealizedValues` and `LowlineForms.RealizedValuesAsync`.
- `FieldReport` has `catching` for a field with values it must not miss: how many the chosen keys missed in the replay, how
  many every field as a key would have, and how many records were answered that those would have held back.

### Changed

- **A promise allows for its threshold having been picked on the answers it is measured on**, so a field suggested for only
  now and then promises less than before; one suggested for often, nearly the same. Thresholds and suggestions do not move.
  A stored tuning keeps its promises until the thresholds are chosen again. `optimism` in a threshold choice says how much
  came off.
- Rust: takes `iyulab-gil` 0.19 (from 0.18). **Breaking:** a `FieldReport` built by hand needs `catching: None`, and a
  `ThresholdChoice`, `optimism: 0.0`.
- The C ABI's version is 12. Use the native library built with your binding.

### Fixed

- Choosing the fields that key a decided field no longer picks fields that miss more of its values to catch (`mustCatch`) than
  every clue would.

## [0.19.0] - 2026-12-25

### Added

- .NET: `Draft`, the account of what a form showed, as a type — `Show` a proposal, `Decline`, `Hold` for a check, and the
  times, order, settler and batch. A host with a form of its own no longer writes the JSON by hand, where a misspelt name
  was read past and a suggestion taken was recorded as a value typed unprompted.
- A form's definition may say what changed between the editions of its code lists (`revisions`), so that records settled
  before a change teach by today's codes: a code is learned as the one it became, or left out of its field where it
  became no single one, while the rest of the record goes on teaching. Rust `Engine::with_revisions` (`Revisions`,
  `Revision`); C ABI and .NET read it in the definition. Rust: `Tuned` has a field more, `revisions`.
- The settled values that are not among their field's choices, with how many records hold each: a code the revisions missed.
  Rust `Engine::unlisted`, C ABI `lowline_engine_unlisted`, .NET `LowlineEngine.UnlistedValues` and
  `LowlineForms.UnlistedValuesAsync`.
- The documentation says that naming a form version changes no suggestion by itself.

### Changed

- .NET: `Settle`, `SettleAsync` and `Record` take a `Draft` where they took its JSON. **Breaking:** pass
  `Draft.Parse(json)` for a draft a page sent, or bind a `Draft` in the request type; `null` still says nothing was shown.
- A draft that says a suggestion was shown or held back for a field the form does not have is refused, and nothing is
  learned. The name was dropped before, and the value saved for the field that was meant counted as entered with
  nothing in view. Applies to Rust, the C ABI and .NET; what `<lowline-form>` sends is unaffected.
- The C ABI's version is 11: an older library would read past `revisions` without a word. Use the native library built with
  your binding.

### Fixed

- A field a draft lists as opened empty (`"opened": { "owner": "" }`) and that is saved empty is not settled. It was
  recorded as emptied by the person (`Revert`). `<lowline-form>` and Rust's `Draft::reopen` leave empty values out and were
  not affected.
- The README's web host names the two namespaces it needs, and says that thresholds chosen with `Choose` are put in with
  `Restore` before `Report` reads them. Followed as written, the first did not build and the second found `null`.
- .NET: the package's README takes a host with no web page from its first record to a suggestion taken, with the draft
  such a host keeps. The tests build and run that code.

## [0.18.0] - 2026-12-24

### Added

- .NET: a store says what it holds — `ILowlineStore.ReadScopesAsync`, every scope with a record, and `ReadRecordIdsAsync`,
  a scope's record ids without reading the records — so a host can compare them with its own data and forget the records
  whose source is gone. `SqliteLowlineStore` and `InMemoryLowlineStore` answer both. **Breaking:** a store of your own
  adds the two methods.
- Web: `<lowline-form body-html="escape">` shows HTML written in the form's body as text, for a form someone else wrote.
  The default, `trust`, renders it as before.

### Changed

- .NET: `Lowline.Sqlite` and `Lowline.Extensions.AI` name `Lowline` at exactly their own version; update the packages
  together, and NuGet warns (`NU1608`) when they differ. **`Lowline.Sqlite` 0.17.0 and earlier named only a minimum**, so updating
  `Lowline` alone builds but cannot load the older store, which lacks the two new methods — take both at this version.
- A field left without a suggestion because a value it must not miss (`mustCatch`) was settled before under one of the
  record's values that key it now says so: `must-catch` — Rust `Abstain::MustCatch`, .NET `Abstain.MustCatch`, and a note in the web
  package's English and Korean strings. It was reported as `unsure` before, though the records may be quite sure; which
  fields are suggested for is unchanged. **Breaking:** where you match every reason, or give the web element your own
  `Strings`, add this one. The C ABI's version is 10: use the native library built with your binding.

## [0.17.0] - 2026-12-23

### Added

- Thresholds are chosen again when one decided field's own settlements that teach grew or shrank by a tenth since the
  choice, while the number of records stayed — a field whose older values were handed over again as filled by the
  application, because its meaning changed, no longer keeps thresholds chosen on settlements that no longer count.
  `Engine::stale` answers Gil's `Stale::AttributeSettled { attribute, chosen, now }` (the .NET `Staleness` reason
  `tuning`, its detail `attribute_settled`). A field with fewer settlements than `minimum_answered`, then and now, is not
  judged apart. Tunings stored before this have no count by field, and are judged so from the next choice on.
- A suggestion that rests on another field's value names the settled record that settled it there last, so a host can open
  that record or show what else was settled in it: `record` beside `field` and `value` in a proposal's `basis` — Rust
  `Basis::Value { record }`, .NET `Basis.Record`, the web package's `Basis`. It is left out for a class of values, and
  never the record asked about. Whether the person may see that record is the host's to check. Rust: a pattern on
  `Basis::Value` that names every field takes `..` or `record`.

### Changed

- Rust: takes `iyulab-gil` 0.18 (from 0.16). Where you match every reason of `gil::tuning::Stale`, treat
  `AttributeSettled` as `Settled`. The settlement kinds `gil::COUNTED`, `gil::SETTLED` and `Counting::kinds` hand out are
  Gil's `SettlementKind`, which now has a kind `Picked` and is `#[non_exhaustive]`: a `match` on one needs a `_` arm.
  The C ABI, .NET and the web package are called as before.
- A tuning this engine stores names each field's settlements, which an engine before this one refuses — every start from
  that store then fails, with .NET `LowlineForms` every proposal as well. So while hosts on both versions share one store,
  the older ones do not suggest; and before going back to an older version, drop the stored tuning and choose again.
- A stored tuning in a shape the engine does not read, because another version of it wrote it, leaves the engine untuned,
  so its thresholds are chosen again; it was a refused input. From this version on, hosts on two versions can share one
  store, and going back needs nothing dropped, at the cost of choosing again at a start after the other version stored
  its own. Text that is no tuning is refused as before (C ABI `lowline_engine_restore`, .NET `LowlineEngine.Restore`).
- The web package takes `@formdown/ui` 0.31.
- The README says what met the target: the share of replayed answers that were right, not the suggestion in view.

## [0.16.0] - 2026-12-16

### Added

- What a host hands on about how its suggestions went (`ShareCounts`) also says which fields' suggestions can be a class of
  values (`coarse`) and — experimental — the weeks by whose end a field's suggestions had stopped keeping their promise, with
  how many of its last hundred were right (`unkept`), against the precision the suggestions are held to
  (`target_precision`). Fields are numbers, as before; no value, text or name is in it. Where
  someone agreed to the counts of 0.14.0 being handed on, tell them of these two. .NET `LowlineSharedCounts.Coarse` and
  `Unkept` (`SharedUnkept`) and `TargetPrecision`; Rust `gil::SharedUnkept`.
- .NET `LowlineForms` gives a form priors: `Define(form, definition, priors)` and `LowlineOptions.Form(name, definition,
  priors)` take thresholds measured elsewhere (`LowlineEngine.Prior`), which every engine of the form puts back as it
  starts, so a form whose records are still too few suggests from them all the same. A prior the form cannot take is
  refused as the form is defined — `LowlinePriorRefusedException` (an `ArgumentException`) with the `PriorRefusal` —
  and nothing is defined.

### Changed

- Rust: `gil::share` takes the target precision last. `Engine::share`, the C ABI and .NET are called as before.
- .NET: a form defined again with `LowlineForms.Define` — its choices changed, say — no longer takes its running engines
  out at once. Each is built anew in the background from the store, with what it learned and its thresholds, while the
  running one goes on answering; a save meanwhile waits for the new engine, so a value only the new definition takes is
  not refused, and a save under way when the form was defined again is learned by it. `WhenDefinedAsync` waits for the
  new engine to take over, and fails as building it did; the scope's engine is then built from the store on its next
  use. A form defined twice in a row answers by the later definition.
- .NET: thresholds chosen in the background by an engine taken out of use are no longer stored over those of the engine
  that took its place.

## [0.15.0] - 2026-12-12

### Added

- Input the engine refuses about one field says which field and why apart from the sentence, so a host can put it beside
  the field in its own words: .NET `LowlineRefusedException` (an `ArgumentException`) with `Refusal` — `Field`, `Reason`
  (`RefusalReason`: the form has no such field, it takes one value, it takes several, the value is none of its choices, …),
  the record, and the value where that says more; C ABI `lowline_last_refused`; Rust `gil::Refused`.

### Changed

- Rust `iyulab-gil` 0.16 (was 0.15).
- Rust: `gil::aggregate` and `gil::share` take the form's schema first (`gil::schema(name, &fields)`, or
  `Engine::schema`), which says the fields with classes. `Engine::usage`, `aggregate` and `share`, the C ABI and .NET are
  called as before.
- The C ABI version is 9. The NuGet package carries the native library that goes with it.
- Rust: the error of `gil::Engine::propose`, `propose_field`, `offer`, `settle`, `record` and `attest` is `gil::Refused`
  (a `String` before; `to_string()` gives it).
- NuGet `Lowline.Extensions.AI` depends on `Microsoft.Extensions.AI.Abstractions` 11.1.0 (was 11.0.1), and
  `Lowline.Sqlite` on `Microsoft.Data.Sqlite` 11.0.1 (was 11.0.0).

### Fixed

- A class held back for a check (a field with `coarse`) counts as right when the value settled lies in it. Every such check
  counted as wrong, so the usage counts and the weekly aggregate said too low a precision for the field. Suggestions and
  thresholds were not affected. Counts made before from such a field are to be made again from the records.
- .NET: `LowlineForms` builds an engine left broken by a call that failed partway again from the store on its next use.
  It kept the broken one, so the form's suggestions and saves failed until the host restarted. The call that broke it
  still throws. A save waiting meanwhile goes to the new engine, as one waiting while its form is defined again now does.

## [0.14.0] - 2026-12-08

### Added

- A host can hand on how its suggestions went without wiring it by hand, once for each week that is over: .NET
  `LowlineOptions.ShareCounts(source, receive)` (`LowlineSharing`, and `sharing` of `LowlineForms`). What `receive` takes,
  `LowlineSharedCounts`, is the aggregate of the finished weeks with the fields and form versions as numbers, the versions
  of the engine and Gil, and the host's name for the scope; it takes the place of the one before it from the same source.
  Off unless the host gives it, and off for a scope whose `source` is `null`; the engine opens no connection. A save
  neither waits for the receiver nor fails by it (`LowlineForms.WhenSharedAsync` waits). `LowlineForms.SharedCountsAsync`
  and `LowlineEngine.Share` give the counts without handing them on. Rust `gil::share`, `gil::Engine::share`
  (`gil::SharedCounts`, `gil::SharedCut`, `gil::SHARED_FORMAT`); C ABI `lowline_engine_share`.
- Experimental: the engine can say which decided fields' suggestions stopped keeping their promise — of a field's last
  hundred suggestions whose rightness came back (taken, changed, or held back and checked), fewer were right than the
  target precision less 0.15. It is what a code list revised without anyone telling the engine looks like: it goes on
  suggesting by the old meaning, and people keep changing it. A run of unusual records can look the same, so it is a
  reason to look at the field. Suggestions go on as before, and it does not make the thresholds stale: choosing them again
  does not mend a changed meaning, forgetting the records settled under the old one does. Rust
  `gil::Engine::unkept(records)`, answering `gil::Unkept`; C ABI `lowline_engine_unkept`; .NET
  `LowlineEngine.UnkeptPromises` and `LowlineForms.UnkeptPromisesAsync`, answering `UnkeptPromise`.
- npm `@iyulab/lowline-form`: the note of a suggestion names the field and its value as the form shows them — «As before
  with Customer Beta» for a field `cust` labelled so, a choice's name for its code. The element reads them from the form's
  text; a host that draws its own form gives `names` (`Names`) to `FormController` or `Session`.
- npm `@iyulab/lowline-form` carries Korean words, `koreanStrings` (in `/headless` too): give it as `strings`. The element
  takes `words` and gives it to formdown, for the words formdown shows of its own (`@formdown/core/words/ko`).

### Changed

- The aggregate's cuts within one week are in the order their form versions were first used (they were by the version's
  name), in Rust, the C ABI and .NET.
- The C ABI version is 8. The NuGet package carries the native library that goes with it.
- .NET: the constructor of `LowlineForms` takes `sharing` as a fourth, optional argument. Source that calls it compiles as
  before; an assembly compiled against 0.13.0 that calls it has to be compiled again (`MissingMethodException`).
  `AddLowline` is as it was.
- Rust: `gil::Engine::propose`, `propose_field` and `offer` answer a `Result`, whose error names a value in a shape its
  field does not take; they panicked on one before. A host that checks its values already adds `?` or `unwrap()`.

### Fixed

- A value in a shape its field does not take — a list for a field that takes one value, a text for a decided field that
  takes several — is refused as the caller's input (C ABI `LOWLINE_INVALID_INPUT`, .NET `ArgumentException`) by every call
  that takes values. It ended in a panic instead (`LOWLINE_PANIC`, .NET `InvalidOperationException`): proposing with
  either, and settling or learning a text for a decided field that takes several. The panic while settling also left the
  engine refusing every later call, so with .NET's `LowlineForms` one such save stopped a form's suggestions until the
  host restarted.
- npm `@iyulab/lowline-form`: the note of a suggestion says a value or field name as it is when it holds `$` or braces
  (`$$5` was shown as `$5`).

## [0.13.0] - 2026-12-07

### Added

- A field's report says how far its records came toward the minimum number of answers, so that while no threshold
  gathered it (`closest` is absent) a host can say «6 of 10» instead of only that they fall short: how many lookups
  found a candidate at any score (Rust `gil::FieldReport::candidates`, `candidates` in the C ABI report JSON, .NET
  `FieldReport.Candidates`, npm `FieldReport.candidates`), and how many independent answers those are worth
  (`effective_answered`, `effectiveAnswered` in JSON and npm, .NET `EffectiveAnswered`) — the number the minimum is
  judged on, fewer than the candidates when checks, which stand for the records they were drawn from, are among them.
- npm `@iyulab/lowline-form/headless`: `FormController` — the order of a record being written, for a host that draws
  its own form: it asks once typing pauses, drops an answer that comes after a newer one, takes and turns down
  suggestions, asks the host's model to judge what the records could not answer, and settles with when the record was
  opened and saved and the order its values arrived in. It reaches the host through a `Transport` — functions, so a host
  calls its own routes with its own auth (`LowlineClient` is one) — and tells the host what to draw through
  `subscribe`. `<lowline-form>` now stands on it; changing `data` or `audit` asks again for the record opened anew.

- A field can be answered from thresholds measured on records kept elsewhere — a prior, such as a sample shipped with
  a form — until its own records choose thresholds that stand. Rust `gil::Engine::restore_prior(Prior)` puts one back
  for one decided field and `gil::Engine::prior(field, source)` takes one out of an engine whose own thresholds for the
  field stand. `gil::Prior` is this crate's own plain data: the field, the score scale it was measured on
  (`gil::tuning::SCALE` — a Gil release that leaves every score as it was keeps it, and the prior stands), the field's
  keys and thresholds, and `gil::PriorPromises` — where it was measured, on how many records, and the
  precision it promises by layer. The prior is used while the field's own thresholds do not stand
  (`FieldReport::stands`) and set aside once they do, judged on the tuning the engine holds now; the tuning `tune`
  gives back, `choose` and `stale` owe it nothing, and the order a tuning, priors and records are put in does not
  matter. A prior measured on another score scale, for a field the form does not decide, or keyed on fields the form
  does not have is refused as a `gil::PriorRefused` saying which (`Scale`, `NotDecided`, `DoesNotFit`), for a host to
  tell the person in its own words; the C ABI answers it as the call's JSON result tagged by `kind` (status OK — a
  refusal is an answer), .NET as `RestorePrior`'s `PriorRefusal` (`null` when put back). A field it answers keeps its own report — its thresholds do not stand —
  with the prior's promises in `FieldReport::prior`, and each answer held to it carries its promise with the source in
  `Proposal::prior`. C ABI `lowline_engine_restore_prior` and `lowline_engine_prior`; .NET
  `LowlineEngine.RestorePrior` and `LowlineEngine.Prior`, `Proposal.Prior`, `FieldReport.Prior` (`PriorPromises`);
  npm `Proposal.prior`, `FieldReport.prior` (`PriorPromises`), and the form element says where a displayed promise was
  measured (`Strings.promisePrior`, «right {right} times in 10 like this in {prior}»). A settled record keeps a prior's promise
  apart from the field's own (Gil's `promises_carried`), so usage counts the answers made under a promise measured
  elsewhere apart (`carried_promised`, `carried_promise_sum`, `carried_right_weight`, `carried_judged_weight`; .NET
  `AttributeUsage.CarriedPromised` … with `CarriedPromise` and `CarriedRealized`): the draft keeps where the promise in
  view was measured (`Draft::prior`, written `prior` in a field — `show_proposed` and `hold_proposed` take it from the
  proposal, and npm `Draft.show` and `hold` from what is reported). An earlier release refuses a record line that
  carries `promises_carried`. A host serving forms through
  .NET `LowlineForms` (`MapLowline`) cannot give a prior yet — it restores the stored tuning only.

### Fixed

- `<lowline-form>` drops a suggestion answer that comes back after a newer one was answered; before, a slow answer to an
  earlier ask could replace what the form showed for the values typed since.

### Changed

- The C ABI version is 7 (was 6): a binding of this release needs a library of this release.
- `gil::Engine::settled` (C ABI `lowline_engine_settled`, .NET `LowlineEngine.Settled`) is described as what it
  counts: the records the engine holds, not how many taught it — a field the application settled on its own
  (`SettledBy::Application`) is held but teaches nothing. The count is unchanged.
- npm `Strings` has a new member, `promisePrior`: a host that gives the form element its own words adds it.
- `gil::Engine::report` reports a field answered from a prior as the prior was measured; it is `Some` for an engine
  that has no tuning of its own but uses a prior.
- Rust `iyulab-gil` 0.15 (was 0.13). It takes out experimental settings no part of this crate used; a schema or
  tuning an earlier release stored reads as before. A tuning records what its thresholds were chosen with — the target, the fewest
  answers, the settlements counted and the rule (`gil::Tune::asked`) — and `gil::Engine::stale` says `tuning: choice`
  when the engine is made with other ones: choose again. A tuning stored by an earlier release recorded none and is
  chosen again once. A tuning's JSON writes its fingerprints `schema` and `choice` as 16 hexadecimal digits of text; an
  earlier release does not read a tuning written by this one: to go back to 0.12.2, remove the stored tuning first (the
  store's tuning for each scope, not its records) — with it there, .NET `LowlineForms` fails with an
  `ArgumentException` (`tuning does not read`) when it starts the scope. Without it the thresholds are chosen again.
- A tuning keeps the settings it was chosen under (`Tuned::tune`, written `tune`), and `gil::Engine::stale` says
  `tune` (`Stale::Tune`) where Gil finds nothing but the engine is made with other settings — `typed_longest`,
  `similar_minimum_answered`, or the number of checks after which a field is counted on unprompted values
  (`Counting::SettledUntilChecked`), none of which Gil compares: choose again. A tuning stored without them is chosen
  again once. C ABI `lowline_engine_stale` answers `"tune"`; .NET `Staleness("tune")`. Not compared: a field whose
  checks have gathered past that number since the choice, so that it would now be counted otherwise — the tuning stands
  until the records grow or shrink by a tenth.
- A decided field saved as white space alone settles nothing: the record keeps neither a value nor a settlement for it
  (it kept the blank, which the decider learned as one more value), and a stored line that holds one is learned —
  and thresholds are chosen on it — as settling nothing. A judgement's blank value is left out of what is offered.

- npm `@iyulab/lowline-form` depends on `@formdown/ui` `^0.30.1` (was `^0.26.1`): a number field in a right-to-left
  page reads left to right, and its input carries the `number-input` part; a host's choice can say what its value
  means (`Choice.description`), and clearing a field's error no longer drops another id from its `aria-describedby`;
  a host can give a field's outline its own color (`--formdown-input-border-color`) apart from section and table lines;
  a focused select shows its value when its choices change, a field declared `disabled` stays disabled under
  conditions, and text typed beside a field's «other» choice is the field's value.
- NuGet `Lowline.Extensions.AI` depends on `Microsoft.Extensions.AI.Abstractions` 11.0.1 (was 11.0.0).

## [0.12.2] - 2026-11-16

### Fixed

- .NET `LowlineForms.Define` and `LowlineOptions.Form`: a definition that is not JSON is refused with an
  `ArgumentException` naming the form (`Form '<name>' is refused: its definition is not JSON (…)`, the parser's
  `JsonException` inside), as documented — it used to escape as a bare `JsonException`. A definition that is JSON but
  not an object now names the form the same way.

### Changed

- .NET packages: `Lowline.Sqlite` now depends on `Microsoft.Data.Sqlite` 11.0.0 and `Lowline.Extensions.AI` on
  `Microsoft.Extensions.AI.Abstractions` 11.0.0 (both still target `net10.0`). Rust: `iyulab-gil` 0.13.1.
- `samples/aspnet`: the aggregate screen opens each field with its decisions, split into those with a suggestion ready
  and those the engine abstained on, each total over the rows that make it up; the card's header names the busiest
  field's count.

## [0.12.1] - 2026-11-09

### Added

- **`lowline::gil::Record`**: the record line a host stores, re-exported, so a host that keeps its lines as JSON reads
  them back for `aggregate`, `tune` or `Engine` with `serde_json::from_str::<lowline::gil::Record>` — without depending
  on `iyulab-gil` itself, at a version that could differ from the engine's.

### Documentation

- The README's aggregate section is whole on its own: where `forms` and `engine` come from in .NET, and how a Rust host
  reads its stored lines back.
- The dashes and arrows in this changelog's entries for 0.1.0 to 0.9.0 read as written again — they had been
  stored encoded twice.

## [0.12.0] - 2026-11-09

### Added

- **The aggregate a host may send on: usage counts by week and form version, with no content.**
  `lowline::gil::aggregate(&records)` (and `Engine::aggregate`; `lowline_engine_aggregate` in the C ABI;
  `LowlineEngine.Aggregate` and `LowlineForms.AggregateAsync` in .NET) cuts the settled record lines by the ISO week each
  decision was first settled in and its `form_version`, and counts each cut with `usage`:
  `{ decisions, cuts: [{ week, form_version, usage: { field: counts } }] }`. No value, text, settler or record id is in
  it, and the engine sends it nowhere. Every line of a decision goes into the cut of its first settlement, so a later
  audit is counted as an audit of it and not as a decision of its own.

- **The usage counts tell first checks, audits and the promise-display arms apart** (iyulab-gil 0.13):
  `AttributeUsage` gains `first_checks`, `first_checks_right`, `first_checks_without_answer` (it should stay 0),
  `audits` and `promise_display` (accepts and corrections with the promise displayed or not, per draw probability;
  `PromiseDisplayUsage` in .NET). A check made later on a decision already settled is no longer counted as another
  decision.

- **The element can be opened for an audit.** `<lowline-form audit="0.1">` — the probability the host drew the record
  with — shows nothing the first settler or the decider said: every decided field's answer is held back with that
  probability as a check, and no other suggestion, note or judgement is shown. Open the record with only the values it
  does not decide, and name the second person with `settled-by`.

- **`Lowline.Extensions.AI`: the host's model over a `Microsoft.Extensions.AI` chat client.** `UseChatClient(client)` (or
  `new ChatClientLowlineModel(client)`) fills forms from what a person wrote and showed — attachments are handed to the
  client as data — and judges a decided field the records could not answer, trusting a value from `TrustFrom` (0.7). It
  sends the client the engine's request and nothing else. A client whose `ChatClientMetadata.ProviderUri` names another
  machine is refused unless `AllowRemote` is set, so what people write stays on the machine unless the host says
  otherwise. A host that implements `ILowlineModel` itself is unaffected. An answer in another shape than the one asked
  for — not JSON, a probability in quotes or out of range, a value not among the choices — suggests nothing and never
  throws; values read leniently are not taken. Every answer is counted on the counter `lowline.model.answers` of the
  meter `Lowline.Extensions.AI` (`ChatClientLowlineModel.MeterName`, `AnswersCounter`), tagged `answered`, `unknown`
  (the model said it could not tell) or `unreadable` with the reason, so a host can tell a model that answers in a shape
  the engine cannot use from one that does not know. A value skipped in an answer whose other values were kept is
  counted on `lowline.model.values.skipped` (`SkippedCounter`) with the reason.

- **The record says whether a suggestion's promise was displayed.** A draft reports, for the suggestion shown, whether
  its promise was displayed beside it and the probability it was drawn to be displayed with (`Draft::show_promise` with a
  `PromiseShown`; `promise_shown` in a field of the draft's JSON), and the record carries it as `promise_shown` for an
  answer shown — not for a check, whose answer was not displayed. `PromiseDisplay { rate }` draws it at random, before
  the answer is looked at (`PromiseDisplay`, `PromiseShown` in .NET), so the records can tell how displaying the promise
  changes what people settle. The report stands until another suggestion is shown for the field or its answer is held
  back. The element reports it for each answer that carries a promise.

- **The element can show a suggestion's promise, for a share of suggestions the host sets.** `<lowline-form
  promise-rate="0.5">` shows, beside half of the suggestions that carry a promise, how often a suggestion like it has been
  right — as a count out of ten, rounded down ("right 8 times in 10 like this"; `Strings.promise`). It is drawn once for
  each suggestion a field shows and the draw goes into the record, so a host can compare what people settled with the
  promise in view and without it before showing it to everyone. Off (`0`) by default: the element shows no promise and
  reports `shown: false` at probability 0, as before.

- **The element says why an empty decided field has no suggestion.** `<lowline-form>` shows a note beside a decided
  field the engine abstains on — needs a judgement, not sure enough, nothing settled yet, never suggested for, among
  others — and, when a judgement was asked for and gave nothing it can show, or a value filled from what the person
  wrote cannot go in the field, says so. A field that holds a value, or one held back for a check
  with its group, shows no note. Before, such a field looked like one nothing is ever suggested for.

### Changed

- `@iyulab/lowline-form` takes `@formdown/ui` 0.26.1, which keeps a key typed right after moving into a field.
- **A store keeps every line a record was settled with.** `ILowlineStore.AddRecordAsync` no longer replaces the record of
  the same id: a record reopened and saved again, or audited, keeps its earlier lines, so the engine learns from the
  latest and counts a later check as an audit of the first settlement. `ReadRecordsAsync` gives every line;
  `ForgetBeforeAsync` removes the records last settled before the date, with all their lines; `ForgetAsync` removes every
  line of the record. `InMemoryLowlineStore` and `SqliteLowlineStore` both do so; a SQLite database made by an earlier
  version (`lowline_records` keyed by id) is made again on first use, its rows kept. A host with its own
  `ILowlineStore` keeps each line in the same way.
- iyulab-gil 0.12 → 0.13.

- **The element no longer puts a suggestion in before the person takes it, unless the host asks.** A value in a field
  reads as the person's own; a suggestion now stays beside its field until taken. A host that wants the engine's
  `prefill` honored sets `prefill` on the element — and a value put in that way and saved unchanged is settled as taken.

- **A judgement's note says what it rests on.** The default note of a value the host's model judged reads "Judged from
  this record's values — no settled record answers it" instead of "Suggested from what was written".

- **`Strings` takes the abstain notes.** A host that gives its own `strings` adds `abstain` (a text for each reason, an
  empty one to show no note), `judgedNothing` and `promise`; `englishStrings` has them all.

- **The `gil` feature uses `iyulab-gil` 0.12.** A host that names Gil's types alongside the engine's moves its own
  `iyulab-gil` dependency to 0.12 too. What the engine proposes and learns is unchanged; Gil 0.11 replays less when
  settlements arrive out of order or records are forgotten, and keeps its memories in less space, and Gil 0.12 reads a
  record's `promise_shown`. A store written from here may carry `promise_shown`, which a decider older than
  `iyulab-gil` 0.12 refuses: take 0.12 or later on every reader of the store.

### Fixed

- **A suggestion turned down stays out of view for the rest of the record.** `<lowline-form>` showed a suggestion the
  person turned down again once another suggestion had come and gone for the field — type a customer, turn the owner
  down, type another customer, then the first again. It now stays turned down in that record, and the draft says so
  when it comes back (`declined: true`), so the record counts the turn-down. A new record starts with none.

- **`strings` changed while a record is written take effect at once.** They waited for the next record.

- **A draft whose check is drawn with an impossible probability is refused.** A field of a draft's JSON held back with
  `held` 0, below 0 or above 1 was taken, and the check counted as infinitely many values, or as fewer than one; it is
  now refused when the draft is read.

## [0.11.0] - 2026-11-01

### Added

- **A judgement from outside the records is trusted from a score the records choose.** The host's model has its own scale,
  and what it says of itself (`trusted`) was all the engine had. Now the score a judgement gave an answer that was shown
  is kept on the record of the case (`Proposal::score`, `Draft::score`, the record's `scores` entry — written only for an
  answer that came from a judgement), and once enough cases are settled `Engine::tune` chooses, as it does for the
  records' own layers, the score from which the judgement is right often enough (`FieldReport::judgement`). From then on
  `Engine::offer` trusts a judgement at or above that score whatever the model said of itself, and `Proposal::promise`
  carries the precision to expect of it. Before a score stands — too few cases — nothing changes: the judgement is trusted
  by its own measure and has no promise. A tuning stored before has no such score and is read as before.
  A store written from here carries `scores`, which a decider older than `iyulab-gil` 0.10 refuses: take 0.10 or later
  on every reader of the store.

- **A fill request can carry what a person showed.** `LowlineFillRequest.Attachments` holds `LowlineAttachment`s (media
  type, bytes, name) for the host's model to read — a photo of a nameplate, a scan — beside or instead of text;
  `LowlineForms.FillAsync` takes them (`attachments`, before the cancellation token) and asks the model when either is
  given. The engine reads none of it and keeps none of it: the model's values are suggestions from elsewhere, as for text.
  The route `POST {form}/fill` of `bindings/web` takes `attachments` (base64 `data`), the element's `fill(text,
  attachments)` and the client's `fill` send them, and the reference host serves them.
- **The `Lowline` package carries the native library for Alpine Linux** (`linux-musl-x64` and `linux-musl-arm64`; it had six
  runtimes, now eight). Until now an Alpine process picked the glibc library for `linux-x64`, which does not load there.
  The library is dynamic against musl and needs `libgcc` at run time, which the .NET images for Alpine have; a bare
  Alpine image needs `apk add libgcc`. The release builds it in an Alpine image on each architecture and loads it from the
  packed package in a .NET image for Alpine before anything is published; CI builds and loads it on every push.

### Documentation

- The README names the way in for a host's existing history (`Record` and `Learn`, only rows a person actually settled)
  and says why a record the application wrote on its own (`SettledBy.Application`) teaches no suggestion.
- The README and `LowlineForms.SettleAsync` say that a server which is the trust boundary always gives an
  `Attestation`: without one the draft's settler, batch and checks are the client's words.

### Changed

- **Breaking:** `Lowline.AspNetCore` is no longer built or published. The engine does not host a web server; the host is
  built by whoever runs the engine, over `LowlineForms`, and the next hosts (a framework's own, a desktop sidecar) are
  not served by a second implementation of the same rules here. The endpoints are now the reference host in
  `samples/aspnet` (`LowlineEndpoints.cs`: `AddLowline`, `MapLowline`, `LowlineWebOptions`), tested against the same routes;
  copy the file, or serve the routes yourself. The routes the form element speaks are written in `bindings/web/README.md`
  as the contract a host implements. To move off the package: drop the `Lowline.AspNetCore` reference, add the
  file, and change `using Lowline.AspNetCore;` to your own namespace. 0.10.0 of the package stays on NuGet.
- The wire shapes a host carries are public so a host does not write them again: `LowlineJson` (the engine's
  source-generated serializer context for proposals, the report, usage, values and `Attestation`) and
  `FieldValue.FieldValueConverter` (a host's own serializer context can only name accessible converters).
- **Behaviour change:** an attestation that names a field the form does not decide is refused. `Attestation.Held` (`held`
  in the C ABI, `Attestation.Held` in .NET) used to accept any field name: one the form does not have, or has but does not
  decide, was dropped without a trace, so a mistyped name turned the check the host believed it had drawn into a record
  with none — and the answer held back for the field it meant was dropped with it. `Engine::attest` (used by
  `lowline_engine_settle`, `LowlineEngine.Settle` and `LowlineForms.SettleAsync`) now refuses it, as `Engine::record`
  already refuses a check for a field the form does not decide, and nothing is learned. A host that passed such a name
  must pass the field it meant. `Draft::attest` alone still does not know the form; a Rust host settling through `Engine`
  uses `Engine::attest`.
- Builds on `iyulab-gil` 0.10 (it was 0.9). Nothing in the engine's own surface changes with the bump; a tuning stored
  under 0.9 is read and put back as it was.

### Fixed

- A probability that is not a number (NaN, infinity) in `Attestation.Held` or in the checks of `LowlineEngine.Record` is
  refused with the engine's words ("not a probability above 0 and at most 1"); it surfaced as the JSON serializer's message.

## [0.10.0] - 2026-10-28

### Changed

- **Behaviour change:** a field that takes several values is no longer decided by inference — only where the form declares
  it. Its settlements are `Set` whether or not a suggestion was in view, so the default count (values entered with nothing
  in view, and checks) never saw one and its thresholds were never chosen: it showed nothing, however regular the records.
  A declared field of this kind is counted on every value a person settled (`Counting::Settled`, reported as `counting`).

### Fixed

- A field that takes several values is never drawn for a check. It is settled as a set, which cannot be a check, so
  the answer was held back from the person for nothing and the record said a suggestion was in view that was not.
  `Proposal` gains `several` (`Several` in .NET and the web client); `Recheck::draw` and the element leave such a field
  alone.
- A tuning stored before a class could be promised by the similar records is chosen again when the engine restores it,
  rather than trusted with a class that carries no promise.
- A class suggested from the similar records layer (a field with a coarse level) now carries that layer's promise; it
  carried the key layer's, or none where the keys back no class. `FieldReport` gains `coarse_similar` (`coarseSimilar` in
  .NET and the web client) — the threshold at which the similar records layer is trusted for the class.

### Added

- **Breaking (source):** `LowlineForms.SettleAsync` takes `attestation` before `cancellationToken`; a call that passes the token
  by position must name it (`cancellationToken: ct`) or pass `null` first.
- `Attestation` (`Draft::attest`, C ABI `lowline_engine_settle`'s new `attest` text, .NET `LowlineEngine.Settle`'s `attestation`,
  `LowlineForms.SettleAsync`'s `attestation`, `LowlineWebOptions.Attest`): what a host vouches for about a record in place
  of what the form being measured says of itself — who settled it (an opaque id), its batch, and the fields the host
  drew for a check with the probability each was drawn with. Given, it replaces the draft's own settler, batch and
  checks even where it names none; left out, the draft stands as before. A probability that is none is refused. The C ABI
  is version 6 (`lowline_engine_settle` takes `attest` after `draft`; empty text for none).

## [0.9.0] - 2026-10-27

### Changed

- **Breaking:** `Engine::record` takes the account of what was shown, `draft: Option<&Draft>`, after `checks`, so a host that
  keeps its records somewhere of its own can give a record the same detail `Engine::settle` writes: the answer in view,
  its layer and promise, the time to settle, the order values arrived in, who settled it and the batch. What the draft
  does not report is left out. Unlike `settle`, `record` does not stamp the form's version — the engine knows the one it
  holds now, not the one the record was settled under. Pass `None` for the record it gave before. The C ABI is version 5
  (`lowline_engine_record` takes `draft` after `checks`; empty text for none), and .NET `LowlineEngine.Record` takes an
  optional `draft` JSON text last, as `Settle` does.

## [0.8.0] - 2026-10-27

### Added

- A settled record carries what Gil's record line can hold beyond how each field was settled, from what the draft
  reports. New on `Draft`: `show_proposed` and `hold_proposed` (the layer and promise of the answer in view, or held
  back for a check), `open_at`, `save_at` and `reach` (times on the host's own steady clock, in milliseconds),
  `arrived` (the order values arrived in), `settled_by` (an opaque id, no name) and `in_batch`. `Engine::settle` writes
  them as `suggested`, `sources`, `promises`, `settle_ms`, `open_ms`, `settled_by`, `arrival` and `batch`, and
  `Engine::with_form_version` names the version of the form's code lists (`form_version`). `gil::annotate` does the
  same for a host that builds its records with `gil::record`. A draft that reports none of it gives the record it
  gave before, and the draft's JSON gains only the keys that were reported.
- The `lowline-form` element reports them: the layer and promise of what it shows, when a field was reached or its
  suggestion came into view, the order values arrived in, and the save. Its new `settled-by` and `batch` attributes
  (`Session.beforeSave` in the headless build) name who saved and the batch. A definition may carry `formVersion`
  (.NET `LowlineEngine.Create`, the C ABI) so every settled record names the version of the form's code lists.
- `Audit` (Rust, .NET): a settled record drawn at a rate, off by default, to be settled once more by another person who
  sees neither the first settler's values nor the decider's answer. Its `draw(roll)` answers the probability to hold the
  record's decided fields back with (`Draft::hold_proposed`, then `settled_by` for the second person); the record is
  settled again under its id as checks, which is how well each person settles can be told from the answers alone.

- `Engine::usage(records)` (C ABI `lowline_engine_usage`, .NET `LowlineEngine.Usage` returning `AttributeUsage` per field)
  counts what the answers came to on the stored record lines, without content: how often an answer was offered, how
  people settled it, and the precision it realized beside the one it promised. The C ABI version is 4.

### Changed

- The `gil` feature takes `iyulab-gil` 0.9. `gil::decision` now builds the record line Gil counts usage from
  (`gil::schema::Record`) instead of the removed `usage::Decision`, so its result is passed to `gil::usage::usage`
  by reference, and a rejected suggestion is an answer shown with no settlement. Rust callers of `decision` adjust.
- The C ABI takes its status codes, buffer rules and handle rules from the `iyulab-ffi-support` crate instead of a copy
  of its own; the exported functions and their numbers are unchanged. A panic inside a call stays quiet on the host's
  stderr while a panic elsewhere in the process still reaches the panic hook that was set before.

## [0.7.0] - 2026-10-24

### Added

- Each proposal names its group of fields settled together (`together` — .NET `Proposal.Together`, web `together`),
  and `Draft::hidden` (.NET `Recheck.Hidden`) answers the fields of a round to hide for a check: each field held back
  and the open fields of its group. The web element hides them the same way.
- A report says how many settled records its thresholds were chosen on (`chosenOn` — .NET `FieldReport.ChosenOn`,
  Rust `FieldReport::chosen_on`): records settled since are answered from but not yet in the replay. A tuning stored by
  an earlier version reports it from the tuning.

### Changed

- The web element takes `@formdown/ui` 0.26, which reads `suggest:together`.
- A form the engine refuses is refused when it is defined — `LowlineOptions.Form` (so in `AddLowline`) and
  `LowlineForms.Define` throw `ArgumentException` naming the form — instead of every request for it answering 400 with
  the same message.

### Fixed

- Records saved while thresholds were being chosen again are no longer left out of the choice until the next save:
  asked again while a choice runs, `LowlineForms` chooses once more after it if the thresholds still do not stand
  (before, the request was dropped, and a burst of saves could leave thresholds chosen on its first few records).
- A field held back for a check no longer leaves the fields settled together with it showing their suggestions. The
  value checked is counted as one written with nothing in view, which the suggestion beside it made untrue.

- A group of fields settled together no longer hides a sure field behind one that only waits for it. Where the open
  field without a suggestion would be answered once the group's other fields took the values suggested for them — an
  occupation resting on the industry, both empty — the records are not unsure of it yet, so the industry is shown and
  the occupation is asked again once the industry is settled. A field that stays unsure even then still holds the
  group. Before, both stayed empty until a person filled the sure one with nothing in view.

## [0.6.0] - 2026-10-24

### Added

- Fields settled together: a field's `together` (formdown's `suggest:together`) names a group of decided fields — an
  industry and an occupation, a class and its detail. Where one open field of the group is shown no suggestion, the
  others are shown none either: `Abstain::Together` (.NET `Abstain.Together`, web `'together'`), with the fields that
  held them back in `Proposal::with` (.NET `With`, web `with`). The held fields keep their thresholds and promises; they
  are only not shown, and never put in. A field the person has filled is no longer open and is not counted, so asked
  again once the unsure one is settled, the others are shown. `propose_field` without text typed answers as `propose`
  does. A group only one field is in is refused (`SchemaError::TogetherAlone`).

### Changed

- **Breaking (Rust):** `Abstain` has a variant more (`Together`), so a `match` over it needs an arm, and `Proposal` and
  `Field` have a field more (`with`, `together`), so a struct literal needs it — `..Proposal::abstain(…)` and
  `Field::new` give the empty value.
- The web element takes `@formdown/ui` 0.25.

## [0.5.0] - 2026-10-24

### Added

- A host reads how far each form's records have come: `LowlineForms.ReportAsync(scope)` and `GET {form}/report`
  (`MapLowline`) answer, per decided field of the memory space, the thresholds chosen and what the replay saw at them —
  precision, the share answered, the promise over the latest records, how many checks — or how close it came; the web
  client has `report(form)` with the `FieldReport` type. Counts and rates only, never a record's values. Before, only
  the low-level `LowlineEngine.Report` said it, and a host on the routes could not show its people whether a suggestion
  had earned trust.
- A suggestion carries its promise: `Proposal.promise` (Rust, .NET `Proposal.Promise`, web `promise`) is how often an
  answer of that kind for the field has been right — the replay's promise at the threshold it was held to: the key
  layer's, the threshold for the characters typed, the coarse level's for a class, or the similar records layer's. Left
  out for a judgement from outside the records, a value from elsewhere, and before thresholds are chosen.
- `lowline::gil::decision` carries the proposal's promise, so Gil's `usage` counts set the precision the answers
  realized beside what they promised (`AttributeUsage::promise`); it was always `None`.

### Changed

- **Breaking (Rust, feature `gil`): the decider is `iyulab-gil` 0.8.** The Gil schema an engine hands out
  (`Engine::schema`, `lowline::gil::schema`) has private fields: read it with `schema.name()` and
  `schema.attributes()`, and build a changed one with `gil::schema::Schema::new`. Answer sources in Gil's own vocabulary
  are `Source::KeyMemory` and `Source::SimilarRecord`; the engine's `Layer` is unchanged. The .NET and web bindings and
  the C ABI are unchanged.
- Choosing thresholds is about four times quicker on a large history: on 10,000 settled records, `Engine::tune` took
  2.9 s instead of 12.1 s, with the same choices (Gil 0.8's key layer and replays).
- `Engine::restore` does not put back a tuning the form can no longer take — one naming a key field the form has
  dropped. The engine stays untuned and `Engine::stale` says so, where it used to set the old settings on the new form.
- `Engine::forget` takes a record out of the decider's memories (Gil's `Decider::remove`) instead of learning an empty
  record in its place, so a forgotten record is never offered again as a similar record.
- **Breaking: a save the form cannot hold is refused, and nothing is learned.** `Engine::settle` (Rust) now returns
  `Result`; it refuses a value for a field the form does not have, several values for a field that takes one, and a
  value of a choice field that is none of its choices (a field marked `open` keeps taking others) — the checks
  `Engine::record` already made, plus the choices. `Engine::record` (a record settled elsewhere, earlier) still takes a
  choice the form has dropped since — that is history, and is never suggested. Before, such a value was stored and learned as
  a person's confirmation, and a misspelt field name was dropped without a word. Through the C ABI and .NET
  (`LowlineEngine.Settle`, `LowlineForms.SettleAsync`) it is `INVALID_INPUT` / `ArgumentException`; `POST {form}/settle`
  answers 400 with the message. To move: `engine.settle(…)?` in Rust; a host whose saves can hold values outside the
  form marks those choice fields `open` or fixes the values before settling.
- `POST {form}/fill` and `judge` without a model (`UseModel`) still answer 404, now with a problem body saying no
  model is configured, so a host can tell it apart from a form that is not defined.

## [0.4.0] - 2026-10-23

### Added

- .NET's `Recheck` draws a decided field for a check as the Rust `Recheck` does: `new Recheck(rate).Draw(proposal, roll)`
  answers the probability to give `LowlineEngine.Record` among its checks, or `null` — only a value the decider would
  show is drawn. A host that writes its own form no longer restates the rule.
- An engine forgets records deleted since it learned them: `Engine::forget(ids)` (`LowlineEngine.Forget`,
  `lowline_engine_forget`) takes back what they taught, so a host that keeps its engine between changes to its records
  need not learn all the rest again after a deletion. An id never learned is passed by.

### Changed

- `ILowlineStore.ForgetBeforeAsync` gives the ids of the records it removed, not their count, so `LowlineForms` can have
  a running engine forget them. A host with a store of its own returns the ids (`Lowline.Sqlite` reads them with
  `DELETE … RETURNING id`). `LowlineForms.ForgetAsync` and `ForgetBeforeAsync` no longer stop the scope's engine to
  learn every remaining record again on its next use: it forgets what went, and chooses its thresholds again in the
  background when the rest no longer bear them out.
- A record settled elsewhere carries its checks: `Engine::record(id, saved, settled, checks, settled_at)` takes the
  fields whose answer was held back for a check while the record was written, each with the probability it was drawn
  with, and settles them as checks — the same line a draft that held them back makes. A host that keeps its records
  somewhere of its own and draws checks can now build the engine's store from them. `LowlineEngine.Record` takes them as
  an optional last argument, and .NET's `SettlementKind` gains `Check`. A check said among the settlements is still
  refused: it carries its probability. The C ABI is version 3 (`lowline_engine_record` takes `checks`).

## [0.3.0] - 2026-10-23

### Added

- `LowlineWebOptions.Saved`: a host that stores its records through its own API reads a record back from its own
  store, and `settle` learns that — not the values the request carries. A record the host has not stored is 404 and
  nothing is learned, so a request cannot have values learned as a person's that were never saved. The form element's
  `settle()` sends only the account of what was shown, for such a host.
- `@iyulab/lowline-form/headless`: `Draft`, `Session`, `LowlineClient` and their types without the element — it brings
  in neither Lit nor formdown, so a host drawing its own form ships a few kilobytes instead of both. The package
  declares which of its files register the element (`sideEffects`), so a bundler drops what is not used.
- Counting a field on every settled value until its checks gather: `Counting::SettledUntilChecked { checks }`
  (`"counting": {"settled-until-checked": {"checks": 20}}`) counts each decided field on every value a person settled
  until `checks` checks of it are among the records, then only on values settled with nothing in view and checks — for
  a host that draws checks rarely, so a field is not left with nothing to count while they gather. A field's report
  says how many checks it has (`checks`) and how it was counted (`counting`; `Counting` in .NET).

### Changed

- `LowlineClient.settle(form, id, draft, saved?)`: the draft comes before the values, which a host reading its own
  records leaves out (was `settle(form, id, saved, draft)`). A `settle` request with no `saved` values to a host that
  reads none of its own is refused (400).
- `Counting::kinds(checked)` takes the number of checks of the field; `Counting::resolve(checked)` says which of the
  two countings that makes it.

### Fixed

- The npm package `@iyulab/lowline-form` carries the license text (`LICENSE`), not only its name, as the NuGet packages
  and crates do: a host gathering the notices of what it bundles finds the text in the package.

## [0.2.0] - 2026-10-23

### Added

- Asking for one field while a person types into it: `Engine::propose_field` takes the text typed so far and suggests
  only a value that begins with it, held to the threshold chosen for that many characters. A field picked from choices,
  or typed past the lengths chosen for, is answered nothing while typed into (`unsure`). Also
  `lowline_engine_propose_field`, `LowlineEngine.ProposeField` and `LowlineForms.ProposeFieldAsync`. `Tune.typedLongest`
  (3 by default; 0 chooses none) bounds the lengths.

- Records settled elsewhere: `Engine::record` makes the line to store for a record kept somewhere of the host's own
  (files, an existing database) — its values, how each decided field was settled, and when — without learning it, so a
  host builds the engine's store from its own records and hands the lines to `learn` together. A decided field left out
  was settled by a person with nothing in view; a check is refused (it is drawn while a record is written). Also
  `lowline_engine_record`, `LowlineEngine.Record` and the `SettlementKind` enum.

- How each decided field's replays went: `Engine::report` (and `lowline_engine_report`, `LowlineEngine.Report`) gives,
  per field, the threshold chosen with the precision, answer rate, answers, lookups and promise the replay saw at it —
  or, when none was right often enough, the closest it came — with the fields that key it, its thresholds for each
  length typed, its coarse level's and the similar records layer's (and whether that layer is offered). It is kept
  with the tuning, so an engine restored from storage reports the same.

- Which settlements a field's precision is counted on: `Tune.counting` — `unprompted` (the default, as before: values
  settled with nothing in view, and checks) or `settled` (every value a person settled, a suggestion taken or changed
  included). Without checks the default never meets the engine's own misses — where people take or correct what it
  offers it can promise more than it keeps, and run out of values to count on the fields it answers best; a host that
  does not draw checks (`Recheck`) counts `settled`.

### Changed

- `tune` chooses every threshold the decider answers with, in the order a suggestion leans on them: how readily each
  field's keys are believed after a few settlements, the fields that key a decided field, its key and similar records
  thresholds, its thresholds for each length typed (free text fields), and its coarse level's thresholds (similar
  records held to the same gate as the value's). Before, only the key and similar records thresholds were chosen, so a
  field named after the very thing decided could be outweighed by a broad one, typing answered at the untyped
  threshold, and a declared coarse level was never offered. `gil::tune` takes the resolved form as well (breaking).
- What `tune` hands back to store is `Tuned` — the tuning and the report together (`{"tuning": …, "report": […]}`).
  A tuning stored by 0.1 (Gil's tuning alone) is restored as none, so the thresholds are chosen again on the next tune
  (breaking: `gil::tune` and `Engine::choose` return `Tuned`, `Engine::restore` takes it).
- The C ABI is version 2 (`lowline_engine_propose_field`, `lowline_engine_record`, `lowline_engine_report`).

### Fixed

- The NuGet packages carry the license text (`LICENSE`), not only its name: a host shipping them has the text to ship
  along.
- `Lowline` carries the notices of the crates linked into its native library (`THIRD-PARTY-NOTICES.txt`, their
  license texts), which 0.1.0 left out.

## [0.1.0] - 2026-10-23

### Added

- Packages: `lowline` on crates.io; `Lowline` (with the native library for Windows, Linux and macOS, x64 and arm64),
  `Lowline.Sqlite` and `Lowline.AspNetCore` on NuGet; `@iyulab/lowline-form` on npm, with a one-file build for a page
  with no build step (`dist/bundle/lowline-form.bundle.js`). One version for all of them.
- Judging what the records could not answer, through the host's model. A proposal that asks for a judgement
  (`needs-judgement`, with the fields and values to read in `asks`) is answered by `Engine::offer` — the model's ranked
  values join the decider's candidates after values a memory trusts and before its guesses; a trusted one among the
  field's choices is shown as the decider's answer from the `judgement` layer and settles as `Accept` when a person
  takes it. Where a memory has evidence a judgement changes nothing. Also `lowline_engine_offer`, `LowlineEngine.Offer`;
  in .NET the model judges through `ILowlineModel.JudgeAsync` (a model that only fills answers nothing),
  `LowlineForms.JudgeAsync` puts each asking field to it, and `MapLowline` adds `POST {form}/judge` (`{ id, values }`)
  when a model is given — kept apart from `propose`, which answers at once. A field with nothing to read yet is not put
  to the model. A judgement is shown for a person to take and never put in unasked, whatever the field's policy.
  `<lowline-form>` asks `judge` after a round in which a field asks for a judgement, once for what it reads, and shows
  the answer in its field («Suggested from what was written») while the person writes on; without a model (404) it
  stops asking. The sample's stand-in model judges too.
- Filling a form from what a person wrote or showed, through the host's model — the engine calls none. `fill::describe`
  tells the host what to ask for: the fields still empty that take one value, each with its kind and, for a closed
  choice, the choices this person may pick. `fill::fill` checks the model's values against their fields and shows each
  as a suggestion from elsewhere (`Origin::Other` — never put in on its own, not counted for the decider), or why not:
  `Abstain::NotAChoice` (never moved to a nearby choice), `NotAllowed`, `Malformed` (not a number, a date or a time as
  the field takes it). Also `Engine::describe` / `fill`, `lowline_engine_describe` / `_fill`, `LowlineEngine.Describe` /
  `Fill`; in .NET the host gives its model as `ILowlineModel` (`UseModel`), `LowlineForms.FillAsync` asks it, and
  `MapLowline` adds `POST {form}/fill` (`{ values, text }`) when a model is given — 404 otherwise.
- `<lowline-form>`.`fill(text)` asks the host's `fill` route and offers each value in its field («From what you
  wrote»), ahead of what the records suggest, until the person picks it or turns it down; nothing is put in on its own.
  The sample host fills through a stand-in model.

- A conformance test against the Gil decider's own fixture (computed with `iyulab-gil` 0.7.0): its 24 settlement
  cases — what a host reported for a field, the value saved, who saved it — give the settlement, the record line and
  the usage counts it holds, and its 18 boundaries of a tuning going stale fall where it puts them.

- `lowline` crate (Rust, no I/O):
  - `Policy` — `off`, `offer` or `confirm` per field: whether it is suggested for, and whether the host may put the
    suggestion in without a person taking it.
  - `Draft` — the account of one record while it is written: the values it was opened with, the suggestion last
    shown for each field and whether it was turned down. `Draft::settle` turns the saved values into one
    `Settlement` per decided field — `Accept`, `Correct`, `Reject`, `Revert`, `Restore`, `Set`, `Enter`, `Fill`,
    and `AcceptOther` / `CorrectOther` for a value suggested by something other than the decider — so a value a
    person took from a suggestion is never counted as one they typed on their own. `Draft::hold` holds a field's
    answer back for a check: the value the person then settles is a `Check`, with the probability the field was drawn
    with.
  - `Recheck` — how often an answer that would be shown is drawn instead to be checked (one in twenty by default);
    `Recheck::draw(proposal, roll)` takes the host's uniform roll and draws only a value the decider suggests.
  - `Form` — the fields a host hands over, in one shape whatever the form was written in: name, kind (`text`,
    `number`, `date`, `choice`, `flag`, `reference`), choices, and what the form declares about suggesting (role,
    policy, evidence, parent). `Form::resolve` works out the rest. With `Inference::ClosedChoices` (the default) a
    form that declares no role has every closed choice field — two or more choices, nothing outside them — decided
    and the rest observed; a single checkbox or switch is never decided that way, since it is often a consent. A
    form that declares any role is taken at its word, and `Inference::DeclaredOnly` decides only what is declared.
    A policy of `offer` or `confirm` declares a field decided. A field may also name how many leading characters of
    its value are its class (`coarse`) and the values it must not miss (`must_catch`, one of its choices).
  - `serde` feature: forms, policies, suggestions, drafts and settlements read and write as JSON.
  - `formdown` feature: `FormdownSchema` reads the JSON formdown's `getSchema()` gives, and turns into a `Form` —
    fields in the form's order, buttons and file fields left out, select · radio · checkbox group as choices, a single
    checkbox as a flag, a relation as a reference, `suggest:*` attributes as the field's role, policy, evidence,
    parent, class and values not to miss (`judged` is decided). A password is never evidence.
  - `Proposal` — what a host shows for a decided field: one suggestion (a value, or a class), whether the host may put
    it in by itself (`prefill` — only a value, only under `offer`), where it came from (`Layer`: `key`, `similar`,
    `judgement`) and what it rests on (`Basis`: another field's value, or a settled record and how alike it is); or,
    when nothing is shown, why (`Abstain`: `off`, `no-evidence`, `unsure`, `not-allowed`, `needs-judgement` — with the
    values a judgement from outside the records would read). With `serde`, the JSON a host in any language reads.
  - `gil` feature (crate `iyulab-gil` 0.7): `gil::schema(name, fields)` hands a resolved form to the Gil decider as
    its `Schema` — role, evidence, policy (`offer` → `Suggest`, `confirm` → `ConfirmRequired`), a closed choice
    field's choices as candidates, the class prefix and the values not to miss — checked as Gil checks one.
    `gil::tune(schema, records, &Tune::default())` chooses each decided field's thresholds on the settled records —
    counting only `gil::COUNTED` — sets them on the schema and gives the `Tuning` a host keeps and chooses again once
    it is stale. The default `Tune` holds every band of answers to 0.8 over at least ten answers and trusts the
    similar records layer only on a promise resting on thirty. `gil::record(id, fields, saved, settlements, settled_at)` is a saved record as Gil keeps it — a decided field of
    several values as a set, an observed one as one value (sorted, joined with `", "`), each settlement's kind and a
    check's probability. `gil::proposal(field, answer, allowed)` turns Gil's answer for a field into a `Proposal`: the trusted value, else
    the trusted class, else why not; `allowed` — the choices the host lets this person pick now — keeps a value
    outside them from being suggested or moved to a nearby choice. `gil::decision(proposal, settlement)` is one
    decision as Gil's `usage` counts it — answered or not, accepted, corrected, entered, checked — with no values sent
    on. `gil::COUNTED` (`Enter`, `Check`) is what to count a field's precision on when its thresholds are chosen, so
    values taken from the suggestions do not grade the suggestions. `Settlement::to_gil` gives each settlement in Gil's words; a set is settled and restored as a set. An observed
    field that takes several values is one attribute (Gil takes several only for a decided one); a field's parent is
    not handed over. With `serde`, Gil's types serialize too.
    `gil::Engine` is that whole round for one form, kept between calls: `learn` the stored records, `restore` the
    stored tuning, `stale` says when to `tune` again (none chosen yet, or Gil's reason), `propose` answers each open
    decided field of a record from its values so far — with the choices this person may pick, by field — and `settle`
    turns a save and its `Draft` into the record to store and learns it. The engine keeps the schema and the memories;
    the records and the tuning are the host's to store, one engine per form and store.
- `lowline-ffi` crate (library `lowline_native`, not published to crates.io — the native side of the .NET host): a
  C ABI over `gil::Engine`. One handle per form — `lowline_engine_new` from a definition (`name`, the form as `form`
  or as formdown's `getSchema()` JSON under `formdown`, optional `inference` and `tune`), then `learn` (records as
  JSON lines), `restore` (a stored tuning), `stale`, `tune`, `propose` (values and the choices this person may pick,
  by field) and `settle` (saved values and the draft, giving back the record to store); `lowline_engine_settled`
  counts what was learned. Everything crosses as JSON; nothing calls back into the host. Statuses, text and buffer
  rules and handle threading are those of the Gil decider's C ABI: `OK`, `INVALID_INPUT`, `INVALID_ARGUMENT`,
  `PANIC`, `BUFFER_TOO_SMALL`, `BROKEN`, the last error and last result copied out on the calling thread, and an
  engine left broken by a panic while it changed. A panic inside a call is reported, not printed; one elsewhere in
  the process still reaches the panic hook that was there. `lowline_abi_version` is 1.
- `serde` feature: `gil::Tune` (camelCase, each field defaulted) and `gil::Stale` read and write as JSON.
- `Lowline` .NET host (`bindings/csharp`, not yet packed): `LowlineEngine` over the C ABI — `Create` from a
  definition, `Learn`, `Restore`, `Stale`, `Tune`, `Propose` (typed `Proposal`, `Suggestion`, `Basis`, `Layer`,
  `Abstain`) and `Settle` (giving back a `SettledRecord` to store); safe to share across threads, proposals running
  alongside each other. `ILowlineStore` is where a host keeps the settled records and the tuning, by `LowlineScope` —
  a form within a memory space (a workplace, a team) whose records never answer for another — with forgetting
  records before a date or by id; `InMemoryLowlineStore` keeps them in memory. `LowlineForms` runs the engines of a
  host's forms over its store: each started from the stored records and tuning when first asked, each save stored
  and learned, the thresholds chosen again and stored when they no longer stand, an engine started again after
  records are forgotten.
- `gil::Engine::choose` (and `lowline_engine_choose`, `LowlineEngine.Choose`): the tuning `tune` would choose,
  reading the engine only, so it goes on answering while thresholds are chosen; `restore` puts the result in.
  `LowlineForms` chooses this way in the background after a save that leaves the thresholds stale (`WhenTunedAsync`
  waits for it); the first start of a scope still chooses before it answers.
- `LowlineOptions` — a store (`UseStore`) and forms (`Form`), built into `LowlineForms`.
- `Lowline.Sqlite`: `SqliteLowlineStore` keeps records and tunings in two tables of its own (`lowline_records`,
  `lowline_tunings`), made on first use; `options.UseSqlite(connectionString)`.
- `Lowline.AspNetCore`: `services.AddLowline(o => o.UseSqlite(…).Form(name, definition))` and
  `app.MapLowline("/lowline")` — `POST {form}/propose` (`{ id, values }` → proposals) and `POST {form}/settle`
  (`{ id, saved, draft }` → `{ id, settledAt }`), 404 for a form not defined, 400 with the engine's message for input
  it refuses. The host decides each request's memory space (`Space`, from its own authentication) and the choices its
  person may pick (`Allowed`); authorization is the host's, on the returned route group.
- `<lowline-form>` (`bindings/web`, package `@iyulab/lowline-form`, not yet published): a formdown form whose decided
  fields are suggested through a host's routes — `src`, `form`, `record`, `content`, `data`. It draws each suggestion
  in its field with what it rests on (a field's value as the record holds it now), puts in what the host may fill,
  holds a field's answer back now and then to check it (`rate`, one in twenty by default, drawn once per field of a
  record), keeps the account of what was shown, taken and turned down, and sends it with `save()`; the host's engine
  counts it, so nothing is counted in the browser. `Draft`, `Session` and `LowlineClient` are exported for a host that
  draws its own form.
- `serde` feature: every part of a `Draft` may be left out when it is read — what a browser keeps.
- `<lowline-form>`: turning down a suggestion the form put in empties the field again, and the turned-down suggestion
  is neither shown nor put back when the form asks again for that record; another suggestion is.
- `samples/aspnet`: a web host with a learning form — the two server pieces and the element — over SQLite. `npm run
  bundle` in `bindings/web` builds the element as one file with Lit and formdown inside.
