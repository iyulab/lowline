using System.Text.Json;
using System.Text.Json.Nodes;
using AwesomeAssertions;

namespace Lowline.Tests;

/// <summary>What a draft built as a type makes the engine write into the record.</summary>
public sealed class DraftTests
{
    private static readonly Proposal Kim = new()
    {
        Field = "owner", Suggestion = new Suggestion("kim"), Layer = Layer.Key, Promise = 0.9, Prior = "a sample",
    };

    private static JsonNode Settled(Draft? draft, string? owner)
    {
        using var engine = LowlineEngine.Create(EngineTests.Intake);
        return JsonNode.Parse(engine.Settle("r", Saved(owner), draft, SettledBy.Person, EngineTests.Start).Json)!;
    }

    private static Dictionary<string, FieldValue> Saved(string? owner)
    {
        var saved = new Dictionary<string, FieldValue> { ["customer"] = "Acme" };
        if (owner is not null)
        {
            saved["owner"] = owner;
        }

        return saved;
    }

    private static string? Kind(JsonNode record) => (string?)record["settlements"]?["owner"];

    [Fact]
    public void A_suggestion_shown_is_taken_changed_or_turned_down()
    {
        var shown = new Draft();
        shown.Show(Kim).Should().BeTrue();

        var taken = Settled(shown, "kim");
        Kind(taken).Should().Be("Accept");
        ((string?)taken["suggested"]!["owner"]).Should().Be("kim");
        ((string?)taken["sources"]!["owner"]).Should().Be("KeyMemory");
        ((double?)taken["promises"]!["owner"]).Should().Be(0.9);
        taken["promises_carried"]!.AsArray().Select(f => (string?)f).Should().Equal("owner");

        Kind(Settled(shown, "lee")).Should().Be("Correct");
        Kind(Settled(shown, null)).Should().BeNull("leaving a field empty does not turn its suggestion down");
        shown.Decline("owner").Should().BeTrue();
        Kind(Settled(shown, null)).Should().Be("Reject");
        Kind(Settled(new Draft(), "kim")).Should().Be("Enter");
    }

    [Fact]
    public void A_suggestion_turned_down_stays_so_until_another_is_shown()
    {
        var draft = new Draft();
        draft.Decline("owner").Should().BeFalse("nothing was shown");
        draft.Show(Kim);
        draft.Decline("owner");
        draft.Show(Kim);
        Kind(Settled(draft, null)).Should().Be("Reject");
        draft.Show(Kim with { Suggestion = new Suggestion("lee"), Layer = null, Promise = null });
        Kind(Settled(draft, null)).Should().BeNull();
        var record = Settled(draft, "lee");
        record["sources"]?["owner"].Should().BeNull("the layer was the earlier suggestion's");
        record["promises"]?["owner"].Should().BeNull();
    }

    [Fact]
    public void An_answer_held_back_is_a_check_that_says_what_was_not_shown()
    {
        var draft = new Draft();
        draft.Show(Kim);
        draft.Hold(Kim, 0.05).Should().BeTrue();
        var record = Settled(draft, "lee");
        Kind(record).Should().Be("Check");
        ((double?)record["probabilities"]!["owner"]).Should().Be(0.05);
        ((string?)record["suggested"]!["owner"]).Should().Be("kim");
        ((double?)record["promises"]!["owner"]).Should().Be(0.9);

        draft.Show(Kim);
        Kind(Settled(draft, "kim")).Should().Be("Accept", "a suggestion shown ends the check");

        var never = () => draft.Hold("owner", 0);
        never.Should().Throw<ArgumentOutOfRangeException>();
        var nothing = new Proposal { Field = "owner", Abstain = Abstain.Unsure };
        (draft.Show(nothing), draft.Hold(nothing, 0.05)).Should().Be((false, false));
        Kind(Settled(draft, "kim")).Should().Be("Accept", "a proposal of nothing changes nothing");
    }

    [Fact]
    public void A_record_opened_again_and_saved_unchanged_is_restored()
    {
        Kind(Settled(new Draft(Saved("kim")), "kim")).Should().Be("Restore");
        Kind(Settled(new Draft(Saved("kim")), "lee")).Should().Be("Enter");
        Kind(Settled(new Draft(Saved("kim")), null)).Should().Be("Revert");
        Kind(Settled(new Draft(Saved("")), null)).Should().BeNull("a field opened empty and left empty was not emptied");
        Kind(Settled(Draft.Parse("""{ "opened": { "owner": "" } }"""), null)).Should().BeNull("nor when a page sent it so");
    }

    [Fact]
    public void The_times_order_settler_batch_and_promise_shown_are_on_the_record()
    {
        var draft = new Draft { Settler = "person-7", Batch = "import-3" };
        draft.ShowPromise("owner", PromiseShown.Always).Should().BeFalse("nothing was shown");
        draft.OpenAt(1000);
        draft.Reach("customer", 1500);
        draft.Show(Kim);
        draft.ShowPromise("owner", new PromiseShown(true, 0)).Should().BeFalse("its probability rules it out");
        draft.ShowPromise("owner", new PromiseShown(false, 0.25)).Should().BeTrue();
        draft.Reach("owner", 2001);
        draft.Reach("owner", 3000);
        draft.Arrived("owner");
        draft.Arrived("customer");
        draft.Arrived("owner");
        draft.SaveAt(4000);

        var record = Settled(draft, "kim");
        ((long?)record["open_ms"]).Should().Be(3000);
        ((long?)record["settle_ms"]!["owner"]).Should().Be(1999);
        record["arrival"]!.AsArray().Select(f => (string?)f).Should().Equal("customer", "owner");
        ((string?)record["settled_by"]!["owner"]).Should().Be("person-7");
        ((string?)record["batch"]).Should().Be("import-3");
        ((bool?)record["promise_shown"]!["owner"]!["shown"]).Should().BeFalse();
        ((double?)record["promise_shown"]!["owner"]!["probability"]).Should().Be(0.25);
    }

    [Fact]
    public void A_suggestion_for_a_field_the_form_does_not_have_is_refused_and_nothing_is_learned()
    {
        using var engine = LowlineEngine.Create(EngineTests.Intake);
        var shown = new Draft();
        shown.Show(Kim with { Field = "ownr" });
        var held = new Draft();
        held.Hold("ownr", 0.05);
        foreach (var draft in new[] { shown, held })
        {
            var settle = () => engine.Settle("r", Saved("kim"), draft, SettledBy.Person, EngineTests.Start);
            var refusal = settle.Should().Throw<LowlineRefusedException>()
                .WithMessage("record 'r' names 'ownr', which the form does not have").Which.Refusal;
            (refusal.Field, refusal.Reason).Should().Be(("ownr", RefusalReason.NotOnForm));
            var record = () => engine.Record("r", Saved("kim"), null, EngineTests.Start, draft: draft);
            record.Should().Throw<LowlineRefusedException>();
        }

        engine.Settled.Should().Be(0);
    }

    [Fact]
    public void A_draft_a_page_sent_is_read_with_the_parts_this_version_does_not_know()
    {
        const string sent = """
            { "opened": {}, "fields": { "customer": { "at": 5 }, "owner": { "shown": { "value": "kim" }, "declined": false, "later": 1 } },
              "arrival": ["customer", "owner"], "newer": { "x": 1 } }
            """;
        Kind(Settled(Draft.Parse(sent), "kim")).Should().Be("Accept");

        var bound = JsonSerializer.Deserialize<Dictionary<string, Draft?>>($$"""{ "a": {{sent}}, "b": null }""")!;
        bound["b"].Should().BeNull();
        Kind(Settled(bound["a"], "kim")).Should().Be("Accept");
        JsonNode.DeepEquals(JsonNode.Parse(JsonSerializer.Serialize(bound["a"])), JsonNode.Parse(sent)).Should().BeTrue();

        foreach (var unread in new[] { "[]", "null", "\"x\"", "{", "" })
        {
            var parse = () => Draft.Parse(unread);
            parse.Should().Throw<ArgumentException>().WithMessage("draft does not read*");
        }

        var misshapen = () => Settled(Draft.Parse("""{ "opened": 3 }"""), "kim");
        misshapen.Should().Throw<ArgumentException>().WithMessage("*draft does not read*");
    }
}
