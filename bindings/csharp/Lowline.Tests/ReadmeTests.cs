using System.Runtime.CompilerServices;
using System.Text.Json;
using System.Text.Json.Nodes;
using AwesomeAssertions;
using Lowline.Sqlite;

namespace Lowline.Tests;

#pragma warning disable xUnit1051 // The README's code passes no cancellation token, and is held here as it is written.

/// <summary>The code in the package's README, built and run as it is written there: each test holds a block of it
/// between two markers, and the last test compares them with the README.</summary>
public sealed class ReadmeTests : IDisposable
{
    private readonly string _file = Path.Combine(Path.GetTempPath(), $"lowline-readme-{Guid.NewGuid():N}.db");

    [Fact]
    public async Task First_steps_go_from_the_first_record_to_a_suggestion_taken()
    {
        var connection = $"Data Source={_file};Pooling=False";
        // <readme>
        using var forms = new LowlineForms(new SqliteLowlineStore(connection));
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
        var draft = new JsonObject
        {
            ["fields"] = new JsonObject
            {
                ["owner"] = new JsonObject
                {
                    ["shown"] = new JsonObject { ["value"] = owner.Suggestion!.Value },
                    ["layer"] = JsonSerializer.SerializeToNode(owner.Layer),
                    ["promise"] = owner.Promise,
                },
            },
        };
        values["owner"] = owner.Suggestion.Value;
        await forms.SettleAsync(scope, "r-20", values, draft.ToJsonString());
        // </readme>

        owner.Suggestion.Value.Should().Be("kim");
        var usage = (await forms.AggregateAsync(scope)).Cuts.Single().Usage["owner"];
        usage.Accepted.Should().Be(1, "the draft says the suggestion was in view");
        usage.Decisions.Should().Be(21);
    }

    [Fact]
    public void A_trial_on_records_already_kept_reports_how_the_engine_would_have_done()
    {
        const string definition = """
            { "name": "intake", "form": { "fields": [
              { "name": "customer", "kind": "text" },
              { "name": "owner", "kind": "choice", "choices": ["kim", "lee"] }
            ] } }
            """;
        var history = Enumerable.Range(0, 20).Select(i => (
            Id: $"r-{i}",
            Values: (IReadOnlyDictionary<string, FieldValue>)new Dictionary<string, FieldValue>
            {
                ["customer"] = i % 2 == 0 ? "acme" : "beta",
                ["owner"] = i % 2 == 0 ? "kim" : "lee",
            },
            SavedAt: EngineTests.Start.AddMinutes(i)));
        // <readme>
        // The records you already have, oldest first: how would the engine have done on them?
        using var engine = LowlineEngine.Create(definition);     // the definition with its "name" beside "form"
        var lines = history.Select(h => engine.Record(h.Id, h.Values, new Dictionary<string, SettlementKind>(), h.SavedAt).Json).ToList();
        engine.Restore(engine.Choose(lines));                    // Choose gives the thresholds back; Report reads the ones put in
        foreach (var field in engine.Report!)
        {
            Console.WriteLine($"{field.Field}: {field.Lookups} asked, {field.Key?.Answered ?? 0} answered, right {field.Key?.Precision:P0}");
        }
        // </readme>

        engine.Report.Should().ContainSingle().Which.Key!.Precision.Should().Be(1);
    }

    [Fact]
    public void The_readme_holds_the_code_these_tests_run()
    {
        var source = Lines(Path.Combine(Here(), "ReadmeTests.cs"));
        var readme = string.Join('\n', Lines(Path.Combine(Here(), "..", "README.md")));
        var starts = Enumerable.Range(0, source.Length).Where(i => source[i] == "        // <readme>").ToList();
        starts.Should().HaveCount(2);
        foreach (var start in starts)
        {
            var block = source.Skip(start + 1).TakeWhile(l => l != "        // </readme>")
                .Select(l => l.Length == 0 ? l : l[8..]);
            var code = string.Join('\n', block)
                .Replace("SqliteLowlineStore(connection)", "SqliteLowlineStore(\"Data Source=lowline.db\")", StringComparison.Ordinal);
            readme.Should().Contain(code);
        }
    }

    public void Dispose() => File.Delete(_file);

    private static string[] Lines(string file) => File.ReadAllText(file).ReplaceLineEndings("\n").Split('\n');

    private static string Here([CallerFilePath] string file = "") => Path.GetDirectoryName(file)!;
}
