using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization;

namespace Lowline;

/// <summary>The account of one record while it is written: what it held when opened, and for each field the suggestion
/// last shown and what became of it. The engine turns it, with the saved values, into what each decided field teaches —
/// so a value taken from a suggestion is never counted as one typed with nothing in view.
/// <para>A host with a form of its own reports what the person sees and does — <see cref="Show(Proposal)"/>,
/// <see cref="Decline"/>, <see cref="Hold(Proposal, double)"/> — and gives the draft with the saved values to
/// <see cref="LowlineForms.SettleAsync"/> or <see cref="LowlineEngine.Settle"/>. Typing needs no report: the saved value
/// says what was typed. The times, the order values arrived in, who settled and the batch are optional; what is not
/// reported is left out of the record.</para>
/// <para>A web page keeps its own (<c>&lt;lowline-form&gt;</c>, or <c>Draft</c> in <c>@iyulab/lowline-form</c>) and
/// sends it as JSON: <see cref="Parse"/> takes it, and a request type may hold a <see cref="Draft"/> as it is. A part the
/// engine does not know is read past, so a page newer than the server still settles. Not safe for use by several
/// threads at once.</para></summary>
[JsonConverter(typeof(DraftConverter))]
public sealed class Draft
{
    private readonly JsonObject _account;

    private Draft(JsonObject account) => _account = account;

    /// <summary>A new record, holding nothing yet.</summary>
    public Draft()
        : this(new JsonObject())
    {
    }

    /// <summary>A saved record opened again, holding <paramref name="opened"/>: a value saved unchanged with nothing in
    /// view is then told apart from one a person entered.</summary>
    public Draft(IReadOnlyDictionary<string, FieldValue> opened)
        : this()
    {
        ArgumentNullException.ThrowIfNull(opened);
        _account["opened"] = JsonSerializer.SerializeToNode(
            new Dictionary<string, FieldValue>(opened), LowlineJson.Default.DictionaryStringFieldValue);
    }

    /// <summary>The draft a form sent, from its JSON. The engine reads it when the record is settled, and refuses one that
    /// is not in a draft's shape.</summary>
    /// <exception cref="ArgumentException"><paramref name="json"/> is not a JSON object.</exception>
    public static Draft Parse(string json)
    {
        ArgumentNullException.ThrowIfNull(json);
        try
        {
            return JsonNode.Parse(json) is JsonObject account
                ? new Draft(account)
                : throw new ArgumentException("draft does not read: it is not a JSON object", nameof(json));
        }
        catch (JsonException unread)
        {
            throw new ArgumentException($"draft does not read: {unread.Message}", nameof(json), unread);
        }
    }

    /// <summary>Who settles the record, as an opaque id the host gives — one person, one id; not a name.</summary>
    public string? Settler
    {
        get => (string?)_account["by"];
        set => Set(_account, "by", value is null ? null : JsonValue.Create(value));
    }

    /// <summary>The batch the record is settled in, when several came at once from one source.</summary>
    public string? Batch
    {
        get => (string?)_account["batch"];
        set => Set(_account, "batch", value is null ? null : JsonValue.Create(value));
    }

    /// <summary>The suggestion of <paramref name="proposal"/> came into view, with the layer that gave it and the precision
    /// it promised, so that the record can say both. It replaces one shown before; a suggestion turned down stays turned
    /// down only if this is the same one. Answers <c>false</c>, changing nothing, for a proposal with no suggestion.
    /// </summary>
    public bool Show(Proposal proposal)
    {
        ArgumentNullException.ThrowIfNull(proposal);
        if (proposal.Suggestion is not { } suggestion)
        {
            return false;
        }

        Show(proposal.Field, suggestion);
        Report(Track(proposal.Field), proposal);
        return true;
    }

    /// <summary>A suggestion came into view for <paramref name="field"/> that is no <see cref="Proposal"/> — a value from the
    /// host's model, say, with <see cref="Suggestion.Origin"/> <c>other</c>. As <see cref="Show(Proposal)"/>, with no layer or
    /// promise.</summary>
    public void Show(string field, Suggestion suggestion)
    {
        ArgumentNullException.ThrowIfNull(suggestion);
        var track = Track(field);
        var shown = JsonSerializer.SerializeToNode(suggestion, LowlineJson.Default.Suggestion);
        if (track["shown"] is not { } before
            || JsonSerializer.Deserialize(before, LowlineJson.Default.Suggestion) != suggestion)
        {
            track["declined"] = false;
            track.Remove("promise_shown");
        }

        track["shown"] = shown;
        track.Remove("held");
        track.Remove("withheld");
        Report(track, null);
    }

    /// <summary>The person turned down the suggestion in view for <paramref name="field"/>. Answers <c>false</c>, changing
    /// nothing, when none has been shown for it.</summary>
    public bool Decline(string field)
    {
        if (Known(field) is not { } track || track["shown"] is null)
        {
            return false;
        }

        track["declined"] = true;
        return true;
    }

    /// <summary>The answer of <paramref name="proposal"/> is held back for a check, drawn with <paramref name="probability"/>
    /// (<see cref="Recheck.Draw"/>): the value the person settles is a <see cref="SettlementKind.Check"/>, and the record
    /// says what they were not shown. A suggestion shown afterwards ends the check. Answers <c>false</c>, changing nothing,
    /// for a proposal with no suggestion.</summary>
    public bool Hold(Proposal proposal, double probability)
    {
        ArgumentNullException.ThrowIfNull(proposal);
        if (proposal.Suggestion is not { } suggestion)
        {
            return false;
        }

        Hold(proposal.Field, probability);
        var track = Track(proposal.Field);
        track["withheld"] = JsonSerializer.SerializeToNode(suggestion, LowlineJson.Default.Suggestion);
        Report(track, proposal);
        return true;
    }

    /// <summary>As <see cref="Hold(Proposal, double)"/>, saying nothing of the answer held back.</summary>
    /// <exception cref="ArgumentOutOfRangeException"><paramref name="probability"/> is not above 0 and at most 1.</exception>
    public void Hold(string field, double probability)
    {
        if (!(probability > 0 && probability <= 1))
        {
            throw new ArgumentOutOfRangeException(
                nameof(probability), probability, "a check is drawn with a probability above 0 and at most 1");
        }

        var track = Track(field);
        track.Remove("shown");
        track.Remove("declined");
        track.Remove("withheld");
        track.Remove("promise_shown");
        track["held"] = probability;
        Report(track, null);
    }

    /// <summary>Whether the promise of the suggestion shown for <paramref name="field"/> was displayed beside it, and the
    /// probability that was drawn with (<see cref="PromiseDisplay.Draw"/>). Report it after the suggestion came into view: it
    /// stands until another is shown, or the answer is held back. Answers <c>false</c>, changing nothing, when no suggestion
    /// is shown or <paramref name="shown"/> is an outcome its probability rules out.</summary>
    public bool ShowPromise(string field, PromiseShown shown)
    {
        ArgumentNullException.ThrowIfNull(shown);
        var possible = shown.Probability >= 0 && shown.Probability <= 1
            && shown.Probability != (shown.Shown ? 0 : 1);
        if (!possible || Known(field) is not { } track || track["shown"] is null)
        {
            return false;
        }

        track["promise_shown"] = JsonSerializer.SerializeToNode(shown, LowlineJson.Default.PromiseShown);
        return true;
    }

    /// <summary>The record was opened at <paramref name="milliseconds"/> on the host's clock — any steady one, such as
    /// <see cref="Environment.TickCount64"/>: only differences are read.</summary>
    public void OpenAt(long milliseconds) => _account["opened_at"] = Time(milliseconds);

    /// <summary>The record is saved at <paramref name="milliseconds"/> on the same clock; report it just before settling.
    /// </summary>
    public void SaveAt(long milliseconds) => _account["saved_at"] = Time(milliseconds);

    /// <summary>The person reached <paramref name="field"/>, or its suggestion came into view, at
    /// <paramref name="milliseconds"/> on the same clock. Only the first report for a field counts: the time to settle it runs
    /// from there.</summary>
    public void Reach(string field, long milliseconds)
    {
        var at = Time(milliseconds);
        var track = Track(field);
        track["at"] ??= at;
    }

    /// <summary>The current value of <paramref name="field"/> arrived now: it moves to the end of the order values arrived in.
    /// </summary>
    public void Arrived(string field)
    {
        ArgumentNullException.ThrowIfNull(field);
        if (_account["arrival"] is not JsonArray arrival)
        {
            _account["arrival"] = arrival = [];
        }

        for (var i = arrival.Count - 1; i >= 0; i--)
        {
            if ((string?)arrival[i] == field)
            {
                arrival.RemoveAt(i);
            }
        }

        arrival.Add((JsonNode)field);
    }

    /// <summary>The draft as JSON, as the engine reads it and <see cref="Parse"/> takes it back.</summary>
    public string ToJson() => _account.ToJsonString();

    /// <inheritdoc cref="ToJson" />
    public override string ToString() => ToJson();

    private JsonObject? Known(string field)
    {
        ArgumentNullException.ThrowIfNull(field);
        return _account["fields"]?[field] as JsonObject;
    }

    private JsonObject Track(string field)
    {
        if (Known(field) is { } known)
        {
            return known;
        }

        if (_account["fields"] is not JsonObject fields)
        {
            _account["fields"] = fields = [];
        }

        var track = new JsonObject();
        fields[field] = track;
        return track;
    }

    /// <summary>What <paramref name="proposal"/> says of its answer beyond the value — or, for none, nothing. A promise's
    /// source goes only with the promise.</summary>
    private static void Report(JsonObject track, Proposal? proposal)
    {
        Set(track, "layer", proposal?.Layer is { } layer ? JsonSerializer.SerializeToNode(layer, LowlineJson.Default.Layer) : null);
        Set(track, "promise", proposal?.Promise is { } promise ? JsonValue.Create(promise) : null);
        Set(track, "prior", proposal is { Promise: not null, Prior: { } prior } ? JsonValue.Create(prior) : null);
        Set(track, "score", proposal?.Score is { } score ? JsonValue.Create(score) : null);
    }

    private static void Set(JsonObject target, string name, JsonNode? value)
    {
        if (value is null)
        {
            target.Remove(name);
        }
        else
        {
            target[name] = value;
        }
    }

    private static JsonValue Time(long milliseconds)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(milliseconds);
        return JsonValue.Create(milliseconds);
    }

    /// <summary>Reads and writes a draft as its own JSON (<see cref="ToJson"/>). Public so that a host's own source-generated
    /// serializer context, which can only name accessible converters, can carry <see cref="Draft"/> too.</summary>
    public sealed class DraftConverter : JsonConverter<Draft>
    {
        /// <inheritdoc />
        public override Draft Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options) =>
            JsonNode.Parse(ref reader) is JsonObject account
                ? new Draft(account)
                : throw new JsonException("draft does not read: it is not a JSON object");

        /// <inheritdoc />
        public override void Write(Utf8JsonWriter writer, Draft value, JsonSerializerOptions options)
        {
            ArgumentNullException.ThrowIfNull(value);
            value._account.WriteTo(writer);
        }
    }
}
