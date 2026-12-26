using System.Text;
using System.Text.Json;

namespace Lowline;

/// <summary>One form's round with the decider: the records settled for it learned, its decided fields answered, a
/// person's save settled and learned from, and its thresholds chosen again when they no longer stand.</summary>
/// <remarks>
/// The engine keeps what answers but stores nothing: hand it the stored records (<see cref="Learn"/>) and the stored
/// tuning (<see cref="Restore"/>) when it starts, store each record <see cref="Settle"/> gives back, and store the
/// tuning <see cref="Tune"/> gives back. Keep one engine per form and per store — records kept apart, one workplace's
/// from another's, take engines of their own. <see cref="LowlineForms"/> does all of that over an
/// <see cref="ILowlineStore"/>.
/// <para>Safe to share across threads: <see cref="Propose"/> runs alongside other proposals; the calls that change the
/// engine run one at a time.</para>
/// </remarks>
public sealed unsafe class LowlineEngine : IDisposable
{
    private readonly ReaderWriterLockSlim _lock = new();
    private nint _handle;

    private LowlineEngine(nint handle) => _handle = handle;

    /// <summary>An engine for the form <paramref name="definitionJson"/> describes: a JSON object with <c>name</c> (what
    /// the decider's memories are kept under), the form as <c>form</c> (the engine's form: <c>fields</c>, each with
    /// <c>name</c>, <c>kind</c> and, for a choice, <c>choices</c>) or as <c>formdown</c> (what formdown's
    /// <c>getSchema()</c> gives), and optionally <c>inference</c>, <c>tune</c>, <c>formVersion</c> (the edition of the
    /// form's code lists its records are written under) and <c>revisions</c> (what changed between editions, by which
    /// records settled before a change teach by today's codes).</summary>
    /// <exception cref="ArgumentException">The definition does not read, or its form has no field to decide.</exception>
    public static LowlineEngine Create(string definitionJson)
    {
        ArgumentNullException.ThrowIfNull(definitionJson);
        Native.EnsureCompatible();
        var text = new Utf8(definitionJson);
        nint handle;
        fixed (byte* p = text.Bytes)
        {
            Native.Check(Native.EngineNew(text.At(p), &handle));
        }

        return new LowlineEngine(handle);
    }

    /// <summary>How many records the engine holds, one per record id. Not how many taught it: a field settled by
    /// <see cref="SettledBy.Application"/> (an import, a file another program wrote) is held but teaches nothing.</summary>
    public int Settled
    {
        get
        {
            using var _ = Read();
            return (int)Native.EngineSettled(_handle);
        }
    }

    /// <summary>Learns settled records — the stored ones at start-up, or ones settled elsewhere since — in settlement
    /// order. A record whose id was learned before replaces what that one taught.</summary>
    /// <exception cref="ArgumentException">A record does not read, or holds a value for a field the form does not have;
    /// nothing is learned.</exception>
    public void Learn(IEnumerable<string> records)
    {
        var lines = new Utf8(Lines(records));
        using var _ = Write();
        fixed (byte* p = lines.Bytes)
        {
            Changed(Native.EngineLearn(_handle, lines.At(p)));
        }
    }

    /// <summary>Forgets the records <paramref name="ids"/> taught — records deleted since they were learned — so the
    /// engine answers as if they had never been learned, without learning the rest again. An id it never learned is
    /// passed by.</summary>
    public void Forget(IEnumerable<string> ids)
    {
        ArgumentNullException.ThrowIfNull(ids);
        var text = new Utf8(JsonSerializer.Serialize(ids.ToList(), LowlineJson.Default.ListString));
        using var _ = Write();
        fixed (byte* p = text.Bytes)
        {
            Changed(Native.EngineForget(_handle, text.At(p)));
        }
    }

    /// <summary>Puts back a tuning the host stored; <c>null</c> leaves the engine untuned, and so does a tuning another
    /// version of the engine stored in a shape this one does not read — <see cref="Stale"/> is then <c>untuned</c>, and
    /// it is chosen again. Restore it after learning the stored records, so that whether it still stands is judged on
    /// them.</summary>
    /// <exception cref="ArgumentException">The text is no tuning at all.</exception>
    public void Restore(string? tuning)
    {
        var text = new Utf8(tuning);
        using var _ = Write();
        fixed (byte* p = text.Bytes)
        {
            Changed(Native.EngineRestore(_handle, text.At(p)));
        }
    }

    /// <summary>Puts back a prior for one decided field — its thresholds measured on records kept elsewhere, as JSON
    /// (what <see cref="Prior"/> gives) — to answer the field with while its own thresholds do not stand: before any are
    /// chosen, and after a choice that set none. Its promises are the field's, with its source beside them
    /// (<see cref="Proposal.Prior"/>, <see cref="FieldReport.Prior"/>). The tuning <see cref="Tune"/> gives back owes it
    /// nothing.</summary>
    /// <returns><c>null</c> when it was put back; otherwise why not (<see cref="PriorRefusal"/>) — measured with another
    /// version of the decider, for a field the form does not decide, or keyed on fields the form does not have — and
    /// nothing changes.</returns>
    /// <exception cref="ArgumentException">The prior is not JSON of a prior's shape.</exception>
    public PriorRefusal? RestorePrior(string prior)
    {
        ArgumentNullException.ThrowIfNull(prior);
        var text = new Utf8(prior);
        nuint length;
        string json;
        using (Write())
        {
            fixed (byte* p = text.Bytes)
            {
                Changed(Native.EngineRestorePrior(_handle, text.At(p), &length));
            }

            json = Native.Result(length);
        }

        return JsonSerializer.Deserialize(json, LowlineJson.Default.PriorRefusal);
    }

    /// <summary>The field's thresholds as a prior measured on this engine's records, described as
    /// <paramref name="source"/>, as JSON for <see cref="RestorePrior"/> — for a host making a sample to ship with the
    /// form; <c>null</c> while the field's own thresholds do not stand.</summary>
    public string? Prior(string field, string source)
    {
        ArgumentNullException.ThrowIfNull(field);
        ArgumentNullException.ThrowIfNull(source);
        var fieldText = new Utf8(field);
        var sourceText = new Utf8(source);
        nuint length;
        string json;
        using (Read())
        {
            fixed (byte* f = fieldText.Bytes)
            fixed (byte* s = sourceText.Bytes)
            {
                Native.Check(Native.EnginePrior(_handle, fieldText.At(f), sourceText.At(s), &length));
            }

            json = Native.Result(length);
        }

        return json == "null" ? null : json;
    }

    /// <summary>Why the thresholds should be chosen again, or <c>null</c> while they stand: <c>untuned</c> when none
    /// were chosen or restored, <c>tuning</c> with the decider's reason as <see cref="Staleness.Detail"/> — another
    /// version of it, a changed form, settings it was asked with, the learned records grown or shrunk by a tenth
    /// since the choice, or one decided field's own settlements that teach grown or shrunk by a tenth — or <c>tune</c> when only settings of the engine's own (the definition's <c>tune</c>) differ
    /// from the ones the tuning was chosen under.</summary>
    public Staleness? Stale
    {
        get
        {
            nuint length;
            string json;
            using (Read())
            {
                Native.Check(Native.EngineStale(_handle, &length));
                json = Native.Result(length);
            }

            var element = JsonSerializer.Deserialize(json, LowlineJson.Default.JsonElement);
            return element.ValueKind switch
            {
                JsonValueKind.Null => null,
                JsonValueKind.String => new Staleness(element.GetString()!),
                _ => element.EnumerateObject().Select(p => new Staleness(p.Name, p.Value.Clone())).Single(),
            };
        }
    }

    /// <summary>How each decided field's replays went when the thresholds were chosen, in the form's order — kept with
    /// the tuning, so an engine restored from storage reports the same; <c>null</c> while none were chosen or restored.
    /// </summary>
    public IReadOnlyList<FieldReport>? Report
    {
        get
        {
            nuint length;
            string json;
            using (Read())
            {
                Native.Check(Native.EngineReport(_handle, &length));
                json = Native.Result(length);
            }

            return JsonSerializer.Deserialize(json, LowlineJson.Default.ListFieldReport);
        }
    }

    /// <summary>Chooses the decided fields' thresholds again on the settled records — all of them, as the host stores
    /// them — and learns them; returns the tuning to store.</summary>
    public string Tune(IEnumerable<string> records)
    {
        var lines = new Utf8(Lines(records));
        nuint length;
        using var _ = Write();
        fixed (byte* p = lines.Bytes)
        {
            Changed(Native.EngineTune(_handle, lines.At(p), &length));
        }

        return Native.Result(length);
    }

    /// <summary>The tuning <see cref="Tune"/> would choose on <paramref name="records"/>, leaving the engine as it is:
    /// proposals go on alongside it. Put the result in with <see cref="Restore"/>. The records should be the ones the
    /// engine has learned.</summary>
    public string Choose(IEnumerable<string> records)
    {
        var lines = new Utf8(Lines(records));
        nuint length;
        using var _ = Read();
        fixed (byte* p = lines.Bytes)
        {
            Native.Check(Native.EngineChoose(_handle, lines.At(p), &length));
        }

        return Native.Result(length);
    }

    /// <summary>What the answers came to on <paramref name="records"/> — the settled records as the host stores them —
    /// counted without content, by decided field: how often an answer was offered, how people settled it, and how the
    /// precision it realized compares with the one it promised. Nothing is learned or changed.</summary>
    public IReadOnlyDictionary<string, AttributeUsage> Usage(IEnumerable<string> records)
    {
        var lines = new Utf8(Lines(records));
        nuint length;
        using var _ = Read();
        fixed (byte* p = lines.Bytes)
        {
            Native.Check(Native.EngineUsage(_handle, lines.At(p), &length));
        }

        return JsonSerializer.Deserialize(Native.Result(length), LowlineJson.Default.DictionaryStringAttributeUsage)!;
    }

    /// <summary>The settled <paramref name="records"/> — as the host stores them — cut by the ISO week and form version
    /// each decision was first settled in, with each cut's usage counts (<see cref="Usage"/>): what a host can send on
    /// about how its answers went. No value, text, settler or record id is in it, and the engine sends it nowhere. A
    /// record settled again later (an audit) is counted in the cut of its first settlement. Nothing is learned or
    /// changed.</summary>
    public LowlineAggregate Aggregate(IEnumerable<string> records)
    {
        var lines = new Utf8(Lines(records));
        nuint length;
        using var _ = Read();
        fixed (byte* p = lines.Bytes)
        {
            Native.Check(Native.EngineAggregate(_handle, lines.At(p), &length));
        }

        return JsonSerializer.Deserialize(Native.Result(length), LowlineJson.Default.LowlineAggregate)!;
    }

    /// <summary>The counts of the settled <paramref name="records"/> — as the host stores them — for the ISO weeks over by
    /// <paramref name="now"/>, to hand on as <paramref name="source"/>: <see cref="Aggregate"/> with each field and form
    /// version a number. The engine sends it nowhere. Nothing is learned or changed.</summary>
    public LowlineSharedCounts Share(IEnumerable<string> records, string source, DateTimeOffset now)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(source);
        var lines = new Utf8(Lines(records));
        var name = new Utf8(source);
        nuint length;
        using var _ = Read();
        fixed (byte* p = lines.Bytes, n = name.Bytes)
        {
            Native.Check(Native.EngineShare(_handle, lines.At(p), name.At(n), Ticks(now), &length));
        }

        return JsonSerializer.Deserialize(Native.Result(length), LowlineJson.Default.LowlineSharedCounts)!;
    }

    /// <summary>Experimental. The decided fields whose suggestions stopped keeping their promise on
    /// <paramref name="records"/> — all the settled records as the host stores them, in any order: of a field's last
    /// hundred suggestions whose rightness came back (taken, changed, or held back and checked), fewer were right than the
    /// target precision less 0.15. Empty while every field keeps it, or has fewer than a hundred such suggestions.
    /// Nothing is learned or changed.</summary>
    /// <remarks>It is what a change of meaning nobody named looks like from the records: a code list was revised, the
    /// engine goes on suggesting by the old meaning, and people keep changing it. A run of unusual records can look the
    /// same, so it is a reason to look at the field, not a verdict. Choosing the thresholds again does not mend a changed
    /// meaning; forgetting the records settled under the old one (<see cref="Forget"/>) does.</remarks>
    public IReadOnlyList<UnkeptPromise> UnkeptPromises(IEnumerable<string> records)
    {
        var lines = new Utf8(Lines(records));
        nuint length;
        using var _ = Read();
        fixed (byte* p = lines.Bytes)
        {
            Native.Check(Native.EngineUnkept(_handle, lines.At(p), &length));
        }

        return JsonSerializer.Deserialize(Native.Result(length), LowlineJson.Default.UnkeptPromiseArray)!;
    }

    /// <summary>Experimental. How the suggestions of each decided field that takes one value came back on
    /// <paramref name="records"/> — all the settled records, in any order — value by settled value, by today's codes: of the
    /// last thirty judged for the records settled as a value, how many were right, and what was most often suggested in its
    /// place. A value none of whose records had a suggestion is not listed. Nothing is learned or changed.</summary>
    /// <remarks><see cref="UnkeptPromises"/> speaks for a field as a whole, and a field can keep its promise while the
    /// records of one value are answered wrongly nearly every time — of a code that has just come into use most of all. A
    /// low share alone does not say that something changed: rare values are often answered with common ones all along.
    /// Read it with <see cref="RealizedValue.Before"/> and <see cref="RealizedValue.Since"/>.</remarks>
    public IReadOnlyList<RealizedValue> RealizedValues(IEnumerable<string> records)
    {
        var lines = new Utf8(Lines(records));
        nuint length;
        using var _ = Read();
        fixed (byte* p = lines.Bytes)
        {
            Native.Check(Native.EngineRealizedValues(_handle, lines.At(p), &length));
        }

        return JsonSerializer.Deserialize(Native.Result(length), LowlineJson.Default.RealizedValueArray)!;
    }

    /// <summary>The values <paramref name="records"/> hold for a closed choice field that are not among its choices, read
    /// by today's codes (<c>revisions</c> in the definition), with how many records hold each. Nothing is learned or
    /// changed.</summary>
    /// <remarks>It is how a code left out of the revisions shows when it was withdrawn or renumbered. A code whose number
    /// was given another meaning is still among the choices and does not show. An observed field that takes several values
    /// is not looked at.</remarks>
    public IReadOnlyList<UnlistedValue> UnlistedValues(IEnumerable<string> records)
    {
        var lines = new Utf8(Lines(records));
        nuint length;
        using var _ = Read();
        fixed (byte* p = lines.Bytes)
        {
            Native.Check(Native.EngineUnlisted(_handle, lines.At(p), &length));
        }

        return JsonSerializer.Deserialize(Native.Result(length), LowlineJson.Default.UnlistedValueArray)!;
    }

    /// <summary>What to show for each decided field of record <paramref name="id"/> that is still open, given its
    /// values so far, in the form's order. <paramref name="allowed"/> holds, by field, the choices this person may pick
    /// now; a field it leaves out may take any value. The record's own saved version is not evidence for itself.
    /// </summary>
    public IReadOnlyList<Proposal> Propose(
        string id,
        IReadOnlyDictionary<string, FieldValue> values,
        IReadOnlyDictionary<string, IReadOnlyList<string>>? allowed = null)
    {
        var idText = new Utf8(id);
        var valuesText = new Utf8(JsonSerializer.Serialize(new Dictionary<string, FieldValue>(values),
            LowlineJson.Default.DictionaryStringFieldValue));
        var allowedText = new Utf8(allowed is null
            ? null
            : JsonSerializer.Serialize(new Dictionary<string, IReadOnlyList<string>>(allowed),
                LowlineJson.Default.DictionaryStringIReadOnlyListString));
        nuint length;
        string json;
        using (Read())
        {
            fixed (byte* i = idText.Bytes, v = valuesText.Bytes, a = allowedText.Bytes)
            {
                Native.Check(Native.EnginePropose(_handle, idText.At(i), valuesText.At(v), allowedText.At(a), &length));
            }

            json = Native.Result(length);
        }

        return JsonSerializer.Deserialize(json, LowlineJson.Default.ListProposal)!;
    }

    /// <summary>What to show for the one decided field <paramref name="field"/> of record <paramref name="id"/>, given
    /// its values so far and <paramref name="typed"/>, the text a person has typed into it so far — asked again with
    /// each character while the field stays open. With text typed, only a value that begins with it is suggested (ignoring
    /// case), from values settled together with this record's other values, held to the threshold chosen for that many
    /// characters; a field not written out as free text, or typed past the lengths thresholds were chosen for, is answered
    /// nothing while typed into (<see cref="Abstain.Unsure"/>). Without text typed it is the field's proposal among
    /// <see cref="Propose"/>'s. <c>null</c> when the field is not a decided field still open.</summary>
    public Proposal? ProposeField(
        string id,
        IReadOnlyDictionary<string, FieldValue> values,
        string field,
        string? typed = null,
        IReadOnlyDictionary<string, IReadOnlyList<string>>? allowed = null)
    {
        var idText = new Utf8(id);
        var valuesText = new Utf8(Values(values));
        var allowedText = new Utf8(Allowed(allowed));
        var fieldText = new Utf8(field);
        var typedText = new Utf8(typed);
        nuint length;
        string json;
        using (Read())
        {
            fixed (byte* i = idText.Bytes, v = valuesText.Bytes, a = allowedText.Bytes, f = fieldText.Bytes,
                   t = typedText.Bytes)
            {
                Native.Check(Native.EngineProposeField(
                    _handle, idText.At(i), valuesText.At(v), allowedText.At(a), fieldText.At(f), typedText.At(t),
                    &length));
            }

            json = Native.Result(length);
        }

        return JsonSerializer.Deserialize(json, LowlineJson.Default.Proposal);
    }

    /// <summary>The fields a host's model may fill for a record holding <paramref name="values"/>: those still empty
    /// that take one value, a closed choice field's choices narrowed to those this person may pick
    /// (<paramref name="allowed"/>). What to tell the model to answer.</summary>
    public IReadOnlyList<FillField> Describe(
        IReadOnlyDictionary<string, FieldValue> values,
        IReadOnlyDictionary<string, IReadOnlyList<string>>? allowed = null)
    {
        var valuesText = new Utf8(Values(values));
        var allowedText = new Utf8(Allowed(allowed));
        nuint length;
        string json;
        using (Read())
        {
            fixed (byte* v = valuesText.Bytes, a = allowedText.Bytes)
            {
                Native.Check(Native.EngineDescribe(_handle, valuesText.At(v), allowedText.At(a), &length));
            }

            json = Native.Result(length);
        }

        return JsonSerializer.Deserialize(json, LowlineJson.Default.ListFillField)!;
    }

    /// <summary>What to show for each field the host's model answered (<paramref name="answered"/>) for a record
    /// holding <paramref name="values"/>: its value as a suggestion from elsewhere — shown for the person to take, never
    /// put in on its own, and not counted for the decider — or why there is none.</summary>
    public IReadOnlyList<Proposal> Fill(
        IReadOnlyDictionary<string, FieldValue> values,
        IReadOnlyDictionary<string, FieldValue> answered,
        IReadOnlyDictionary<string, IReadOnlyList<string>>? allowed = null)
    {
        var valuesText = new Utf8(Values(values));
        var allowedText = new Utf8(Allowed(allowed));
        var answeredText = new Utf8(Values(answered));
        nuint length;
        string json;
        using (Read())
        {
            fixed (byte* v = valuesText.Bytes, a = allowedText.Bytes, m = answeredText.Bytes)
            {
                Native.Check(Native.EngineFill(
                    _handle, valuesText.At(v), allowedText.At(a), answeredText.At(m), &length));
            }

            json = Native.Result(length);
        }

        return JsonSerializer.Deserialize(json, LowlineJson.Default.ListProposal)!;
    }

    /// <summary>What to show for the decided field <paramref name="field"/> of record <paramref name="id"/> once the
    /// host's model has judged what a proposal asked for (<see cref="Abstain.NeedsJudgement"/>, the fields and values
    /// to read in <see cref="Proposal.Asks"/>). <paramref name="ranked"/> holds the model's values, best first. They
    /// join the decider's candidates after values a memory trusts and before its guesses; a trusted one among the
    /// field's choices is shown as the decider's answer from the <see cref="Layer.Judgement"/> layer, so a person
    /// taking it settles it as any other answer. Where a memory has evidence the judgement changes nothing.
    /// <c>null</c> when the field is not a decided field still open.</summary>
    public Proposal? Offer(
        string id,
        IReadOnlyDictionary<string, FieldValue> values,
        string field,
        IReadOnlyList<JudgedValue> ranked,
        IReadOnlyDictionary<string, IReadOnlyList<string>>? allowed = null)
    {
        var idText = new Utf8(id);
        var valuesText = new Utf8(Values(values));
        var allowedText = new Utf8(Allowed(allowed));
        var fieldText = new Utf8(field);
        var rankedText = new Utf8(JsonSerializer.Serialize(ranked.ToList(), LowlineJson.Default.ListJudgedValue));
        nuint length;
        string json;
        using (Read())
        {
            fixed (byte* i = idText.Bytes, v = valuesText.Bytes, a = allowedText.Bytes, f = fieldText.Bytes,
                   r = rankedText.Bytes)
            {
                Native.Check(Native.EngineOffer(
                    _handle, idText.At(i), valuesText.At(v), allowedText.At(a), fieldText.At(f), rankedText.At(r),
                    &length));
            }

            json = Native.Result(length);
        }

        return JsonSerializer.Deserialize(json, LowlineJson.Default.Proposal);
    }

    private static string Values(IReadOnlyDictionary<string, FieldValue> values) =>
        JsonSerializer.Serialize(new Dictionary<string, FieldValue>(values), LowlineJson.Default.DictionaryStringFieldValue);

    /// <summary>Refuses a probability that is not a number before it is written as JSON, which cannot hold one: the
    /// engine refuses a probability outside (0, 1] with its own words, and this makes NaN and infinity say the same
    /// instead of the serializer's.</summary>
    private static void NotNumbers(IReadOnlyDictionary<string, double>? probabilities, string what)
    {
        if (probabilities is null)
        {
            return;
        }

        foreach (var (field, probability) in probabilities)
        {
            if (!double.IsFinite(probability))
            {
                throw new ArgumentException(
                    $"'{field}' is {what} with {probability}, not a probability above 0 and at most 1");
            }
        }
    }

    private static string? Allowed(IReadOnlyDictionary<string, IReadOnlyList<string>>? allowed) =>
        allowed is null
            ? null
            : JsonSerializer.Serialize(new Dictionary<string, IReadOnlyList<string>>(allowed),
                LowlineJson.Default.DictionaryStringIReadOnlyListString);

    /// <summary>Settles record <paramref name="id"/> as saved — its values, and <paramref name="draft"/>, the account
    /// kept while it was written (what was shown, taken, turned down; <c>null</c> for a record written with nothing
    /// shown) — learns it, and gives back the record to store. A value the form does not hold (a field it does not have,
    /// several values for one that takes one, a value none of a choice field's choices) is refused with
    /// <see cref="ArgumentException"/>, as is a draft that says a suggestion was shown or held back for a field the form does
    /// not have, and nothing is learned. <paramref name="attestation"/>, when the host
    /// vouches for who settled the record, its batch or which fields were drawn for a check, replaces the draft's own
    /// word on them — the draft is what the form says of itself, which a host that cannot trust the screen does not
    /// take — and a probability that is none, or a field it says was drawn for a check that the form does not decide, is refused as a
    /// value the form does not hold is.</summary>
    public SettledRecord Settle(
        string id,
        IReadOnlyDictionary<string, FieldValue> saved,
        Draft? draft,
        SettledBy by,
        DateTimeOffset settledAt,
        Attestation? attestation = null)
    {
        var idText = new Utf8(id);
        var savedText = new Utf8(JsonSerializer.Serialize(new Dictionary<string, FieldValue>(saved),
            LowlineJson.Default.DictionaryStringFieldValue));
        var draftText = new Utf8(draft?.ToJson());
        NotNumbers(attestation?.Held, "attested as drawn for a check");
        var attestText = new Utf8(attestation is null
            ? null
            : JsonSerializer.Serialize(attestation, LowlineJson.Default.Attestation));
        var ticks = Ticks(settledAt);
        var party = by == SettledBy.Person ? Native.SettledByPerson : Native.SettledByApplication;
        nuint length;
        string json;
        using (Write())
        {
            fixed (byte* i = idText.Bytes, s = savedText.Bytes, d = draftText.Bytes, a = attestText.Bytes)
            {
                Changed(Native.EngineSettle(
                    _handle, idText.At(i), savedText.At(s), draftText.At(d), attestText.At(a), party, ticks, &length));
            }

            json = Native.Result(length);
        }

        return new SettledRecord(id, settledAt, json);
    }

    /// <summary>The record to store for <paramref name="id"/>, settled elsewhere — for a host whose records are kept
    /// somewhere of its own (files, an existing database) and that builds the engine's store from them: its
    /// <paramref name="saved"/> values, how each decided field was settled (<paramref name="settled"/>; a decided field
    /// left out was settled by a person with nothing in view), the fields whose answer was held back for a check while
    /// it was written, each with the probability it was drawn with (<paramref name="checks"/> — settled as
    /// <see cref="SettlementKind.Check"/>), when, and — as <see cref="Settle"/> reads it — the <paramref name="draft"/>
    /// account of what was shown, which gives the record the answer in view, its layer and promise, the time to settle,
    /// the order values arrived in and who settled it; what it does not report is left out, and the record is not
    /// stamped with the form's version. Nothing is learned: hand the records to <see cref="Learn"/>
    /// together, in settlement order. A field with no value saved is not settled.</summary>
    /// <exception cref="ArgumentException">A value, settlement, check or suggestion in the draft for what the form does not hold; a check said in
    /// <paramref name="settled"/>, which carries its probability in <paramref name="checks"/>.</exception>
    public SettledRecord Record(
        string id,
        IReadOnlyDictionary<string, FieldValue> saved,
        IReadOnlyDictionary<string, SettlementKind>? settled,
        DateTimeOffset settledAt,
        IReadOnlyDictionary<string, double>? checks = null,
        Draft? draft = null)
    {
        NotNumbers(checks, "checked");
        var idText = new Utf8(id);
        var savedText = new Utf8(Values(saved));
        var settledText = new Utf8(settled is null
            ? null
            : JsonSerializer.Serialize(new Dictionary<string, SettlementKind>(settled),
                LowlineJson.Default.DictionaryStringSettlementKind));
        var checksText = new Utf8(checks is null
            ? null
            : JsonSerializer.Serialize(new Dictionary<string, double>(checks), LowlineJson.Default.DictionaryStringDouble));
        var draftText = new Utf8(draft?.ToJson());
        nuint length;
        string json;
        using (Read())
        {
            fixed (byte* i = idText.Bytes, s = savedText.Bytes, k = settledText.Bytes, c = checksText.Bytes, d = draftText.Bytes)
            {
                Native.Check(Native.EngineRecord(
                    _handle, idText.At(i), savedText.At(s), settledText.At(k), checksText.At(c), draftText.At(d), Ticks(settledAt),
                    &length));
            }

            json = Native.Result(length);
        }

        return new SettledRecord(id, settledAt, json);
    }

    /// <summary>A time in the engine's unit: 100-nanosecond ticks since the Unix epoch, UTC.</summary>
    internal static long Ticks(DateTimeOffset at) => at.UtcTicks - DateTimeOffset.UnixEpoch.UtcTicks;

    private static string Lines(IEnumerable<string> records)
    {
        ArgumentNullException.ThrowIfNull(records);
        var text = new StringBuilder();
        foreach (var record in records)
        {
            text.Append(record).Append('\n');
        }

        return text.ToString();
    }

    private volatile bool _broken;

    /// <summary>Whether a call that changes the engine failed partway: every call from then on is refused
    /// (<see cref="LowlineBrokenException"/>).</summary>
    internal bool IsBroken => _broken;

    /// <summary>As <see cref="Native.Check"/>, for a call that changes the engine.</summary>
    internal void Changed(int status)
    {
        if (status is Native.Panic or Native.Broken)
        {
            _broken = true;
        }

        Native.Check(status);
    }

    private Held Read()
    {
        _lock.EnterReadLock();
        if (_handle == 0)
        {
            _lock.ExitReadLock();
            throw new ObjectDisposedException(nameof(LowlineEngine));
        }

        return new Held(_lock, write: false);
    }

    private Held Write()
    {
        _lock.EnterWriteLock();
        if (_handle == 0)
        {
            _lock.ExitWriteLock();
            throw new ObjectDisposedException(nameof(LowlineEngine));
        }

        return new Held(_lock, write: true);
    }

    /// <summary>Frees the native engine.</summary>
    public void Dispose()
    {
        _lock.EnterWriteLock();
        try
        {
            Native.EngineFree(_handle);
            _handle = 0;
        }
        finally
        {
            _lock.ExitWriteLock();
        }
    }

    private readonly struct Held(ReaderWriterLockSlim held, bool write) : IDisposable
    {
        public void Dispose()
        {
            if (write)
            {
                held.ExitWriteLock();
            }
            else
            {
                held.ExitReadLock();
            }
        }
    }
}

/// <summary>The engine refused what it was given about one field — nothing was learned or changed. A host puts it beside
/// the field, in its own words, from <see cref="Refusal"/>; the message is the engine's own sentence, for a log, and may
/// quote a value. Input refused for something that is not about one field is an <see cref="ArgumentException"/> of no
/// narrower kind.</summary>
public sealed class LowlineRefusedException(string message, Refusal refusal) : ArgumentException(message)
{
    /// <summary>The field, and why.</summary>
    public Refusal Refusal { get; } = refusal;
}

/// <summary>A prior a form cannot take (<see cref="LowlineForms.Define"/>, <see cref="LowlineOptions.Form"/>): which
/// field it was for, and why, in <see cref="Refusal"/> for a host to say in its own words. Nothing was defined.</summary>
public sealed class LowlinePriorRefusedException(string message, PriorRefusal refusal) : ArgumentException(message)
{
    /// <summary>The field the prior was for, and why it was refused.</summary>
    public PriorRefusal Refusal { get; } = refusal;
}

/// <summary>An engine an earlier call left broken: a call that changed it failed partway, so what it holds can no
/// longer be trusted. Dispose it and build it again from the stored records.</summary>
public sealed class LowlineBrokenException(string message) : InvalidOperationException(message);
