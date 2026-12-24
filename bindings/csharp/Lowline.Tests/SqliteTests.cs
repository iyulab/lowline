using AwesomeAssertions;
using Lowline.Sqlite;

namespace Lowline.Tests;

/// <summary>The SQLite store keeps what the in-memory one keeps, across connections: records by scope in settlement
/// order, a record saved again keeping each line it was settled with, the tuning, and forgetting by date or id.</summary>
public sealed class SqliteTests : IDisposable
{
    private readonly string _file = Path.Combine(Path.GetTempPath(), $"lowline-{Guid.NewGuid():N}.db");

    private string Connection => $"Data Source={_file};Pooling=False";

    private static CancellationToken Ct => TestContext.Current.CancellationToken;

    private static readonly LowlineScope Seoul = new("intake", "seoul");
    private static readonly LowlineScope Busan = new("intake", "busan");

    private static SettledRecord At(string id, int minute) =>
        new(id, EngineTests.Start.AddMinutes(minute), $$"""{"id":"{{id}}","settled_at":{{minute}}}""");

    [Fact]
    public async Task Records_and_tuning_are_kept_by_scope()
    {
        var store = new SqliteLowlineStore(Connection);
        await store.AddRecordAsync(Seoul, At("b", 2), Ct);
        await store.AddRecordAsync(Seoul, At("a", 1), Ct);
        await store.AddRecordAsync(Busan, At("c", 3), Ct);
        await store.AddRecordAsync(Seoul, At("b", 4), Ct);

        var again = new SqliteLowlineStore(Connection);
        (await again.ReadRecordsAsync(Seoul, Ct)).Should().Equal(At("a", 1), At("b", 2), At("b", 4));
        (await again.ReadRecordsAsync(Busan, Ct)).Should().Equal(At("c", 3));

        (await again.ReadTuningAsync(Seoul, Ct)).Should().BeNull();
        await again.WriteTuningAsync(Seoul, "{\"settled\":1}", Ct);
        await again.WriteTuningAsync(Seoul, "{\"settled\":2}", Ct);
        (await store.ReadTuningAsync(Seoul, Ct)).Should().Be("{\"settled\":2}");
        (await store.ReadTuningAsync(Busan, Ct)).Should().BeNull();
    }

    [Fact]
    public async Task Records_are_forgotten_by_date_and_by_id()
    {
        var store = new SqliteLowlineStore(Connection);
        foreach (var (id, minute) in new[] { ("a", 1), ("b", 2), ("c", 3) })
        {
            await store.AddRecordAsync(Seoul, At(id, minute), Ct);
        }

        (await store.ForgetBeforeAsync(Seoul, EngineTests.Start.AddMinutes(2), Ct)).Should().Equal("a");
        (await store.ForgetAsync(Seoul, "c", Ct)).Should().BeTrue();
        (await store.ForgetAsync(Seoul, "c", Ct)).Should().BeFalse();
        (await store.ReadRecordsAsync(Seoul, Ct)).Should().Equal(At("b", 2));
    }

    [Fact]
    public async Task A_record_settled_again_since_is_not_forgotten_by_date_and_goes_whole_by_id()
    {
        var store = new SqliteLowlineStore(Connection);
        await store.AddRecordAsync(Seoul, At("a", 1), Ct);
        await store.AddRecordAsync(Seoul, At("b", 1), Ct);
        await store.AddRecordAsync(Seoul, At("a", 5), Ct);

        (await store.ForgetBeforeAsync(Seoul, EngineTests.Start.AddMinutes(3), Ct)).Should().Equal("b");
        (await store.ReadRecordsAsync(Seoul, Ct)).Should().Equal(At("a", 1), At("a", 5));
        (await store.ForgetAsync(Seoul, "a", Ct)).Should().BeTrue();
        (await store.ReadRecordsAsync(Seoul, Ct)).Should().BeEmpty();
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task A_store_says_which_scopes_hold_records_and_their_ids(bool sqlite)
    {
        ILowlineStore store = sqlite ? new SqliteLowlineStore(Connection) : new InMemoryLowlineStore();
        (await store.ReadScopesAsync(Ct)).Should().BeEmpty();

        await store.AddRecordAsync(Seoul, At("a", 1), Ct);
        await store.AddRecordAsync(Seoul, At("A", 2), Ct);
        await store.AddRecordAsync(Seoul, At("a", 3), Ct);
        await store.AddRecordAsync(Busan, At("c", 4), Ct);
        // A scope with a tuning and no record holds nothing to forget.
        await store.WriteTuningAsync(new LowlineScope("intake", "jeju"), "{}", Ct);

        (await store.ReadScopesAsync(Ct)).Should().BeEquivalentTo([Seoul, Busan]);
        (await store.ReadRecordIdsAsync(Seoul, Ct)).Should().BeEquivalentTo("a", "A");
        (await store.ReadRecordIdsAsync(new LowlineScope("intake", "jeju"), Ct)).Should().BeEmpty();

        await store.ForgetAsync(Busan, "c", Ct);
        (await store.ReadScopesAsync(Ct)).Should().Equal(Seoul);
    }

    [Fact]
    public async Task A_database_keyed_by_id_is_made_again_keeping_its_records()
    {
        await using (var old = new Microsoft.Data.Sqlite.SqliteConnection(Connection))
        {
            await old.OpenAsync(Ct);
            await using var make = old.CreateCommand();
            make.CommandText = $$"""
                CREATE TABLE lowline_records (
                    form TEXT NOT NULL, space TEXT NOT NULL, id TEXT NOT NULL, settled_at INTEGER NOT NULL,
                    record TEXT NOT NULL, PRIMARY KEY (form, space, id));
                CREATE INDEX lowline_records_settled ON lowline_records (form, space, settled_at);
                INSERT INTO lowline_records VALUES
                    ('intake', 'seoul', 'a', {{At("a", 1).SettledAt.UtcTicks}}, '{{At("a", 1).Json}}');
                """;
            await make.ExecuteNonQueryAsync(Ct);
        }

        var store = new SqliteLowlineStore(Connection);
        await store.AddRecordAsync(Seoul, At("a", 2), Ct);
        (await store.ReadRecordsAsync(Seoul, Ct)).Should().Equal(At("a", 1), At("a", 2));
    }

    [Fact]
    public async Task Forms_run_over_it_as_over_memory()
    {
        var options = new LowlineOptions().UseSqlite(Connection).Form("intake", EngineTests.Intake);
        using (var forms = options.Build())
        {
            foreach (var record in EngineTests.Alternating(40))
            {
                await options.Store!.AddRecordAsync(Seoul, record, Ct);
            }

            var shown = await forms.ProposeAsync(
                Seoul, "new", new Dictionary<string, FieldValue> { ["customer"] = "Beta" }, cancellationToken: Ct);
            shown[0].Suggestion!.Value.Should().Be("lee");
        }

        // Started again over the same database: the stored tuning stands, and it answers the same.
        using var restarted = new LowlineOptions().UseSqlite(Connection).Form("intake", EngineTests.Intake).Build();
        (await restarted.ProposeAsync(
                Seoul, "new", new Dictionary<string, FieldValue> { ["customer"] = "Beta" }, cancellationToken: Ct))[0]
            .Suggestion!.Value.Should().Be("lee");
    }

    public void Dispose()
    {
        File.Delete(_file);
    }
}
