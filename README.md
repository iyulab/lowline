# Lowline

> **Looking for the Lowline desktop app?** Its source code is at
> [iyulab/lowline-desktop](https://github.com/iyulab/lowline-desktop), and its installers at
> [iyulab/lowline-releases](https://github.com/iyulab/lowline-releases/releases/latest).

Lowline is a form engine that learns from the records people confirm. A host app puts a form on
screen; the engine suggests values for its fields from the records already confirmed, says how often
such a suggestion has been right, and learns from the values the person settles — taking a suggestion, changing it, or
typing their own. A suggestion turned down is not shown again in that record and counts against how often suggestions
were taken; it teaches no value.
Nothing is saved until a person confirms it.

Status: early development (0.x) — the packages are published, and may change between minor versions.

## What is here

| Part | What it does |
|---|---|
| [`crates/lowline`](crates/lowline) | The core, in Rust with no I/O: the form in one shape whatever it was written in (formdown read from its schema), which of its fields are decided, per-field suggestion policy, and the account of what a person did with each suggestion while writing a record — taken, changed, turned down, or typed with nothing in view — turned into the settlements a decider learns from. With the `gil` feature, the form and its settlements in the vocabulary of the [Gil](https://crates.io/crates/iyulab-gil) decider, and an engine that keeps one form's decider between calls — records learned, fields answered, saves settled, thresholds chosen again when they no longer stand — leaving the host only to store what it hands back. Builds for WebAssembly too. |
| [`crates/lowline-ffi`](crates/lowline-ffi) | A C ABI over the engine, one handle per form, everything as JSON — the native side of a .NET host. Not published on its own. |
| [`bindings/csharp`](bindings/csharp) | The .NET host: an engine per form and memory space over the store the host keeps its records in (`ILowlineStore`, or SQLite with `Lowline.Sqlite`), proposing and settling through the C ABI. NuGet: `Lowline` (with the native library for Windows, Linux — glibc and musl, so Alpine too — and macOS, x64 and arm64), `Lowline.Sqlite` and `Lowline.Extensions.AI` (the host's model over a `Microsoft.Extensions.AI` chat client). The engine does not host a web server: the host is built by whoever runs the engine, over `LowlineForms`, and [`samples/aspnet`](samples/aspnet) is a reference host. |
| [`bindings/web`](bindings/web) | `<lowline-form>`: a formdown form whose decided fields are suggested through those routes; it keeps the account of what was shown and done and sends it with the save. npm: `@iyulab/lowline-form`. |

## Using it

A web host serves the routes the element speaks ([`bindings/web`](bindings/web) says which) over `LowlineForms`, and puts
one element on the page. The reference host in [`samples/aspnet`](samples/aspnet) does it in two lines on the server —
`AddLowline` and `MapLowline` are in its `LowlineEndpoints.cs`, which a host copies or builds on; it is tested against the
same routes, and `LowlineJson` is the engine's own wire shape for what it returns.

```csharp
using Lowline.Sample;   // the copied LowlineEndpoints.cs, until you give it a namespace of your own
using Lowline.Sqlite;   // UseSqlite, from the package Lowline.Sqlite

builder.Services.AddLowline(o => o
    .UseSqlite("Data Source=lowline.db")       // where the confirmed records are kept
    .Form("intake", intakeDefinition));        // the form: its fields, as JSON or as formdown's getSchema()
app.MapLowline("/lowline");                    // the routes of bindings/web, under /lowline
```

```html
<lowline-form src="/lowline" form="intake" record="r-17"></lowline-form>
```

The form is its fields, given as JSON in the engine's own shape (`form`) or as what formdown's `getSchema()` gives
(`formdown`):

```json
{ "form": { "fields": [
  { "name": "customer", "kind": "text" },
  { "name": "owner", "kind": "choice", "choices": ["kim", "lee"] }
] } }
```

A field's `kind` is `text`, `number`, `date`, `choice`, `flag` or `reference`; a choice field may be `open` (it takes
values outside its choices too) or `multiple`. Which fields the engine decides — suggests from the records — and which
it only reads as clues: unless the form says (a field's `role`, `decided` or `observed`, or its `policy`, `offer`,
`confirm` or `off`), every closed choice field that takes one value, with two choices or more, is decided and the rest are clues (a field that takes several is decided only where the form says so — its precision is then counted on every value a person settled, since a set settled with a suggestion in view looks the same as one entered). A single
checkbox is never decided that way — it is often a consent, which must not be suggested however consistent the records
are. A form that declares any field's role is taken at its word: the fields it leaves undeclared are clues, so marking
one field never quietly turns others on. `"inference": "declared-only"` beside `form` goes one step further, for a
host whose forms must never have a field decided by inference (an assessment of a person, say): a form that declares
no role decides nothing, and is refused as having no field to decide.

Decided fields settled together — an industry and an occupation, a class and its detail — name one group (a field's
`together`, or formdown's `suggest:together`). Where one open field of the group is shown no suggestion, the others
are shown none either (`together`, with the fields that held them back in `with`): a person settling the unsure one is
not led by the sure one. Once the person has filled the unsure one, it is no longer open, and asked again the others
are shown. A field the records would answer once the group's other fields took the values suggested for them — the
occupation, while the industry it rests on is still empty — is waiting, not unsure, and holds nothing back: the
industry is shown, and the occupation is asked again once the industry is settled. A group no other field shares is
refused. A form the engine refuses — this, or one with no field to decide — is refused when it is defined (`Form` in
`AddLowline`, or `LowlineForms.Define`), so the host fails as it starts rather than answering each request with the
same 400.

The routes are the contract between the element and a host: they are written in [`bindings/web`](bindings/web), and the
reference host serves them. A form not defined is 404; each request's memory space and allowed choices come from the host,
never from the request body.

A field may name values it must not miss (`mustCatch`, or formdown's `suggest:must-catch`). Once a person has settled one
of them, a record that shares with that one a value the field is keyed on is shown no suggestion from the records, however
sure they are of another value, and the reason says so (`must-catch`), so the person looks instead of taking the usual
answer. The value itself is not named: naming it would suggest it. The fields it is keyed on are chosen with the
thresholds, and `report` names them (`keyFields`; every clue when it names none): a value shared in another field does
not hold the record back. Fields that would have missed more of those values than every clue does are not chosen; how many
records the choice answers that every clue would have held back is in the report too (`catching`).

Suggestions start once the records can back them. The engine replays the confirmed records to choose, per decided
field, the threshold at which its answers have been right at least 80% of the time, over ten answers or more (thirty
for the similar records layer); until a field reaches that, it is shown nothing, with the reason. `report` says how
close each field has come. A suggestion's `promise` is the precision its threshold's replay expects of the next
answers — a figure to read, not a level of confidence. What met the target is the share of the replayed answers that
were right, not the suggestion in view: resting on as few as ten answers, a field whose answers are right less often
than the target can reach it by chance, and fall back as more records are settled.

One answer in twenty is held back to check it (the element's `rate`): the field shows no suggestion, the person types
the value, and the value counts toward the field's precision as one written with nothing in view. Without such checks,
a field suggested well would be settled mostly by taking its suggestions, and its precision would come to rest on the
suggestions themselves. A field held back holds back the open fields settled together with it (each proposal names its
`together` group): the checked value is written with nothing of its group in view. Only the field drawn is the check. A
host drawing its own checks finds the fields to hide with `Draft::hidden` (Rust) or `Recheck.Hidden` (.NET).

The rate is the host's, field by field: `Recheck` is a value the host holds, and each check carries the probability it was
drawn with, so fields may be drawn at different rates and still count right. One in twenty keeps the cost low where a field
is settled rarely. A host that wants to tell, field by field, whether seeing the answer changes how people settle it needs
many checks in each field it asks that of, and draws more often in those — its busiest fields. The answer held back is still
written on the record (`suggested`, `sources`, `promises`), so what the decider would have said is there to compare.

Whether a suggestion's promise was displayed beside it rides on the record too (`promise_shown`: displayed or not, and the
probability it was drawn to be displayed with), for an answer shown — a check's answer was not displayed at all. The
element displays it only when the host sets `promise-rate` — as a count out of ten, rounded down, for that share of
suggestions drawn at random — and otherwise says it did not (`shown: false` at probability 0). A host with its own form
that displays it says so with
`Draft::show_promise` (Rust) or `Draft.ShowPromise` (.NET); one that wants to tell whether
displaying the promise changes how people settle draws it at random with `PromiseDisplay`, field by field, before looking
at the answer. A draft whose outcome its probability rules out — displayed at 0, not displayed at 1 — is refused.

The record the engine hands back to store is a Gil record line, and it says more than how each field was settled when
the draft reports more. The element reports it all: the answer in view with its layer and promise (`suggested`,
`sources`, `promises` — the answer held back for a check counts as in view), how long each field took from the person
reaching it or its suggestion coming into view (`settle_ms`), how long the record was open (`open_ms`), the order values
arrived in (`arrival`), who settled it (`settled_by` — the element's `settled-by`, an opaque id the host gives, never a
name) and the batch (`batch`). Times are read from one steady clock, in milliseconds: only differences count. A host
that gives its form a `formVersion` in the definition has every record carry it (`form_version`): the edition of the
code lists, changed when a value comes to mean something else, not when a label does. Naming it changes no suggestion; `revisions`
does ([below](#when-a-code-list-is-revised)). A draft that reports none of it
gives the record it always did. In Rust the draft's `show_proposed`, `hold_proposed`, `open_at`, `save_at`, `reach`,
`arrived`, `settled_by` and `in_batch` take the same reports, and `gil::annotate` writes them into a record built with
`gil::record`; in .NET `Draft` has the same (`Show`, `Hold`, `OpenAt`, `SaveAt`, `Reach`, `Arrived`, `Settler`, `Batch`).

What the answers came to is read from those lines: `Engine::usage` (`LowlineEngine.Usage` in .NET) counts, by field and
without any content, how often an answer was offered, how people settled it (taken, changed, turned down, checked), and
the precision it realized beside the one it promised.

Whether a field still keeps its promise is asked of the same lines: `Engine::unkept` (`LowlineForms.UnkeptPromisesAsync` in
.NET; experimental) names each field of whose last hundred judged suggestions fewer were right than the target less 0.15.
That is how a revised code list shows when nobody told the engine: it goes on suggesting by the old meaning, and people keep
changing it. A run of unusual records can look the same, so look at the field first. If its values did change meaning,
say what changed, or forget the records settled under the old one; choosing the thresholds again does not mend it.

A field can keep its promise while the records of one value are answered wrongly nearly every time — of a code that has just
come into use most of all. `Engine::realized_values` (`LowlineForms.RealizedValuesAsync` in .NET; experimental) says, value by
settled value, how many of the last thirty judged suggestions were right, what was most often suggested in its place, and
how many records were settled before and since the value came into use. It gives no verdict: rare values are often answered
with common ones all along.

### When a code list is revised

A definition's `revisions` says what changed between the editions its records name in `form_version`, so that records
settled before a change teach by today's codes:

```json
{ "formVersion": "2026",
  "revisions": {
    "editions": [ "2024", "2025", "2026" ],
    "changes": [ { "field": "cause", "at": "2026", "codes": { "A10": "B01", "A11": "B01", "A20": null } } ] } }
```

- A record of an edition before `at` is learned as if settled after it: `A10` as `B01`. A code mapped to `null` — one that
  was split, or whose number now means something else — is left out of that field, as a value and as a clue for other
  fields; the rest of the record teaches as before. Where a field takes several values, one such code leaves the whole
  set out.
- **A code no change names keeps its meaning**, so name every code that changed, and leave out one your records already
  use in the new sense. The engine does not match codes by their labels.
- Build the table from the crosswalk the list's provider publishes, not by comparing the two lists: a number that stayed
  and was given another meaning is in both, so neither the comparison nor `unlisted` shows it.
- `Engine::unlisted` (`LowlineForms.UnlistedValuesAsync` in .NET) counts the settled codes that, read this way, are not
  among the field's choices: a code withdrawn or renumbered that the table missed. It cannot tell a number that was given
  another meaning, which is still a choice.
- The changes of one edition are made at once: with `A10` to `B01` and `C10` to `A10`, a record of `C10` is learned as `A10`.
- `editions` lists every edition in order. `null` among them stands for records that name none; without it, those and
  records of an edition not listed are taken as written.
- The stored records are not changed, and what people did is counted as they did it: `usage`, `aggregate` and the cuts of
  `share` read the lines as written. Thresholds chosen before the revisions changed are stale, and chosen again.

In Rust, `Engine::with_revisions` takes the same before any record is learned.

A form several people settle can also audit them: `Audit` (off until given a rate) draws a settled record, and the host
has a second person settle it again with every decided field held back and nothing of the first settlement in view; the
record keeps its id, comes back with the second person's `settled_by`, and its values are checks. How well each person
settles is then readable from the answers alone. Which second person to ask is the host's.

Before putting the engine in front of people, a host can see how it would have done on the records it already has:
make the lines with `LowlineEngine.Record`, choose thresholds on them with `Choose`, put them in with `Restore`, and read
`Report`. [`bindings/csharp`](bindings/csharp) shows it, and a host with no web page from its first record to a suggestion taken.

Set the element's `content` to the form's formdown text. While a record is written, the element asks what to show
for the fields the engine decides, draws each suggestion in its field with what it rests on, and keeps the account of
what the person took, changed or turned down; `save()` sends it with the values, and the engine learns from it. The
host decides, per request, the memory space a record belongs to (a workplace, a team; records of one space never answer
for another — the reference host's `Space`) and the choices its person may pick (its `Allowed`) — a value outside them
is never suggested. Authentication and authorization stay the host's. A host that draws its own form imports `Draft`, `Session` and
`LowlineClient` from `@iyulab/lowline-form/headless` — no element, no Lit, no formdown — and does what the element does:
`Session.apply` each round of proposals (it draws the checks and hides what they hold back), then
`LowlineClient.settle(form, id, session.draft, values)` once the record is saved.

What the engine learns is what a person confirmed, so `settle` takes the values it is sent as the save itself. A host
that already stores its records through its own API — its permissions, validation and corrections — has the settle route
read the record back from its own store (the reference host's `Saved`): the element then calls `settle()` after the host's save, the request
carries only the account of what was shown, and the engine learns the record as stored. A record the host has not
stored is 404, and nothing is learned.

A server that is the trust boundary does not take the client's word about who settled. The draft the form sends carries
`by`, `batch` and `held` (the fields drawn for a check), and `Settle` keeps them as sent unless the host gives an
`Attestation`: its `Settler`, `Batch` and `Held` replace the draft's, even where it names none (the reference host's
`Attest`). Always give one from a server. What was shown (`shown`, `layer`, `promise`, `score`) stays the draft's account of what the form displayed.

Filling from what a person wrote or showed — a photo, a scan, sent as attachments the model reads — is on when the host
gives its model (`UseModel` with an `ILowlineModel`): the engine tells the model which fields are still empty and what each may hold, checks what comes back, and offers each value
in its field for the person to take — never put in on its own, and never counted as the records' own answer.

The same model judges what the records cannot answer yet — a decided field of a record unlike any confirmed before.
Such a field asks for a judgement and says which of the record's values to read; the element asks the host, the host
puts it to the model (`ILowlineModel.JudgeAsync`), and the model's value is offered back to the engine, which shows it
as its own answer when the model trusts it and it is one of the field's choices. A judgement is shown, never put in on
its own; taken by a person, it counts as the engine's answer. Whether a judgement is trusted starts as the model's own
measure. The score the model gave an answer that was shown is kept on the record of the case (the draft's `score`,
which `Session` reports as it does the layer), and once enough such cases are settled `Tune` chooses, as it does for the
records' own layers, the score from which the judgement was right often enough: it is `Judgement` in `Report`, and from
then on `Offer` trusts a judgement at or above it whatever the model said of itself, with the precision to expect in
`Proposal.Promise`. A model's score is read only as "higher is surer" — it need not be a probability. Where the records
have evidence, a judgement changes nothing.

A host whose records live somewhere of its own — files, an existing database — can keep that as the original and
build the engine's store from it: `LowlineEngine.Record` makes the line to store for each record (its values, how each
decided field was settled, when), and `Learn` takes them together. `Report` says, per decided field, how far the
records have come: the thresholds chosen, with the precision and answers the replay saw at them, or how close it came.

**Starting from the history a host already has.** This is also the way in for records from before the engine, so that
suggestions are there on the first day. A decided field left out of what `Record` is told was typed by a person with
nothing in view, which is what a row in an existing store usually is, and `Learn` teaches the engine from the whole of
it. The condition is the host's to keep: pass only rows a person actually settled. A record the application wrote on
its own — an import, a file another program produced — is `SettledBy.Application` when it goes through `Settle`, and it
teaches no suggestion: nobody saw one, and a value no person confirmed must not train what the engine suggests to
people. Its fields are settled as `Fill`, which the decider does not learn from, however many there are.

[`samples/aspnet`](samples/aspnet) is all of it on one page, with a stand-in model, seeding forty records so the
owner of a known customer and the priority of a known topic are suggested at once:

```sh
scripts/sample.sh   # builds the engine and the element, then serves http://localhost:5180
```

It judges an owner the records cannot answer through `Lowline.Extensions.AI`, over a stand-in chat client the page can
make answer in different shapes, or over a local model server (`LOWLINE_SAMPLE_MODEL_URL`, `LOWLINE_SAMPLE_MODEL`); the
page shows what the model's answers came to — the stand-in answers each field in the shape chosen for it. Opened as
`/?promise-rate=0.5`, the element shows beside half of the suggestions how often a suggestion like it has been right;
`/?rate=1` holds every answer back to check it. The last record saved can be audited from the page, as a second person.
Below the form, the page shows what the host could send: the aggregate of its records (`GET /lowline/intake/aggregate`).

## Sharing how the answers went

What a host may send on about its suggestions — to the people improving the engine, or across its own sites — is an
aggregate: the usage counts of its settled records, cut by the ISO week each decision was first settled in and the
`formVersion` it was settled on. The engine opens no connection; whether to share it, and with whom, is the host's
decision.

| In it — counts, by decided field | Not in it |
|---|---|
| what people did with each suggestion: taken, changed, turned down, typed with nothing suggested | any value or text |
| checks (the answer held back) and audits (a second person settling again) | who settled |
| whether the promise was shown beside the suggestion, for a host drawing it at random | any record id |

```csharp
// .NET — packages Lowline, and Lowline.Sqlite for the store: the forms the host already runs.
using System.Text.Json;
using Lowline;
using Lowline.Sqlite;

using var forms = new LowlineForms(new SqliteLowlineStore("Data Source=lowline.db"));
forms.Define("intake", intakeDefinition);                // the form, as above
var aggregate = await forms.AggregateAsync(new LowlineScope("intake", "default"));
var json = JsonSerializer.Serialize(aggregate, LowlineJson.Default.LowlineAggregate);

// Or from record lines the host keeps itself, one JSON line each, as the engine handed them back to store:
using var engine = LowlineEngine.Create(definition);    // the definition with its "name" beside "form"
var same = engine.Aggregate(File.ReadLines("records.jsonl"));
```

```rust
// Rust — crate lowline with features `gil` and `serde`, and serde_json: the record lines the host stores.
let records = std::fs::read_to_string("records.jsonl")?
    .lines()
    .filter(|line| !line.is_empty())
    .map(serde_json::from_str::<lowline::gil::Record>)
    .collect::<Result<Vec<_>, _>>()?;
let aggregate = lowline::gil::aggregate(&records);
let json = serde_json::to_string(&aggregate)?;
```

```json
{
  "decisions": 128,
  "cuts": [
    { "week": "2026-W47", "form_version": "intake-2",
      "usage": { "owner": { "decisions": 41, "accepted": 30, "corrected": 4, "rejected": 2, "entered": 5,
                            "first_checks": 4, "first_checks_right": 4, "first_checks_without_answer": 0,
                            "audits": 1, "promise_display": [ { "probability": 0.5, "shown_accepted": 15,
                            "shown_corrected": 2, "hidden_accepted": 15, "hidden_corrected": 2 } ],
                            "…": "the other counts below" } } }
  ]
}
```

Each field's counts, as `usage` writes them:

| Count | What it is |
|---|---|
| `decisions` | decisions settled, or turned down with a suggestion in view |
| `answered` | of them, those with a suggestion ready (shown, or held back for a check); `decisions − answered` abstained |
| `accepted`, `corrected`, `rejected` | the suggestion taken, changed to another value, turned down and left empty |
| `filled` | the suggestion saved by the application on its own (`SettledBy.Application`) |
| `entered` | no suggestion, a value typed; `entered_over_answer` — typed although a suggestion was ready (should stay 0) |
| `accepted_other`, `corrected_other` | a value from elsewhere (the host's model filling the form) kept or changed |
| `checked`, `checked_right` | checks — the answer held back, first or in an audit — and those that agreed with it |
| `first_checks`, `first_checks_right`, `first_checks_without_answer` | decisions first settled as a check, those agreeing, and those whose record lost the answer (should stay 0) |
| `audits` | checks made later by a second person on a decision already settled — not decisions |
| `promised`, `promise_sum` | suggestions made under a promise, and the sum of those promises |
| `right_weight`, `judged_weight` | the weighted counts the realized precision rests on (a check weighs one ÷ its probability) |
| `promise_display` | per probability the promise was drawn to be displayed with: taken and changed, displayed or not |

`decisions` at the top counts records with distinct ids. Each cut's `usage` is what `Usage` counts on that cut's decisions — every
line of a decision goes into the cut of its first settlement, so a record settled again later by a second person (an
audit) is counted under `audits` and not as another decision, and `first_checks_without_answer` stays 0. A store keeps
every line a record was settled with for this reason (`ILowlineStore.AddRecordAsync`; a SQLite database from before is
made again on first use, its rows kept).

The aggregate names the fields and form versions, for the host's own eyes. To hand the counts to someone outside, a .NET
host says what to call each form's memory space and gives a function that takes them:

```csharp
options.ShareCounts(
    source: scope => sharedScopes.GetValueOrDefault(scope),   // an opaque name; null keeps the scope out
    receive: async (counts, stopping) =>
    {
        using var answer = await http.PostAsJsonAsync(
            address, counts, LowlineJson.Default.LowlineSharedCounts, stopping);
        answer.EnsureSuccessStatusCode();                     // a failure is tried again later
    });
```

```json
{ "format": "lowline-counts/1", "source": "a1", "engine": "0.20.0", "gil": "0.19.0", "target_precision": 0.8,
  "decisions": 87,
  "cuts": [ { "week": "2026-W47", "form_version": 1, "usage": { "1": { "decisions": 41, "…": "as above" } } } ],
  "coarse": [ 2 ],
  "unkept": [ { "week": "2026-W49", "field": 1, "right": 61, "judged": 100 } ] }
```

- **Nothing is handed on unless the host gives both**, and a scope whose `source` is `null` is never counted. Where the
  records belong to someone else — a customer's installation — turn it on only once they agreed.
- **No names**: fields and form versions are numbers.
- **Beside the counts**: `coarse`, the fields whose suggestions can be a class of values; and `unkept` (experimental), the
  weeks by whose end a field's suggestions had stopped keeping their promise, with how many of its last hundred were right.
  Both are always there, empty when there is nothing to say. `target_precision` is what `unkept` measures against, so a
  quiet week can be told from one the watch could not speak in.
- **Only weeks that are over**, handed on by the first save after a week ends (or after the host starts), in the
  background: a save neither waits for `receive` nor fails by it. When it fails, the first save an hour or more later
  tries again.
- **Whole each time**: the counts take the place of the ones before them from the same source. A later audit changes the
  counts of a week gone by and a record forgotten leaves them, so nothing is stored about what was sent — and the numbers
  are given anew, so two are not to be added up or joined.

`forms.SharedCountsAsync(scope, source)` gives the same thing without handing it on — to show a person what leaves the
host. In Rust, `engine.share(&records, source, now)`.

A host that wants to know how well its suggestions serve people — and whether showing their promise helps — can run a
measured pilot and share the aggregate, week by week:

- **one form**, and in it the busiest decided field or more;
- **six weeks**;
- **checks on that field at 1 in 10** — the element's `rate="0.1"` (or `Recheck { rate: 0.1 }`), the answer held back and
  kept on the record (`suggested`, `sources`), so the precision is measured on values nobody saw an answer for;
- **the promise shown at random** — the element's `promise-rate` set to a value between 0 and 1, such as `0.5`, so the
  two arms can be compared;
- **audits**, optionally, where a second person is at hand (`Audit`, the element's `audit`).

## Who decides

The engine suggests; a person decides. What the engine holds to, whatever the host:

- **It saves nothing on its own.** A record is settled only when the host calls `Settle` with what was saved. The
  element saves only when the host calls `save()`, which a host wires to a person's own act.
- **What was shown is on the record.** The draft the host settles with says, field by field, what was suggested, from
  which layer and with what promise, and whether the person took it, changed it, turned it down or typed with nothing
  in view.
- **A judgement from outside the records is never put in unasked.** A value the host's model judges is shown for a
  person to take, whatever the field's policy, and a model's answer is checked against its field before it is shown.
- **A value no person settled teaches nothing.** What the host settles as `SettledBy.Application` — an import, another
  program's values — is not learned from.

What the host decides, and answers for:

- **Whether a suggestion goes in before a person looks.** A field's policy, as its form declares it (`offer` by default,
  `confirm` or `off`), says whether the host *may* put a suggested value in as the field's starting value (`Proposal.Prefill`); the
  host decides whether it does. A value put in that way and saved unchanged is settled as taken.
- **Whether a record is saved without a person.** A host that saves on its own settles as `SettledBy.Application`.
- **Who may settle, and which choices each person may pick** — authentication, permissions and allowed choices are the
  host's.

## Development

```sh
cargo test --workspace --all-features
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo build -p lowline-ffi && (cd bindings/csharp && dotnet test --solution Lowline.slnx)
(cd bindings/web && npm ci && npm test)
```

## Releasing

Everything here shares one version: the crates, the two .NET packages and the form element.

1. `npx @iyulab/tauri-kit-dev versions --config versions.config.js --bump <version>`, and move the changelog's
   `[Unreleased]` under that version.
2. Commit, tag `v<version>`, push the tag. The `Release` workflow builds the native library for eight runtimes (Windows,
   Linux with glibc and Linux with musl — Alpine — and macOS, x64 and arm64), packs `Lowline` with them, restores the packages on three systems and calls into
   the library, then publishes to npm and asks the organization's publishing repository (`iyulab/nuget-publish`) to push
   the NuGet packages.
3. From the tag: `cargo publish -p lowline`.

Running `Release` by hand without `publish` does all but the publishing — a trial of the packages.

## License

[MIT](LICENSE)
