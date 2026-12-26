using System.Text.Json;
using System.Text.Json.Serialization;

namespace Lowline;

/// <summary>What a field holds: one text, or several for a field that takes several. The engine compares values as
/// text, exactly.</summary>
[JsonConverter(typeof(FieldValue.FieldValueConverter))]
public readonly record struct FieldValue
{
    private readonly string? _one;
    private readonly IReadOnlyList<string>? _many;

    private FieldValue(string? one, IReadOnlyList<string>? many)
    {
        _one = one;
        _many = many;
    }

    /// <summary>One value.</summary>
    public static FieldValue One(string value) => new(value, null);

    /// <summary>Several values, for a field that takes several.</summary>
    public static FieldValue Many(IReadOnlyList<string> values) => new(null, values);

    /// <summary>The one value, or <c>null</c> for several.</summary>
    public string? Text => _one;

    /// <summary>The values: several, or the one as a list of one.</summary>
    public IReadOnlyList<string> Values => _many ?? (_one is null ? [] : [_one]);

    /// <summary>One value.</summary>
    public static implicit operator FieldValue(string value) => One(value);

    /// <summary>Several values.</summary>
    public static implicit operator FieldValue(string[] values) => Many(values);

    /// <summary>Reads and writes a value as the wire has it: a string for one value, an array for several. Public so that
    /// a host's own source-generated serializer context, which can only name accessible converters, can carry
    /// <see cref="FieldValue"/> too.</summary>
    public sealed class FieldValueConverter : JsonConverter<FieldValue>
    {
        /// <inheritdoc />
        public override FieldValue Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options)
        {
            if (reader.TokenType == JsonTokenType.String)
            {
                return One(reader.GetString()!);
            }

            var values = new List<string>();
            while (reader.Read() && reader.TokenType != JsonTokenType.EndArray)
            {
                values.Add(reader.GetString()!);
            }

            return Many(values);
        }

        /// <inheritdoc />
        public override void Write(Utf8JsonWriter writer, FieldValue value, JsonSerializerOptions options)
        {
            if (value._many is null)
            {
                writer.WriteStringValue(value._one ?? string.Empty);
                return;
            }

            writer.WriteStartArray();
            foreach (var each in value._many)
            {
                writer.WriteStringValue(each);
            }

            writer.WriteEndArray();
        }
    }
}

/// <summary>Who saved a record.</summary>
public enum SettledBy
{
    /// <summary>A person saved it — what they took, changed or typed teaches the decider.</summary>
    Person,

    /// <summary>The application saved it on its own: an import, another program's values.</summary>
    Application,
}

/// <summary>How a decided field was settled when its record was saved — what a record settled elsewhere says of each
/// field (<see cref="LowlineEngine.Record"/>). The decider counts its precision on the values a person settled with
/// nothing in view.</summary>
[JsonConverter(typeof(JsonStringEnumConverter<SettlementKind>))]
public enum SettlementKind
{
    /// <summary>The suggested value was taken as it was.</summary>
    Accept,

    /// <summary>A value other than the suggested one was settled while the suggestion was in view.</summary>
    Correct,

    /// <summary>The suggestion was turned down and the field left empty.</summary>
    Reject,

    /// <summary>The field held a value when the record was opened and was emptied.</summary>
    Revert,

    /// <summary>The value the record held when it was opened, saved again unchanged with no suggestion in view.</summary>
    Restore,

    /// <summary>The values of a field that takes several were settled.</summary>
    Set,

    /// <summary>A person settled a value with no suggestion in view.</summary>
    Enter,

    /// <summary>The application settled a value on its own — an import, another program's value.</summary>
    Fill,

    /// <summary>A person kept a value suggested by something other than the decider.</summary>
    AcceptOther,

    /// <summary>A person settled another value than one suggested by something other than the decider.</summary>
    CorrectOther,

    /// <summary>A person settled a value while the field's answer was held back for a check — given to
    /// <see cref="LowlineEngine.Record"/> through its checks, with the probability it was drawn with.</summary>
    Check,
}

/// <summary>Which part of the records a suggestion came from.</summary>
[JsonConverter(typeof(JsonStringEnumConverter<Layer>))]
public enum Layer
{
    /// <summary>Values settled together with this record's other values.</summary>
    [JsonStringEnumMemberName("key")] Key,

    /// <summary>The records most like this one.</summary>
    [JsonStringEnumMemberName("similar")] Similar,

    /// <summary>A judgement the host made outside the records, which the decider took in.</summary>
    [JsonStringEnumMemberName("judgement")] Judgement,
}

/// <summary>Which settlements a decided field's precision was counted on when its thresholds were chosen
/// (<see cref="FieldReport.Counting"/>).</summary>
[JsonConverter(typeof(JsonStringEnumConverter<Counting>))]
public enum Counting
{
    /// <summary>Values settled with nothing in view, and checks.</summary>
    [JsonStringEnumMemberName("unprompted")] Unprompted,

    /// <summary>Every value a person settled, taken from a suggestion or not.</summary>
    [JsonStringEnumMemberName("settled")] Settled,
}

/// <summary>Why a decided field is shown no suggestion.</summary>
[JsonConverter(typeof(JsonStringEnumConverter<Abstain>))]
public enum Abstain
{
    /// <summary>The form says the field is never suggested for.</summary>
    [JsonStringEnumMemberName("off")] Off,

    /// <summary>The records hold nothing that bears on the field yet.</summary>
    [JsonStringEnumMemberName("no-evidence")] NoEvidence,

    /// <summary>The records lean towards a value, but not as far as the field's threshold trusts.</summary>
    [JsonStringEnumMemberName("unsure")] Unsure,

    /// <summary>The records' value is not among the choices this person may pick now.</summary>
    [JsonStringEnumMemberName("not-allowed")] NotAllowed,

    /// <summary>Nothing in the records bears on the field, and a judgement from outside them could; see
    /// <see cref="Proposal.Asks"/>.</summary>
    [JsonStringEnumMemberName("needs-judgement")] NeedsJudgement,

    /// <summary>A value from the host's model that is not one of the field's choices — never moved to a nearby one.
    /// </summary>
    [JsonStringEnumMemberName("not-a-choice")] NotAChoice,

    /// <summary>A value from the host's model that the field cannot hold: not a number, a date or a time as it takes
    /// them.</summary>
    [JsonStringEnumMemberName("malformed")] Malformed,

    /// <summary>The records answer the field, but it is settled together with others (the form's
    /// <c>suggest:together</c>) and one of them, still open, is shown no suggestion (<see cref="Proposal.With"/>):
    /// shown alone, the sure answer would lead a person settling the unsure one.</summary>
    [JsonStringEnumMemberName("together")] Together,

    /// <summary>A value the field must not miss (the form's <c>mustCatch</c>, or <c>suggest:must-catch</c>) was settled
    /// before under one of this record's values that key the field, so the records answer nothing here, however sure they are of another
    /// value. The value is not named: naming it would suggest it.</summary>
    [JsonStringEnumMemberName("must-catch")] MustCatch,
}

/// <summary>What kind of value a field takes.</summary>
[JsonConverter(typeof(JsonStringEnumConverter<FieldKind>))]
public enum FieldKind
{
    /// <summary>Free text.</summary>
    [JsonStringEnumMemberName("text")] Text,

    /// <summary>A number.</summary>
    [JsonStringEnumMemberName("number")] Number,

    /// <summary>A date or a time, as a form writes them (<c>2026-10-23</c>, <c>14:05</c>).</summary>
    [JsonStringEnumMemberName("date")] Date,

    /// <summary>One of a list of choices.</summary>
    [JsonStringEnumMemberName("choice")] Choice,

    /// <summary>On or off: <c>true</c> or <c>false</c>.</summary>
    [JsonStringEnumMemberName("flag")] Flag,

    /// <summary>A record the field names, such as a customer.</summary>
    [JsonStringEnumMemberName("reference")] Reference,
}

/// <summary>One field a host's model may fill: its name, the kind of value it takes, and — for a choice field that
/// takes nothing else — the values this person may pick.</summary>
public sealed record FillField(
    [property: JsonPropertyName("name")] string Name,
    [property: JsonPropertyName("kind")] FieldKind Kind,
    [property: JsonPropertyName("choices")] IReadOnlyList<string>? Choices = null);

/// <summary>A suggestion shown for a field: a value, or — when <see cref="Fit"/> is <c>prefix</c> — a class the value
/// begins with.</summary>
public sealed record Suggestion(
    [property: JsonPropertyName("value")] string Value,
    [property: JsonPropertyName("origin")] string Origin = "decider",
    [property: JsonPropertyName("fit")] string Fit = "exact");

/// <summary>A value the host's model ranked for a decided field the records could not answer: its probability on the
/// model's own scale, and whether the model trusts it. Only a trusted value among the field's choices is shown.</summary>
public sealed record JudgedValue(
    [property: JsonPropertyName("value")] string Value,
    [property: JsonPropertyName("probability")] double Probability,
    [property: JsonPropertyName("trusted")] bool Trusted);

/// <summary>What a suggestion rests on: another field's value it was settled under (<see cref="Kind"/> <c>value</c>),
/// or a settled record like this one and how alike, from 0 to 1 (<c>record</c>). For a <c>value</c>,
/// <see cref="Record"/> is the settled record that settled the suggested value under it last — never the record asked
/// about, and null for a class of values. Whether the person may see a record named here is the host's to check.
/// </summary>
public sealed record Basis(
    [property: JsonPropertyName("kind")] string Kind,
    [property: JsonPropertyName("field")] string? Field = null,
    [property: JsonPropertyName("value")] string? Value = null,
    [property: JsonPropertyName("id")] string? Id = null,
    [property: JsonPropertyName("similarity")] double? Similarity = null,
    [property: JsonPropertyName("record")] string? Record = null);

/// <summary>What to show for one decided field: the suggestion and what it rests on, or why there is none.</summary>
public sealed record Proposal
{
    /// <summary>The decided field.</summary>
    [JsonPropertyName("field")] public required string Field { get; init; }

    /// <summary>The suggestion to show, if any.</summary>
    [JsonPropertyName("suggestion")] public Suggestion? Suggestion { get; init; }

    /// <summary>Whether the host may put the suggestion in as the field's starting value without a person taking it.
    /// </summary>
    [JsonPropertyName("prefill")] public bool Prefill { get; init; }

    /// <summary>Where the suggestion came from.</summary>
    [JsonPropertyName("layer")] public Layer? Layer { get; init; }

    /// <summary>What the suggestion rests on, strongest first.</summary>
    [JsonPropertyName("basis")] public IReadOnlyList<Basis> Basis { get => field ?? []; init; } = [];

    /// <summary>Why there is no suggestion, when there is none.</summary>
    [JsonPropertyName("abstain")] public Abstain? Abstain { get; init; }

    /// <summary>For <see cref="Lowline.Abstain.NeedsJudgement"/>: the fields and values a judgement from outside the
    /// records would read, each as a pair.</summary>
    [JsonPropertyName("asks")] public IReadOnlyList<IReadOnlyList<string>> Asks { get => field ?? []; init; } = [];

    /// <summary>For <see cref="Lowline.Abstain.Together"/>: the fields of its group, still open, that are shown no
    /// suggestion, in the form's order.</summary>
    [JsonPropertyName("with")] public IReadOnlyList<string> With { get => field ?? []; init; } = [];

    /// <summary>The group of fields settled together the field is in (the form's <c>suggest:together</c>), if any — so
    /// a host holding a field's answer back for a check holds back its group's too
    /// (<see cref="Recheck.Hidden"/>).</summary>
    [JsonPropertyName("together")] public string? Together { get; init; }

    /// <summary>How often an answer of this kind for this field has been right — the precision the replay expects of the
    /// next answers at the threshold the suggestion was held to (<see cref="ThresholdChoice.Promise"/> in the
    /// <see cref="LowlineEngine.Report"/>); <c>null</c> with no suggestion, for a value from elsewhere, for a judgement
    /// from outside the records until the score it is trusted from was chosen from the records
    /// (<see cref="FieldReport.Judgement"/>), and before the thresholds were chosen.</summary>
    [JsonPropertyName("promise")] public double? Promise { get; init; }

    /// <summary>Where <see cref="Promise"/> was measured, when the suggestion was held to a prior's thresholds
    /// (<see cref="LowlineEngine.RestorePrior"/>): the prior's source, to say beside the promise; <c>null</c> for the
    /// field's own.</summary>
    [JsonPropertyName("prior")] public string? Prior { get; init; }

    /// <summary>For a suggestion from <see cref="Layer.Judgement"/>: the score the judgement gave it, on the judgement's
    /// own scale. The draft keeps it (<c>score</c> in the field's account), so the engine can choose from the records the
    /// score from which the judgement is trusted; <c>null</c> for an answer of the records, which have no such scale.</summary>
    [JsonPropertyName("score")] public double? Score { get; init; }

    /// <summary>Whether the field takes several values. Such a field is settled as a set, which cannot be a check, so
    /// <see cref="Recheck.Draw(Proposal, double)"/> never draws it.</summary>
    [JsonPropertyName("several")] public bool Several { get; init; }
}

/// <summary>How often a decided field whose answer would be shown is drawn instead to be checked: its answer is held
/// back, and the value the person settles counts for the field's precision as a value settled with nothing in view,
/// weighted by one ÷ the rate. Without such draws, a field suggested well is settled mostly by taking the suggestion,
/// and the values its precision is counted on — those settled with nothing in view — run out. A field drawn is given to
/// <see cref="LowlineEngine.Record"/> among its checks, with the probability <see cref="Draw"/> answered.</summary>
/// <param name="Rate">The probability of a draw, fixed before it: above 0 and at most 1. One answer in twenty by
/// default.</param>
public sealed record Recheck(double Rate = 0.05)
{
    /// <summary>Whether to hold back the answer <paramref name="proposal"/> shows, given <paramref name="roll"/> — a
    /// number drawn uniformly from [0, 1) by the host, for this field of this record, before looking at the answer.
    /// Answers the probability the field was drawn with, or <c>null</c> when it is not drawn. Only a value the decider
    /// suggests is drawn: a class, a suggestion from elsewhere, a field shown nothing and a field that takes several values
    /// (a set cannot be a check) are left as they are.</summary>
    public double? Draw(Proposal proposal, double roll)
    {
        ArgumentNullException.ThrowIfNull(proposal);
        var checkable = proposal is { Several: false, Suggestion: { Origin: "decider", Fit: "exact" } };
        return checkable && Rate > 0 && Rate <= 1 && roll < Rate ? Rate : null;
    }

    /// <summary>The fields of <paramref name="round"/> whose suggestion is not to be shown for a check: each field in
    /// <paramref name="held"/>, and the other open fields of its group (<see cref="Proposal.Together"/>) — a person
    /// settling a field checked with nothing in view is not led by the value suggested for a field settled together
    /// with it. Only the held field is the check; the others are settled as values entered with nothing in view. In
    /// <paramref name="round"/>'s order.</summary>
    public static IReadOnlyList<string> Hidden(IReadOnlyList<Proposal> round, IReadOnlyCollection<string> held)
    {
        ArgumentNullException.ThrowIfNull(round);
        ArgumentNullException.ThrowIfNull(held);
        var drawn = round.Where(p => held.Contains(p.Field)).ToList();
        return round
            .Where(p => drawn.Any(h => h.Field == p.Field || (h.Together is not null && h.Together == p.Together)))
            .Select(p => p.Field)
            .ToList();
    }
}

/// <summary>How often a record already settled is drawn to be settled once more by another person, who is shown none of
/// what the first settler or the decider said: its decided fields are held back (the probability <see cref="Draw"/>
/// answered, as checks) and the values the second person settles tell how well each person settles, from the answers
/// alone. The record keeps its id and is settled again later, the draft naming the second person (<c>by</c>). Off by
/// default; which second person to ask, and when, is the host's.</summary>
/// <param name="Rate">The probability a settled record is drawn, fixed before the draw: above 0 and at most 1 to be on;
/// 0 is off.</param>
public sealed record Audit(double Rate = 0)
{
    /// <summary>Whether to draw the record just settled for audit, given <paramref name="roll"/> — a number drawn
    /// uniformly from [0, 1) by the host for this record. Answers the probability to hold its decided fields back with
    /// when it is drawn, or <c>null</c> when it is not.</summary>
    public double? Draw(double roll) => Rate > 0 && Rate <= 1 && roll < Rate ? Rate : null;
}

/// <summary>Whether the promise of the answer shown for a field (<see cref="Proposal.Promise"/>) was displayed beside it,
/// and the probability it was drawn to be displayed with — fixed before the draw: 1 for a host that always displays it, 0
/// for one that never does. The draft keeps it in the field's account as <c>promise_shown</c>, and the record carries it
/// for an answer shown (not for a check, whose answer was not displayed at all), so the records can tell how displaying
/// the promise changes what people settle. The engine refuses a draft whose outcome its probability rules out —
/// displayed at 0, not displayed at 1.</summary>
public sealed record PromiseShown(
    [property: JsonPropertyName("shown")] bool Shown,
    [property: JsonPropertyName("probability")] double Probability)
{
    /// <summary>A promise always displayed: drawn with 1.</summary>
    public static PromiseShown Always { get; } = new(true, 1);

    /// <summary>A promise never displayed: drawn with 0.</summary>
    public static PromiseShown Never { get; } = new(false, 0);
}

/// <summary>How often the promise of an answer shown is displayed beside it. Drawn at random for each answer, before it
/// is looked at, the records can tell how displaying the promise changes what people settle; the draw goes into the
/// draft's account of the field as <c>promise_shown</c>.</summary>
/// <param name="Rate">The probability the promise is displayed, fixed before the draw: in [0, 1].</param>
public sealed record PromiseDisplay(double Rate)
{
    /// <summary>Whether to display the promise of the answer <paramref name="proposal"/> shows, given
    /// <paramref name="roll"/> — a number drawn uniformly from [0, 1) by the host, for this field of this record, before
    /// looking at the answer. Answers what the draft reports, or <c>null</c> when there is no promise to display — no
    /// suggestion, one from something other than the decider, or no promise — or the rate is not in [0, 1].</summary>
    public PromiseShown? Draw(Proposal proposal, double roll)
    {
        ArgumentNullException.ThrowIfNull(proposal);
        var promised = proposal is { Promise: not null, Suggestion.Origin: "decider" };
        if (!promised || !(Rate >= 0 && Rate <= 1))
        {
            return null;
        }
        var shown = Rate > 0 && (Rate >= 1 || roll < Rate);
        return new PromiseShown(shown, Rate);
    }
}

/// <summary>A threshold chosen on a replay of the settled records, and what the replay saw at it: the share of answers
/// that matched (<see cref="Precision"/>), the share of lookups answered (<see cref="AnswerRate"/>), the answers and
/// lookups, and the precision to expect of the next answers (<see cref="Promise"/>, resting on
/// <see cref="PromiseAnswered"/> independent answers, and lowered by <see cref="Optimism"/> for the threshold having been
/// picked on the answers it is measured on).</summary>
public sealed record ThresholdChoice(
    [property: JsonPropertyName("threshold")] double Threshold,
    [property: JsonPropertyName("precision")] double Precision,
    [property: JsonPropertyName("answer_rate")] double AnswerRate,
    [property: JsonPropertyName("answered")] int Answered,
    [property: JsonPropertyName("lookups")] int Lookups,
    [property: JsonPropertyName("promise")] double Promise,
    [property: JsonPropertyName("promise_answered")] double PromiseAnswered,
    [property: JsonPropertyName("optimism")] double Optimism = 0);

/// <summary>How one decided field's replays went when its thresholds were chosen
/// (<see cref="LowlineEngine.Report"/>).</summary>
public sealed record FieldReport
{
    /// <summary>The decided field.</summary>
    [JsonPropertyName("field")] public required string Field { get; init; }

    /// <summary>How many settled records the thresholds were chosen on — the records the report speaks for. Records
    /// settled since are learned and answered from, but not in the replay until the thresholds are chosen again.
    /// </summary>
    [JsonPropertyName("chosenOn")] public int ChosenOn { get; init; }

    /// <summary>How many lookups the replay of values settled alongside made.</summary>
    [JsonPropertyName("lookups")] public int Lookups { get; init; }

    /// <summary>How many of those lookups found a candidate at any score: the most a threshold could answer.</summary>
    [JsonPropertyName("candidates")] public int Candidates { get; init; }

    /// <summary>How many independent answers those candidates are worth — what the minimum number of answers is judged
    /// on, so while <see cref="Closest"/> is <c>null</c> it says how far the records came toward it. The same as
    /// <see cref="Candidates"/> while every answer weighs the same; fewer with checks among them. 0 when no lookup found
    /// a candidate.</summary>
    [JsonPropertyName("effectiveAnswered")] public double EffectiveAnswered { get; init; }

    /// <summary>The threshold at which values settled alongside answer; <c>null</c> while none was right often enough.
    /// </summary>
    [JsonPropertyName("key")] public ThresholdChoice? Key { get; init; }

    /// <summary>When <see cref="Key"/> is <c>null</c>, the closest the replay came; <c>null</c> when too few were
    /// answered at any threshold to say.</summary>
    [JsonPropertyName("closest")] public ThresholdChoice? Closest { get; init; }

    /// <summary>The fields chosen to key it; <c>null</c> when every field it rests on does.</summary>
    [JsonPropertyName("keyFields")] public IReadOnlyList<string>? KeyFields { get; init; }

    /// <summary>For a field with values it must not miss, what the chosen keys do to them: keys that miss more than every
    /// field would are not chosen; answers released with nothing missed are counted here. <c>null</c> for any other
    /// field.</summary>
    [JsonPropertyName("catching")] public Catching? Catching { get; init; }

    /// <summary>For a free text field, the threshold for one, two, … characters typed (<c>null</c> where none was
    /// right often enough); <c>null</c> for any other field.</summary>
    [JsonPropertyName("typed")] public IReadOnlyList<ThresholdChoice?>? Typed { get; init; }

    /// <summary>For a field with a coarse level, the threshold at which its class is suggested.</summary>
    [JsonPropertyName("coarse")] public ThresholdChoice? Coarse { get; init; }

    /// <summary>For a field with a coarse level, the threshold at which its class is suggested from the similar records
    /// layer — set only where that layer is trusted for it.</summary>
    [JsonPropertyName("coarseSimilar")] public ThresholdChoice? CoarseSimilar { get; init; }

    /// <summary>The threshold at which the similar records layer answers, trusted or not.</summary>
    [JsonPropertyName("similar")] public ThresholdChoice? Similar { get; init; }

    /// <summary>Whether the similar records layer is offered for the field.</summary>
    [JsonPropertyName("similarOffered")] public bool SimilarOffered { get; init; }

    /// <summary>For a judgement from outside the records: the score from which it is trusted, chosen from the cases it
    /// answered and people settled; its <see cref="ThresholdChoice.Promise"/> is the precision to expect of the next
    /// answers at or above it. <c>null</c> while too few cases are settled for one to stand — the judgement is then
    /// trusted by its own measure, with no promise.</summary>
    [JsonPropertyName("judgement")] public ThresholdChoice? Judgement { get; init; }

    /// <summary>How many of the latest records each choice's <see cref="ThresholdChoice.Promise"/> is the precision
    /// over.</summary>
    [JsonPropertyName("promiseOver")] public int PromiseOver { get; init; }

    /// <summary>How many checks of the field are among the records.</summary>
    [JsonPropertyName("checks")] public int Checks { get; init; }

    /// <summary>How the field's precision was counted — with a tuning that counts every settled value until a field's
    /// checks gather (<c>"counting": {"settled-until-checked": {"checks": K}}</c>), which of the two its checks so far
    /// made it.</summary>
    [JsonPropertyName("counting")] public Counting Counting { get; init; }

    /// <summary>For a field answered from a prior (<see cref="LowlineEngine.RestorePrior"/>) while its own thresholds
    /// above do not stand: what the prior promises and where it was measured; <c>null</c> for a field answered from its
    /// own thresholds, or not at all.</summary>
    [JsonPropertyName("prior")] public PriorPromises? Prior { get; init; }
}

/// <summary>What a prior promises for the next answers, by the layer they come from, and where it was measured
/// (<see cref="FieldReport.Prior"/>). A layer it chose no threshold for promises nothing.</summary>
public sealed record PriorPromises
{
    /// <summary>What it was measured on, in the host's words.</summary>
    [JsonPropertyName("source")] public required string Source { get; init; }

    /// <summary>How many settled records it was measured on.</summary>
    [JsonPropertyName("records")] public int Records { get; init; }

    /// <summary>For values settled alongside.</summary>
    [JsonPropertyName("key")] public double? Key { get; init; }

    /// <summary>For a free text field, for one, two, … characters typed.</summary>
    [JsonPropertyName("typed")] public IReadOnlyList<double?>? Typed { get; init; }

    /// <summary>For the similar records layer, where it was offered.</summary>
    [JsonPropertyName("similar")] public double? Similar { get; init; }

    /// <summary>For a class the keys back.</summary>
    [JsonPropertyName("coarse")] public double? Coarse { get; init; }

    /// <summary>For a class the similar records back.</summary>
    [JsonPropertyName("coarseSimilar")] public double? CoarseSimilar { get; init; }
}

/// <summary>A saved record as the engine gives it back for the host to store: its id, when it was settled, and the
/// record itself as one line of JSON — what <see cref="LowlineEngine.Learn"/> reads back.</summary>
public sealed record SettledRecord(string Id, DateTimeOffset SettledAt, string Json);

/// <summary>One decided field's counts of what its answers came to (<see cref="LowlineEngine.Usage"/>), without content.
/// A check counts as one ÷ the probability it was drawn with in the precision; a fill and a reject say nothing about
/// whether the answer was right.</summary>
public sealed record AttributeUsage
{
    /// <summary>Decisions settled, or turned down with an answer in view.</summary>
    [JsonPropertyName("decisions")] public int Decisions { get; init; }

    /// <summary>Of them, answered (a trusted answer shown).</summary>
    [JsonPropertyName("answered")] public int Answered { get; init; }

    /// <summary>Answered and accepted as shown.</summary>
    [JsonPropertyName("accepted")] public int Accepted { get; init; }

    /// <summary>Answered and settled as another value.</summary>
    [JsonPropertyName("corrected")] public int Corrected { get; init; }

    /// <summary>Answered and turned down with no value settled.</summary>
    [JsonPropertyName("rejected")] public int Rejected { get; init; }

    /// <summary>Answered and settled by the application on its own.</summary>
    [JsonPropertyName("filled")] public int Filled { get; init; }

    /// <summary>Answered and checked by someone who did not see the answer.</summary>
    [JsonPropertyName("checked")] public int Checked { get; init; }

    /// <summary>Of the checks, those that agreed with the answer.</summary>
    [JsonPropertyName("checked_right")] public int CheckedRight { get; init; }

    /// <summary>Not answered, and entered by a person.</summary>
    [JsonPropertyName("entered")] public int Entered { get; init; }

    /// <summary>Answered, yet settled as entered with no answer in view — it should stay 0.</summary>
    [JsonPropertyName("entered_over_answer")] public int EnteredOverAnswer { get; init; }

    /// <summary>Kept a suggestion that was not the decider's, shown in place of an answer.</summary>
    [JsonPropertyName("accepted_other")] public int AcceptedOther { get; init; }

    /// <summary>Changed a suggestion that was not the decider's, shown in place of an answer.</summary>
    [JsonPropertyName("corrected_other")] public int CorrectedOther { get; init; }

    /// <summary>Answers made under a promise.</summary>
    [JsonPropertyName("promised")] public int Promised { get; init; }

    /// <summary>The sum of those promises.</summary>
    [JsonPropertyName("promise_sum")] public double PromiseSum { get; init; }

    /// <summary>The weighted count of answers that were right.</summary>
    [JsonPropertyName("right_weight")] public double RightWeight { get; init; }

    /// <summary>The weighted count of answers whose rightness is known.</summary>
    [JsonPropertyName("judged_weight")] public double JudgedWeight { get; init; }

    /// <summary>Of the answers made under a promise, those whose promise was measured on records kept elsewhere — a
    /// prior's (<see cref="Proposal.Prior"/>): what was measured on this store's own records is the whole less
    /// these.</summary>
    [JsonPropertyName("carried_promised")] public int CarriedPromised { get; init; }

    /// <summary>The sum of those promises.</summary>
    [JsonPropertyName("carried_promise_sum")] public double CarriedPromiseSum { get; init; }

    /// <summary>The weighted count of those answers that were right.</summary>
    [JsonPropertyName("carried_right_weight")] public double CarriedRightWeight { get; init; }

    /// <summary>The weighted count of those answers whose rightness is known.</summary>
    [JsonPropertyName("carried_judged_weight")] public double CarriedJudgedWeight { get; init; }

    /// <summary>Decisions whose first settlement was a check — the answer held back, never shown: counted once each,
    /// without weight.</summary>
    [JsonPropertyName("first_checks")] public int FirstChecks { get; init; }

    /// <summary>Of those, the ones that agreed with the answer held back.</summary>
    [JsonPropertyName("first_checks_right")] public int FirstChecksRight { get; init; }

    /// <summary>First checks whose record does not say what answer was held back — it should stay 0: a check that
    /// cannot be compared with its answer measures nothing.</summary>
    [JsonPropertyName("first_checks_without_answer")] public int FirstChecksWithoutAnswer { get; init; }

    /// <summary>Checks made later on a decision already settled (an audit) — counted here and in <see cref="Checked"/>,
    /// not as decisions.</summary>
    [JsonPropertyName("audits")] public int Audits { get; init; }

    /// <summary>Accepts and corrections by whether the promise was displayed beside the answer, for each probability it
    /// was drawn to be displayed with.</summary>
    [JsonPropertyName("promise_display")] public IReadOnlyList<PromiseDisplayUsage> PromiseDisplay
    {
        get => field ?? [];
        init;
    } = [];

    /// <summary>The share of decisions answered; <c>null</c> with no decisions.</summary>
    [JsonIgnore] public double? AnswerRate => Decisions > 0 ? (double)Answered / Decisions : null;

    /// <summary>The precision the answers realized, among those whose rightness is known; <c>null</c> when none is.</summary>
    [JsonIgnore] public double? Realized => JudgedWeight > 0 ? RightWeight / JudgedWeight : null;

    /// <summary>The mean promise of the answers made under one; <c>null</c> when none was.</summary>
    [JsonIgnore] public double? Promise => Promised > 0 ? PromiseSum / Promised : null;

    /// <summary>The mean promise of the answers made under one measured elsewhere; <c>null</c> when none was.</summary>
    [JsonIgnore] public double? CarriedPromise => CarriedPromised > 0 ? CarriedPromiseSum / CarriedPromised : null;

    /// <summary>The precision the answers made under a promise measured elsewhere realized, among those whose rightness
    /// is known; <c>null</c> when none is.</summary>
    [JsonIgnore] public double? CarriedRealized => CarriedJudgedWeight > 0 ? CarriedRightWeight / CarriedJudgedWeight : null;
}

/// <summary>Accepts and corrections of the answers whose promise was drawn to be displayed with one probability
/// (<see cref="PromiseShown"/>), by whether it was.</summary>
public sealed record PromiseDisplayUsage
{
    /// <summary>The probability the promise was drawn to be displayed with.</summary>
    [JsonPropertyName("probability")] public double Probability { get; init; }

    /// <summary>Accepted with the promise displayed.</summary>
    [JsonPropertyName("shown_accepted")] public int ShownAccepted { get; init; }

    /// <summary>Corrected with the promise displayed.</summary>
    [JsonPropertyName("shown_corrected")] public int ShownCorrected { get; init; }

    /// <summary>Accepted with the promise not displayed.</summary>
    [JsonPropertyName("hidden_accepted")] public int HiddenAccepted { get; init; }

    /// <summary>Corrected with the promise not displayed.</summary>
    [JsonPropertyName("hidden_corrected")] public int HiddenCorrected { get; init; }
}

/// <summary>Experimental. A decided field whose suggestions stopped keeping their promise
/// (<see cref="LowlineEngine.UnkeptPromises"/>): of its last <see cref="Judged"/> suggestions whose rightness came back,
/// only <see cref="Right"/> were right.</summary>
public sealed record UnkeptPromise
{
    /// <summary>The field's name.</summary>
    [JsonPropertyName("field")] public required string Field { get; init; }

    /// <summary>How many of the judged suggestions were right.</summary>
    [JsonPropertyName("right")] public int Right { get; init; }

    /// <summary>How many suggestions were judged — the field's last ones.</summary>
    [JsonPropertyName("judged")] public int Judged { get; init; }

    /// <summary>The precision the field's thresholds are chosen to meet.</summary>
    [JsonPropertyName("targetPrecision")] public double TargetPrecision { get; init; }
}

/// <summary>Experimental. How the last suggestions for the records settled as one value of a decided field came back
/// (<see cref="LowlineEngine.RealizedValues"/>).</summary>
public sealed record RealizedValue
{
    /// <summary>The field's name.</summary>
    [JsonPropertyName("field")] public required string Field { get; init; }

    /// <summary>The value settled, by today's codes.</summary>
    [JsonPropertyName("value")] public required string Value { get; init; }

    /// <summary>How many of the judged suggestions were right.</summary>
    [JsonPropertyName("right")] public int Right { get; init; }

    /// <summary>How many suggestions were judged: the last thirty, or as many as there were.</summary>
    [JsonPropertyName("judged")] public int Judged { get; init; }

    /// <summary>How many more of its records keep a suggestion nothing says was right or wrong.</summary>
    [JsonPropertyName("unjudged")] public int Unjudged { get; init; }

    /// <summary>The suggestion most often given in its place among the judged; <c>null</c> when none was wrong. For a
    /// field with a coarse level it may be a class.</summary>
    [JsonPropertyName("givenInstead")] public string? GivenInstead { get; init; }

    /// <summary>How many of the field's records were settled before the first settled as this value.</summary>
    [JsonPropertyName("before")] public int Before { get; init; }

    /// <summary>How many were settled from that first one on, itself among them.</summary>
    [JsonPropertyName("since")] public int Since { get; init; }
}

/// <summary>For a field with values it must not miss, what its chosen keys do to them in the replay
/// (<see cref="FieldReport.Catching"/>).</summary>
/// <param name="Missed">The answers given where one of those values was settled.</param>
/// <param name="MissedByAllFields">The same with every field it rests on as its keys.</param>
/// <param name="Released">The answers given to records that would have been held back with every such field as a
/// key.</param>
public sealed record Catching(
    [property: JsonPropertyName("missed")] double Missed,
    [property: JsonPropertyName("missed_by_all_fields")] double MissedByAllFields,
    [property: JsonPropertyName("released")] double Released);

/// <summary>A value settled records hold for a choice field that is not among its choices
/// (<see cref="LowlineEngine.UnlistedValues"/>).</summary>
public sealed record UnlistedValue
{
    /// <summary>The field's name.</summary>
    [JsonPropertyName("field")] public required string Field { get; init; }

    /// <summary>The value, by today's codes.</summary>
    [JsonPropertyName("value")] public required string Value { get; init; }

    /// <summary>How many records hold it.</summary>
    [JsonPropertyName("records")] public int Records { get; init; }
}

/// <summary>What a host may send on about how its answers went (<see cref="LowlineEngine.Aggregate"/>): the usage
/// counts of its settled records, cut by the ISO week each decision was first settled in and the form version it was
/// settled on. No value, text, settler or record id is in it; the engine sends it nowhere — whether to share it is the
/// host's.</summary>
public sealed record LowlineAggregate
{
    /// <summary>The decisions the records hold — records with distinct ids; a record settled again later is the same
    /// decision.</summary>
    [JsonPropertyName("decisions")] public int Decisions { get; init; }

    /// <summary>The cuts, by week and then by when their form version was first used, oldest first.</summary>
    [JsonPropertyName("cuts")] public IReadOnlyList<AggregateCut> Cuts { get => field ?? []; init; } = [];
}

/// <summary>How the suggestions of one form went, ready to hand to someone outside the host
/// (<see cref="LowlineSharing"/>, <see cref="LowlineEngine.Share"/>): the usage counts of every ISO week that is over. It
/// holds no value, text, settler or record id and — unlike <see cref="LowlineAggregate"/> — no name: fields and form
/// versions are numbers. It is whole and takes the place of the one before it from the same <see cref="Source"/>; the
/// numbers are given anew each time, so two are not to be added up or joined by number.</summary>
public sealed record LowlineSharedCounts
{
    /// <summary>The shape it is written in: <c>lowline-counts/1</c>.</summary>
    [JsonPropertyName("format")] public string Format { get; init; } = "";

    /// <summary>What the host calls these records to whoever receives the counts.</summary>
    [JsonPropertyName("source")] public string Source { get; init; } = "";

    /// <summary>The version of the engine.</summary>
    [JsonPropertyName("engine")] public string Engine { get; init; } = "";

    /// <summary>The version of the decider, Gil.</summary>
    [JsonPropertyName("gil")] public string Gil { get; init; } = "";

    /// <summary>The precision the suggestions are held to: what <see cref="Unkept"/> measures a field against, so that a
    /// week nothing was said in can be read.</summary>
    [JsonPropertyName("target_precision")] public double TargetPrecision { get; init; }

    /// <summary>The decisions the cuts hold: records with distinct ids first settled in a week that is over.</summary>
    [JsonPropertyName("decisions")] public int Decisions { get; init; }

    /// <summary>The cuts, by week and then by when their form version was first used, oldest first.</summary>
    [JsonPropertyName("cuts")] public IReadOnlyList<SharedCut> Cuts { get => field ?? []; init; } = [];

    /// <summary>The numbers of the fields in the cuts whose suggestions can be a class of values (<c>coarse</c> in the form's
    /// definition), in order.</summary>
    [JsonPropertyName("coarse")] public IReadOnlyList<int> Coarse { get => field ?? []; init; } = [];

    /// <summary>Experimental. The weeks by whose end a field's suggestions had stopped keeping their promise
    /// (<see cref="LowlineEngine.UnkeptPromises"/>), oldest first. Only weeks something was settled in are looked at:
    /// such a week that is not here is one nothing was said in.</summary>
    [JsonPropertyName("unkept")] public IReadOnlyList<SharedUnkept> Unkept { get => field ?? []; init; } = [];
}

/// <summary>Experimental. A field whose suggestions had stopped keeping their promise by the end of a week, as the records
/// settled until then say, without its name.</summary>
public sealed record SharedUnkept
{
    /// <summary>The ISO 8601 week, UTC, such as <c>2026-W47</c>.</summary>
    [JsonPropertyName("week")] public string Week { get; init; } = "";

    /// <summary>The field's number, as in <see cref="SharedCut.Usage"/>.</summary>
    [JsonPropertyName("field")] public int Field { get; init; }

    /// <summary>How many of the last <see cref="Judged"/> suggestions were right.</summary>
    [JsonPropertyName("right")] public int Right { get; init; }

    /// <summary>The suggestions judged: the last whose rightness came back.</summary>
    [JsonPropertyName("judged")] public int Judged { get; init; }
}

/// <summary>The decisions first settled in one week on one form version (<see cref="AggregateCut"/>), without
/// names.</summary>
public sealed record SharedCut
{
    /// <summary>The ISO 8601 week, UTC, such as <c>2026-W47</c>.</summary>
    [JsonPropertyName("week")] public string Week { get; init; } = "";

    /// <summary>The form version's number, from 1 in the order they were first used; <c>null</c> for records that do not
    /// say one.</summary>
    [JsonPropertyName("form_version")] public int? FormVersion { get; init; }

    /// <summary>The usage counts by the decided field's number, from 1 in the order the cuts name them.</summary>
    [JsonPropertyName("usage")] public IReadOnlyDictionary<int, AttributeUsage> Usage
    {
        get => field ?? new Dictionary<int, AttributeUsage>();
        init;
    } = new Dictionary<int, AttributeUsage>();
}

/// <summary>The decisions first settled in one week on one form version, and what their answers came to.</summary>
public sealed record AggregateCut
{
    /// <summary>The ISO 8601 week the decisions were first settled in, UTC, such as <c>2026-W47</c>.</summary>
    [JsonPropertyName("week")] public string Week { get; init; } = "";

    /// <summary>The form version the decisions were first settled on; <c>null</c> for records that do not say.</summary>
    [JsonPropertyName("form_version")] public string? FormVersion { get; init; }

    /// <summary>The usage counts of the cut's decisions, by decided field — a later audit counted with the decision it
    /// audits.</summary>
    [JsonPropertyName("usage")] public IReadOnlyDictionary<string, AttributeUsage> Usage
    {
        get => field ?? new Dictionary<string, AttributeUsage>();
        init;
    } = new Dictionary<string, AttributeUsage>();
}

/// <summary>What the host vouches for about a record, in place of what the form being measured says of itself: who
/// settled it (<see cref="Settler"/>, an opaque id the host gives — one person, one id; not a name), the
/// <see cref="Batch"/> it was settled in, and the fields the host drew for a check, each with the probability it was
/// drawn with (<see cref="Held"/>). Given to <see cref="LowlineEngine.Settle"/>, it replaces the draft's own
/// settler, batch and checks — even where it names none, so a draft's word on them is never kept.</summary>
public sealed record Attestation
{
    /// <summary>Who settled the record.</summary>
    [JsonPropertyName("by")] public string? Settler { get; init; }

    /// <summary>The batch the record was settled in.</summary>
    [JsonPropertyName("batch")] public string? Batch { get; init; }

    /// <summary>The fields drawn for a check with the probability each was drawn with — above 0 and at most 1.</summary>
    [JsonPropertyName("held")] public IReadOnlyDictionary<string, double>? Held { get; init; }
}

/// <summary>What the engine refused about one field (<see cref="LowlineRefusedException"/>).</summary>
public sealed record Refusal
{
    /// <summary>The record it was given for; <c>null</c> for an <see cref="Attestation"/>, which names none.</summary>
    [JsonPropertyName("record")] public string? Record { get; init; }

    /// <summary>The field, by its name in the form — or the name given, when the form has no such field.</summary>
    [JsonPropertyName("field")] public required string Field { get; init; }

    /// <summary>What was wrong.</summary>
    [JsonPropertyName("reason")] public required RefusalReason Reason { get; init; }

    /// <summary>What was given, when it says more than the reason: the value that is none of the choices
    /// (<see cref="RefusalReason.NotAChoice"/>), or the number that is no probability
    /// (<see cref="RefusalReason.CheckProbability"/>).</summary>
    [JsonPropertyName("value")] public string? Value { get; init; }
}

/// <summary>What was wrong with what the engine was given about a field (<see cref="Refusal"/>). The first four are about
/// a value, which a person may have given — the first also about a suggestion the draft says was shown; the rest are about how the host says the field was settled. A later version may
/// add one.</summary>
[JsonConverter(typeof(JsonStringEnumConverter<RefusalReason>))]
public enum RefusalReason
{
    /// <summary>The form has no such field.</summary>
    [JsonStringEnumMemberName("notOnForm")] NotOnForm,

    /// <summary>Several values for a field that takes one.</summary>
    [JsonStringEnumMemberName("takesOne")] TakesOne,

    /// <summary>A text for a decided field that takes several values.</summary>
    [JsonStringEnumMemberName("takesSeveral")] TakesSeveral,

    /// <summary>A value that is none of the field's choices.</summary>
    [JsonStringEnumMemberName("notAChoice")] NotAChoice,

    /// <summary>A settlement or a check of a field the form does not decide.</summary>
    [JsonStringEnumMemberName("notDecided")] NotDecided,

    /// <summary>A check said among the settlements, without the probability it was drawn with.</summary>
    [JsonStringEnumMemberName("checkWithoutProbability")] CheckWithoutProbability,

    /// <summary>A check drawn with a number that is not a probability above 0 and at most 1.</summary>
    [JsonStringEnumMemberName("checkProbability")] CheckProbability,

    /// <summary>The field is said to be both settled and checked.</summary>
    [JsonStringEnumMemberName("settledAndChecked")] SettledAndChecked,
}

/// <summary>Why <see cref="LowlineEngine.RestorePrior"/> did not put a prior back — nothing changed. A host shows the
/// person which it was in its own words: <see cref="Kind"/> says it, the other members name what to show beside
/// it.</summary>
public sealed record PriorRefusal
{
    /// <summary>Which refusal it is.</summary>
    [JsonPropertyName("kind")] public required PriorRefusalKind Kind { get; init; }

    /// <summary>The field the prior was for.</summary>
    [JsonPropertyName("field")] public required string Field { get; init; }

    /// <summary>For <see cref="PriorRefusalKind.Scale"/>: the score scale it was measured on (0: not recorded).</summary>
    [JsonPropertyName("measured")] public uint? Measured { get; init; }

    /// <summary>For <see cref="PriorRefusalKind.Scale"/>: the score scale this engine scores on.</summary>
    [JsonPropertyName("current")] public uint? Current { get; init; }

    /// <summary>For <see cref="PriorRefusalKind.DoesNotFit"/>: what the form could not take, in the engine's words.</summary>
    [JsonPropertyName("why")] public string? Why { get; init; }
}

/// <summary>Which of the reasons a prior was not put back (<see cref="PriorRefusal"/>).</summary>
[JsonConverter(typeof(JsonStringEnumConverter<PriorRefusalKind>))]
public enum PriorRefusalKind
{
    /// <summary>Measured on another score scale than this engine's decider scores on: its thresholds would be read on
    /// scores that mean something else. A sample measured again with this engine's decider is put back.</summary>
    [JsonStringEnumMemberName("scale")] Scale,

    /// <summary>For a field the form does not decide — one it does not have, or one a person fills in.</summary>
    [JsonStringEnumMemberName("notDecided")] NotDecided,

    /// <summary>For a field the form decides, but keyed on fields the form does not have.</summary>
    [JsonStringEnumMemberName("doesNotFit")] DoesNotFit,
}

/// <summary>Why an engine's thresholds should be chosen again.</summary>
public sealed record Staleness(string Reason, JsonElement? Detail = null);

/// <summary>The wire shapes of what the engine returns — proposals, the report, usage — and of what it reads
/// (<see cref="Draft"/>, <see cref="Attestation"/>, values), source-generated, for a host that carries them over HTTP or any other
/// transport: the web client (<c>@iyulab/lowline-form</c>) reads exactly these. A host serializes with
/// <c>LowlineJson.Default</c> rather than writing the shape again.</summary>
[JsonSourceGenerationOptions(DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull)]
[JsonSerializable(typeof(List<Proposal>))]
[JsonSerializable(typeof(Refusal))]
[JsonSerializable(typeof(List<FillField>))]
[JsonSerializable(typeof(List<JudgedValue>))]
[JsonSerializable(typeof(List<string>))]
[JsonSerializable(typeof(Proposal))]
[JsonSerializable(typeof(IReadOnlyList<Proposal>))]
[JsonSerializable(typeof(Dictionary<string, FieldValue>))]
[JsonSerializable(typeof(Dictionary<string, IReadOnlyList<string>>))]
[JsonSerializable(typeof(Dictionary<string, SettlementKind>))]
[JsonSerializable(typeof(Dictionary<string, double>))]
[JsonSerializable(typeof(List<FieldReport>))]
[JsonSerializable(typeof(Dictionary<string, AttributeUsage>))]
[JsonSerializable(typeof(LowlineAggregate))]
[JsonSerializable(typeof(LowlineSharedCounts))]
[JsonSerializable(typeof(UnkeptPromise[]))]
[JsonSerializable(typeof(RealizedValue[]))]
[JsonSerializable(typeof(UnlistedValue[]))]
[JsonSerializable(typeof(JsonElement))]
[JsonSerializable(typeof(Attestation))]
[JsonSerializable(typeof(Draft))]
[JsonSerializable(typeof(PromiseShown))]
[JsonSerializable(typeof(PriorRefusal))]
public sealed partial class LowlineJson : JsonSerializerContext;
