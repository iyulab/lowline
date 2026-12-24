# Lowline for .NET

The .NET host of the Lowline engine. On NuGet, `Lowline` carries the native library for Windows, Linux and macOS (x64
and arm64); a build in this repository binds the one cargo builds here (`cargo build -p lowline-ffi`).

## First steps

`dotnet add package Lowline.Sqlite` brings `Lowline` with it. A host with a form of its own — a desktop app, a console —
needs nothing else:

```csharp
using Lowline;
using Lowline.Sqlite;

using var forms = new LowlineForms(new SqliteLowlineStore("Data Source=lowline.db"));
forms.Define("intake", """
    { "form": { "fields": [
      { "name": "customer", "kind": "text" },
      { "name": "owner", "kind": "choice", "choices": ["kim", "lee"] }
    ] } }
    """);
var scope = new LowlineScope("intake", "default");       // the form, and the memory space its records belong to

// A person saved a record: what it holds, and what they were shown while writing it — here, nothing.
for (var i = 0; i < 20; i++)
{
    var acme = i % 2 == 0;
    var saved = new Dictionary<string, FieldValue>
    {
        ["customer"] = acme ? "acme" : "beta",
        ["owner"] = acme ? "kim" : "lee",
    };
    await forms.SettleAsync(scope, $"r-{i}", saved, draft: null);
}

await forms.WhenTunedAsync(scope);                       // thresholds are chosen in the background; a host need not wait

// The next record, half written: what to show for the fields still open.
var values = new Dictionary<string, FieldValue> { ["customer"] = "acme" };
var owner = (await forms.ProposeAsync(scope, "r-20", values)).Single(p => p.Field == "owner");
Console.WriteLine(owner.Suggestion is { } s ? $"{s.Value}, right {owner.Promise:P0} of the time" : $"nothing: {owner.Abstain}");

// The person took it. The draft says what was in view, so taking it is not counted as typing it unprompted.
var draft = new Draft();
draft.Show(owner);
values["owner"] = owner.Suggestion!.Value;
await forms.SettleAsync(scope, "r-20", values, draft);
```

`Draft` is what the form reports of itself: `Show` when a proposal comes into view, `Decline` when the person turns it
down, `Hold` when its answer is held back for a check (`Recheck`). A record opened again to be changed starts from what it
held — `new Draft(values)`. The rest is optional: the times (`OpenAt`, `Reach`, `SaveAt`), the order values arrived in
(`Arrived`), whether a promise was displayed (`ShowPromise`), `Settler` and `Batch`. A draft that says a suggestion was
shown for a field the form does not have is refused, and nothing is learned.

A web page need not build one: [`<lowline-form>`](https://github.com/iyulab/lowline/tree/main/bindings/web) keeps it and
sends it as JSON. `Draft.Parse` reads that, and a request type can hold a `Draft` as it is.

Before any of that, a host can ask how the engine would have done on the records it already has:

```csharp
// The records you already have, oldest first: how would the engine have done on them?
using var engine = LowlineEngine.Create(definition);     // the definition with its "name" beside "form"
var lines = history.Select(h => engine.Record(h.Id, h.Values, new Dictionary<string, SettlementKind>(), h.SavedAt).Json).ToList();
engine.Restore(engine.Choose(lines));                    // Choose gives the thresholds back; Report reads the ones put in
foreach (var field in engine.Report!)
{
    Console.WriteLine($"{field.Field}: {field.Lookups} asked, {field.Key?.Answered ?? 0} answered, right {field.Key?.Precision:P0}");
}
```

## What is in the packages

| Project | What it does |
|---|---|
| `Lowline` | `LowlineEngine` — one form's engine over the native library: `Learn` stored records, `Forget` ones deleted since, `Restore` a stored tuning, `Propose` what to show, `Settle` a save (giving back the record to store), `Choose` and `Tune` thresholds, `Describe` and `Fill` for filling from a model, `Offer` for a model's judgement of a field the records could not answer. `ProposeField` for one field while a person types into it (only values that begin with the text, held to the threshold for that many characters). `Record` for a record settled elsewhere — the line to store, nothing learned — when a host builds the store from records it keeps itself. `Report` for how each decided field's replays went (the thresholds chosen and what the replay saw at them), kept with the tuning. `RestorePrior` for a field answered from thresholds measured on records kept elsewhere — a sample shipped with a form — until its own thresholds stand, its promises carrying the source (`Proposal.Prior`), or why it could not be (`PriorRefusal`); `Prior` takes one out of an engine whose own thresholds stand. `ILowlineStore` — where a host keeps records and tunings by `LowlineScope` (a form within a memory space), with forgetting by date (answering the ids that went) or id, and saying which scopes hold records (`ReadScopesAsync`) and a scope’s record ids (`ReadRecordIdsAsync`), so a host can forget the records whose source is gone. `LowlineForms` — the engines of a host's forms over its store: started from storage when first asked, saves stored and learned, records forgotten from the store forgotten by a running engine too, thresholds chosen again in the background when they no longer stand, a form's priors (`Define(form, definition, priors)`) put back in every engine it starts, a prior the form cannot take refused as it is defined (`LowlinePriorRefusedException`), a form defined again — its choices changed — built anew in the background with what its engines learned while the running ones answer (`WhenDefinedAsync`). `ILowlineModel` — the host's model, filling from what a person wrote and, when it implements `JudgeAsync`, judging what the records could not answer (`LowlineForms.JudgeAsync`). |
| `Lowline.Sqlite` | `SqliteLowlineStore` and `UseSqlite`: two tables of its own (`lowline_records`, `lowline_tunings`), made on first use. |
| `Lowline.Extensions.AI` | `ChatClientLowlineModel` and `UseChatClient`: the host's model over a `Microsoft.Extensions.AI` `IChatClient` — filling from what a person wrote and showed (attachments go to the client as data), judging what the records could not answer (`Judge`, trusted from `TrustFrom`). It sends the client the engine's request and nothing else, and refuses a client whose `ChatClientMetadata.ProviderUri` names another machine unless `AllowRemote` is set; a client that names no address is taken to run in the process. |
| *Reference host* | Not a package: [`samples/aspnet`](../../samples/aspnet) holds `AddLowline` and `MapLowline` (the routes of [`bindings/web`](../web), over `LowlineForms`; `Space`, `Allowed`, `Saved` and `Attest` are the host's per-request decisions). The engine does not host a web server — a host copies these endpoints or serves the routes itself; `LowlineJson` is the wire shape of what the engine returns. |

## Development

```sh
cargo build -p lowline-ffi
dotnet test --solution Lowline.slnx
```
