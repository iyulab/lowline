using System.Text.Json.Nodes;
using AwesomeAssertions;

namespace Lowline.Tests;

/// <summary>A host's forms over its store: engines started from storage, saves stored and learned, thresholds chosen
/// again and stored, memory spaces kept apart, and records forgotten.</summary>
public sealed class FormsTests
{
    private static readonly LowlineScope Seoul = new("intake", "seoul");
    private static readonly LowlineScope Busan = new("intake", "busan");

    private static async Task<InMemoryLowlineStore> StoreWith(LowlineScope scope, IEnumerable<SettledRecord> records)
    {
        var store = new InMemoryLowlineStore();
        foreach (var record in records)
        {
            await store.AddRecordAsync(scope, record, Ct);
        }

        return store;
    }

    private static CancellationToken Ct => TestContext.Current.CancellationToken;

    private static Dictionary<string, FieldValue> Customer(string name) => new() { ["customer"] = name };

    [Fact]
    public async Task A_form_defined_with_a_prior_answers_from_it_before_its_records_choose_and_after_it_is_defined_again()
    {
        using var elsewhere = LowlineEngine.Create(EngineTests.Intake);
        elsewhere.Tune(EngineTests.Alternating(40).Select(r => r.Json));
        var prior = elsewhere.Prior("owner", "40 sample records")!;

        // Four records: too few for thresholds of their own, enough to have something to suggest.
        var store = await StoreWith(Seoul, EngineTests.Alternating(4));
        foreach (var record in EngineTests.Alternating(4))
        {
            await store.AddRecordAsync(Busan, record, Ct);
        }

        using var forms = new LowlineForms(store);
        forms.Define("intake", EngineTests.Intake, [prior]);
        var shown = await forms.ProposeAsync(Seoul, "new", Customer("Acme"), cancellationToken: Ct);
        shown[0].Suggestion!.Value.Should().Be("kim");
        shown[0].Prior.Should().Be("40 sample records");

        forms.Define("intake", EngineTests.Intake, [prior]);
        (await forms.ProposeAsync(Busan, "new", Customer("Acme"), cancellationToken: Ct))[0].Prior
            .Should().Be("40 sample records", "an engine started after the form is defined again takes its priors too");

        forms.Define("intake", EngineTests.Intake);
        // The engine running answers until the one built for the new definition takes over.
        await forms.WhenDefinedAsync(Seoul);
        (await forms.ProposeAsync(Seoul, "new", Customer("Acme"), cancellationToken: Ct))[0].Suggestion
            .Should().BeNull("defined again without the prior, the form has nothing to answer with");

        forms.Define("intake", EngineTests.Intake, [prior]);
        await forms.WhenDefinedAsync(Seoul);
        (await forms.ProposeAsync(Seoul, "new", Customer("Acme"), cancellationToken: Ct))[0].Prior
            .Should().Be("40 sample records", "an engine built anew for a running one takes the priors of its definition");
    }

    [Fact]
    public async Task A_prior_the_form_cannot_take_is_refused_as_the_form_is_defined_and_the_form_is_left_as_it_was()
    {
        using var elsewhere = LowlineEngine.Create(EngineTests.Intake);
        elsewhere.Tune(EngineTests.Alternating(40).Select(r => r.Json));
        var other = System.Text.Json.Nodes.JsonNode.Parse(elsewhere.Prior("owner", "40 sample records")!)!;
        other["field"] = "customer";

        using var forms = new LowlineForms(new InMemoryLowlineStore());
        var define = () => forms.Define("intake", EngineTests.Intake, [other.ToJsonString()]);
        define.Should().Throw<LowlinePriorRefusedException>()
            .Which.Refusal.Should().Be(new PriorRefusal { Kind = PriorRefusalKind.NotDecided, Field = "customer" });
        var propose = () => forms.ProposeAsync(Seoul, "new", Customer("Acme"), cancellationToken: Ct);
        await propose.Should().ThrowAsync<ArgumentException>().WithMessage("No form is defined as 'intake'.*");

        var options = () => new LowlineOptions().Form("intake", EngineTests.Intake, [other.ToJsonString()]);
        options.Should().Throw<LowlinePriorRefusedException>();
    }

    [Fact]
    public async Task The_aggregate_counts_an_audit_with_the_decision_it_audits_and_holds_no_content()
    {
        var definition = System.Text.Json.Nodes.JsonNode.Parse(EngineTests.Intake)!.AsObject();
        definition["formVersion"] = "owners-2";
        var store = await StoreWith(Seoul, EngineTests.Alternating(40));
        using var forms = new LowlineForms(store);
        forms.Define("intake", definition.ToJsonString());
        var acme = new Dictionary<string, FieldValue> { ["customer"] = "Acme", ["owner"] = "kim" };

        await forms.SettleAsync(Seoul, "rec-first", acme, EngineTests.Shown("owner", "kim"), cancellationToken: Ct);
        // Settled again by a second person with the answer held back: an audit of the same decision.
        await forms.SettleAsync(
            Seoul, "rec-first", acme, null, SettledBy.Person,
            new Attestation { Settler = "second", Held = new Dictionary<string, double> { ["owner"] = 0.1 } }, Ct);

        var aggregate = await forms.AggregateAsync(Seoul, Ct);
        aggregate.Decisions.Should().Be(41, "forty seeded and one settled twice");
        var latest = aggregate.Cuts.Single(c => c.FormVersion == "owners-2");
        latest.Week.Should().Be(
            $"{System.Globalization.ISOWeek.GetYear(DateTime.UtcNow)}-W{System.Globalization.ISOWeek.GetWeekOfYear(DateTime.UtcNow):00}");
        var owner = latest.Usage["owner"];
        (owner.Decisions, owner.Accepted, owner.Audits, owner.FirstChecksWithoutAnswer).Should().Be((1, 1, 1, 0));

        var sent = System.Text.Json.JsonSerializer.Serialize(aggregate, LowlineJson.Default.LowlineAggregate);
        sent.Should().NotContainAny("Acme", "kim", "rec-first", "second", "r1");
    }

    [Fact]
    public async Task A_value_in_the_wrong_shape_is_the_callers_error_and_the_form_goes_on_answering()
    {
        using var forms = new LowlineForms(new InMemoryLowlineStore());
        forms.Define("intake", """
            { "form": { "fields": [
                { "name": "customer", "kind": "text" },
                { "name": "owner", "kind": "choice", "choices": ["kim", "lee"], "role": "decided" },
                { "name": "topics", "kind": "choice", "choices": ["a", "b"], "multiple": true, "role": "decided" }
            ] } }
            """);
        var list = new Dictionary<string, FieldValue> { ["owner"] = new[] { "kim", "lee" } };
        var text = new Dictionary<string, FieldValue> { ["topics"] = "a" };

        foreach (var (values, field, reason) in new[]
                 {
                     (list, "owner", RefusalReason.TakesOne), (text, "topics", RefusalReason.TakesSeveral),
                 })
        {
            var propose = () => forms.ProposeAsync(Seoul, "new", values, cancellationToken: Ct);
            var settle = () => forms.SettleAsync(Seoul, "new", values, null, cancellationToken: Ct);
            var refusal = new Refusal { Record = "new", Field = field, Reason = reason };
            (await propose.Should().ThrowAsync<LowlineRefusedException>().WithMessage($"*'{field}'*"))
                .Which.Refusal.Should().Be(refusal);
            (await settle.Should().ThrowAsync<LowlineRefusedException>()).Which.Refusal.Should().Be(refusal);
        }

        var outside = () => forms.SettleAsync(
            Seoul, "new", new Dictionary<string, FieldValue> { ["owner"] = "park" }, null, cancellationToken: Ct);
        (await outside.Should().ThrowAsync<LowlineRefusedException>()).Which.Refusal.Should().Be(
            new Refusal { Record = "new", Field = "owner", Reason = RefusalReason.NotAChoice, Value = "park" });

        (await forms.ProposeAsync(Seoul, "new", Customer("Acme"), cancellationToken: Ct)).Should().HaveCount(2);
    }

    /// <summary>Leaves <paramref name="engine"/> as a call that panicked while changing it does.</summary>
    private static void Break(LowlineEngine engine)
    {
        var call = () => engine.Changed(Native.Panic);
        call.Should().Throw<InvalidOperationException>();
    }

    [Fact]
    public async Task A_broken_engine_is_built_again_from_the_store_on_its_next_use()
    {
        using var forms = new LowlineForms(await StoreWith(Seoul, EngineTests.Alternating(40)));
        forms.Define("intake", EngineTests.Intake);
        var before = await forms.ProposeAsync(Seoul, "new", Customer("Acme"), cancellationToken: Ct);
        before.Single().Suggestion.Should().NotBeNull();
        var broken = await forms.EngineAsync(Seoul);

        Break(broken);

        var after = await forms.ProposeAsync(Seoul, "new", Customer("Acme"), cancellationToken: Ct);
        after.Single().Suggestion!.Value.Should().Be(before.Single().Suggestion!.Value);
        (await forms.EngineAsync(Seoul)).Should().NotBeSameAs(broken);

        Break(await forms.EngineAsync(Seoul));
        (await forms.ForgetAsync(Seoul, "r1", Ct)).Should().BeTrue();
        (await forms.EngineAsync(Seoul)).Settled.Should().Be(39);
    }

    [Fact]
    public async Task Saves_under_way_and_waiting_when_an_engine_breaks_are_both_kept()
    {
        var store = new SlowChoice(await StoreWith(Seoul, EngineTests.Alternating(40)));
        using var forms = new LowlineForms(store);
        forms.Define("intake", EngineTests.Intake);
        var engine = await forms.EngineAsync(Seoul);
        var values = new Dictionary<string, FieldValue> { ["customer"] = "Acme", ["owner"] = "kim" };
        var adding = store.SlowAdd = new TaskCompletionSource();

        var underWay = forms.SettleAsync(Seoul, "first", values, null, cancellationToken: Ct);
        var waiting = forms.SettleAsync(Seoul, "second", values, null, cancellationToken: Ct);
        Break(engine);
        var asked = forms.ProposeAsync(Seoul, "new", Customer("Acme"), cancellationToken: Ct);
        asked.IsCompleted.Should().BeFalse("the store is read again once the save under way is in it");
        adding.SetResult();

        await Task.WhenAll(underWay, waiting, asked).WaitAsync(TimeSpan.FromSeconds(10), Ct);
        (await forms.EngineAsync(Seoul)).Settled.Should().Be(42);
    }

    [Fact]
    public async Task A_field_people_keep_changing_is_named_until_its_old_records_are_forgotten()
    {
        using var forms = new LowlineForms(new InMemoryLowlineStore());
        forms.Define("intake", EngineTests.Intake);
        for (var i = 0; i < 100; i++)
        {
            (await forms.UnkeptPromisesAsync(Seoul, Ct)).Should().BeEmpty("only {0} suggestions were judged", i);
            await forms.SettleAsync(
                Seoul,
                $"r{i}",
                new Dictionary<string, FieldValue> { ["customer"] = "Acme", ["owner"] = i < 50 ? "kim" : "lee" },
                EngineTests.Shown("owner", "kim"),
                cancellationToken: Ct);
        }

        var unkept = await forms.UnkeptPromisesAsync(Seoul, Ct);
        unkept.Should().ContainSingle().Which.Should().Be(
            new UnkeptPromise { Field = "owner", Right = 50, Judged = 100, TargetPrecision = 0.8 });
        (await forms.UnkeptPromisesAsync(Busan, Ct)).Should().BeEmpty("another space has its own records");
        (await forms.RealizedValuesAsync(Seoul, Ct)).Should().Equal(
            new RealizedValue { Field = "owner", Value = "kim", Right = 30, Judged = 30, Since = 100 },
            new RealizedValue { Field = "owner", Value = "lee", Judged = 30, GivenInstead = "kim", Before = 50, Since = 50 });

        await forms.ForgetBeforeAsync(Seoul, DateTimeOffset.UtcNow.AddMinutes(1), Ct);
        (await forms.UnkeptPromisesAsync(Seoul, Ct)).Should().BeEmpty();
    }

    [Fact]
    public async Task An_engine_starts_from_the_store_and_keeps_its_tuning_there()
    {
        var store = await StoreWith(Seoul, EngineTests.Alternating(40));
        using var forms = new LowlineForms(store);
        forms.Define("intake", EngineTests.Intake);

        var shown = await forms.ProposeAsync(Seoul, "new", Customer("Beta"), cancellationToken: Ct);
        shown[0].Suggestion!.Value.Should().Be("lee");
        (await store.ReadTuningAsync(Seoul, Ct)).Should().NotBeNull("the thresholds chosen at start-up are stored");

        var saved = await forms.SettleAsync(
            Seoul,
            "new",
            new Dictionary<string, FieldValue> { ["customer"] = "Beta", ["owner"] = "lee" },
            EngineTests.Shown("owner", "lee"),
            cancellationToken: Ct);
        (await store.ReadRecordsAsync(Seoul, Ct)).Should().HaveCount(41).And.Contain(saved);
    }

    [Fact]
    public async Task A_tuning_another_version_stored_in_a_shape_not_read_here_is_chosen_again()
    {
        var store = await StoreWith(Seoul, EngineTests.Alternating(40));
        using (var first = new LowlineForms(store))
        {
            first.Define("intake", EngineTests.Intake);
            await first.ProposeAsync(Seoul, "new", Customer("Beta"), cancellationToken: Ct);
        }

        var stored = JsonNode.Parse((await store.ReadTuningAsync(Seoul, Ct))!)!;
        stored["tuning"]!["added_later"] = 1;
        await store.WriteTuningAsync(Seoul, stored.ToJsonString(), Ct);

        using var forms = new LowlineForms(store);
        forms.Define("intake", EngineTests.Intake);
        var shown = await forms.ProposeAsync(Seoul, "new", Customer("Beta"), cancellationToken: Ct);
        shown[0].Suggestion!.Value.Should().Be("lee");
        (await store.ReadTuningAsync(Seoul, Ct)).Should().NotContain("added_later", "the thresholds chosen again are stored");
    }

    [Fact]
    public async Task Records_settled_before_a_code_was_renumbered_teach_by_the_code_it_became()
    {
        // Stored under the edition before; "lee" has become "kim" since.
        var records = EngineTests.Alternating(40).Select(r =>
        {
            var line = JsonNode.Parse(r.Json)!;
            line["form_version"] = "owners-1";
            return r with { Json = line.ToJsonString() };
        }).ToList();
        var store = await StoreWith(Seoul, records);
        using var forms = new LowlineForms(store);
        forms.Define("intake", EngineTests.Intake);
        (await forms.ProposeAsync(Seoul, "new", Customer("Beta"), cancellationToken: Ct))[0]
            .Suggestion!.Value.Should().Be("lee");

        var definition = JsonNode.Parse(EngineTests.Intake)!.AsObject();
        definition["formVersion"] = "owners-2";
        definition["revisions"] = JsonNode.Parse("""
            { "editions": ["owners-1", "owners-2"],
              "changes": [{ "field": "owner", "at": "owners-2", "codes": { "lee": "kim" } }] }
            """);
        using var revised = new LowlineForms(store);
        revised.Define("intake", definition.ToJsonString());
        (await revised.ProposeAsync(Seoul, "new", Customer("Beta"), cancellationToken: Ct))[0]
            .Suggestion!.Value.Should().Be("kim");
        (await store.ReadRecordsAsync(Seoul, Ct)).Should().BeEquivalentTo(records, "the stored lines stay as written");

        (await revised.UnlistedValuesAsync(Seoul, Ct)).Should().BeEmpty();
        definition["revisions"]!["changes"]![0]!["codes"]!["lee"] = "nobody";
        using var mistaken = new LowlineForms(store);
        mistaken.Define("intake", definition.ToJsonString());
        (await mistaken.UnlistedValuesAsync(Seoul, Ct)).Should()
            .Equal(new UnlistedValue { Field = "owner", Value = "nobody", Records = 20 });

        definition["revisions"]!["changes"]![0]!["at"] = "owners-1";
        var refused = () => revised.Define("intake", definition.ToJsonString());
        refused.Should().Throw<ArgumentException>().WithMessage("*the first edition*");
    }

    [Fact]
    public async Task Memory_spaces_do_not_answer_for_each_other()
    {
        var store = await StoreWith(Seoul, EngineTests.Alternating(40));
        using var forms = new LowlineForms(store);
        forms.Define("intake", EngineTests.Intake);

        (await forms.ProposeAsync(Seoul, "new", Customer("Beta"), cancellationToken: Ct))[0].Suggestion.Should().NotBeNull();
        var busan = await forms.ProposeAsync(Busan, "new", Customer("Beta"), cancellationToken: Ct);
        busan[0].Suggestion.Should().BeNull();
        busan[0].Abstain.Should().Be(Abstain.NeedsJudgement);
    }

    [Fact]
    public async Task The_thresholds_are_chosen_again_once_a_tenth_more_is_saved()
    {
        var store = await StoreWith(Seoul, EngineTests.Alternating(40));
        var clock = new Clock(EngineTests.Start.AddHours(1));
        using var forms = new LowlineForms(store, clock);
        forms.Define("intake", EngineTests.Intake);
        await forms.ProposeAsync(Seoul, "first", Customer("Acme"), cancellationToken: Ct);
        var before = await store.ReadTuningAsync(Seoul, Ct);

        for (var i = 0; i < 4; i++)
        {
            await forms.SettleAsync(
                Seoul, $"n{i}", new Dictionary<string, FieldValue> { ["customer"] = "Acme", ["owner"] = "kim" }, null,
                cancellationToken: Ct);
        }

        await forms.WhenTunedAsync(Seoul);
        var after = await store.ReadTuningAsync(Seoul, Ct);
        after.Should().NotBe(before);
        after.Should().Contain("\"settled\":44");
    }

    [Fact]
    public async Task Saves_while_thresholds_are_chosen_have_them_chosen_again_after()
    {
        var store = new SlowChoice(await StoreWith(Seoul, EngineTests.Alternating(10)));
        var clock = new Clock(EngineTests.Start.AddHours(1));
        using var forms = new LowlineForms(store, clock);
        forms.Define("intake", EngineTests.Intake);
        await forms.ProposeAsync(Seoul, "first", Customer("Acme"), cancellationToken: Ct);

        // The first save after which the thresholds no longer stand starts a choice that reads the store and is slow
        // to finish; the saves after it land meanwhile. Each waits until a running choice has read the store, so the
        // choice reads the records up to the save that started it however late its worker runs.
        store.Slow = new TaskCompletionSource();
        for (var i = 0; i < 31; i++)
        {
            await forms.SettleAsync(
                Seoul, $"n{i}", new Dictionary<string, FieldValue> { ["customer"] = "Acme", ["owner"] = "kim" }, null,
                cancellationToken: Ct);
            if (!forms.WhenTunedAsync(Seoul).IsCompleted)
            {
                await store.Read.Task.WaitAsync(Ct);
            }
        }

        store.Read.Task.IsCompleted.Should().BeTrue("a choice ran while the saves landed");

        store.Slow.SetResult();
        await forms.WhenTunedAsync(Seoul);
        (await store.ReadTuningAsync(Seoul, Ct)).Should().Contain("\"settled\":41");
        (await forms.ReportAsync(Seoul, Ct)).Single().ChosenOn.Should().Be(41);
    }

    [Fact]
    public async Task A_tuning_the_stored_records_outgrew_is_chosen_again_at_start_up()
    {
        var store = await StoreWith(Seoul, EngineTests.Alternating(10));
        using (var forms = new LowlineForms(store))
        {
            forms.Define("intake", EngineTests.Intake);
            await forms.ProposeAsync(Seoul, "first", Customer("Acme"), cancellationToken: Ct);
        }

        (await store.ReadTuningAsync(Seoul, Ct)).Should().Contain("\"settled\":10");
        foreach (var record in EngineTests.Alternating(40).Skip(10))
        {
            await store.AddRecordAsync(Seoul, record, Ct);
        }

        using var again = new LowlineForms(store);
        again.Define("intake", EngineTests.Intake);
        var report = (await again.ReportAsync(Seoul, Ct)).Single();
        report.Lookups.Should().Be(39);
        report.Candidates.Should().BeInRange(report.Key!.Answered, 39);
        report.EffectiveAnswered.Should().BeApproximately(report.Candidates, 1e-9);
        report.ChosenOn.Should().Be(40);
        (await store.ReadTuningAsync(Seoul, Ct)).Should().Contain("\"settled\":40");
    }

    /// <summary><see cref="EngineTests.Intake"/> with <paramref name="more"/> among the owner's choices.</summary>
    private static string IntakeWith(params string[] more)
    {
        var definition = System.Text.Json.Nodes.JsonNode.Parse(EngineTests.Intake)!.AsObject();
        var choices = definition["form"]!["fields"]![1]!["choices"]!.AsArray();
        foreach (var choice in more)
        {
            choices.Add(choice);
        }

        return definition.ToJsonString();
    }

    private static Dictionary<string, FieldValue> Owned(string customer, string owner) =>
        new() { ["customer"] = customer, ["owner"] = owner };

    [Fact]
    public async Task A_form_defined_again_goes_on_answering_until_its_new_engine_stands()
    {
        var store = new SlowChoice(await StoreWith(Seoul, EngineTests.Alternating(40)));
        using var forms = new LowlineForms(store);
        forms.Define("intake", EngineTests.Intake);
        var before = (await forms.ProposeAsync(Seoul, "new", Customer("Acme"), cancellationToken: Ct)).Single();
        before.Suggestion!.Value.Should().Be("kim");

        store.Slow = new TaskCompletionSource();
        forms.Define("intake", IntakeWith("park"));
        await store.Read.Task.WaitAsync(TimeSpan.FromSeconds(10), Ct);
        var meanwhile = await forms.ProposeAsync(Seoul, "new", Customer("Acme"), cancellationToken: Ct)
            .WaitAsync(TimeSpan.FromSeconds(10), Ct);
        meanwhile.Single().Suggestion!.Value.Should().Be("kim", "the engine running answers while the new one is built");
        forms.WhenDefinedAsync(Seoul).IsCompleted.Should().BeFalse();

        store.Slow.SetResult();
        store.Slow = null;
        await forms.WhenDefinedAsync(Seoul).WaitAsync(TimeSpan.FromSeconds(10), Ct);
        var after = (await forms.ProposeAsync(Seoul, "new", Customer("Acme"), cancellationToken: Ct)).Single();
        after.Suggestion!.Value.Should().Be("kim", "the records and their thresholds carry over");
        (await forms.EngineAsync(Seoul)).Settled.Should().Be(40);
        await forms.SettleAsync(Seoul, "p1", Owned("Gamma", "park"), null, cancellationToken: Ct);
    }

    [Fact]
    public async Task A_save_made_while_a_form_is_defined_again_goes_to_its_new_engine()
    {
        var store = new SlowChoice(await StoreWith(Seoul, EngineTests.Alternating(40)));
        using var forms = new LowlineForms(store);
        forms.Define("intake", EngineTests.Intake);
        await forms.ProposeAsync(Seoul, "new", Customer("Acme"), cancellationToken: Ct);

        store.Slow = new TaskCompletionSource();
        forms.Define("intake", IntakeWith("park"));
        await store.Read.Task.WaitAsync(TimeSpan.FromSeconds(10), Ct);
        var saving = forms.SettleAsync(Seoul, "p1", Owned("Gamma", "park"), null, cancellationToken: Ct);
        saving.IsCompleted.Should().BeFalse("a value only the new definition takes waits for its engine");

        store.Slow.SetResult();
        store.Slow = null;
        await saving.WaitAsync(TimeSpan.FromSeconds(10), Ct);
        (await forms.EngineAsync(Seoul)).Settled.Should().Be(41);
        (await store.ReadRecordsAsync(Seoul, Ct)).Should().HaveCount(41);
    }

    [Fact]
    public async Task A_save_under_way_when_a_form_is_defined_again_is_learned_by_its_new_engine()
    {
        var store = new SlowChoice(await StoreWith(Seoul, EngineTests.Alternating(40)));
        using var forms = new LowlineForms(store);
        forms.Define("intake", EngineTests.Intake);
        await forms.ProposeAsync(Seoul, "new", Customer("Acme"), cancellationToken: Ct);
        var adding = store.SlowAdd = new TaskCompletionSource();

        var underWay = forms.SettleAsync(Seoul, "first", Owned("Acme", "kim"), null, cancellationToken: Ct);
        await store.Adding.Task.WaitAsync(TimeSpan.FromSeconds(10), Ct);
        store.Slow = new TaskCompletionSource();
        forms.Define("intake", IntakeWith("park"));
        await store.Read.Task.WaitAsync(TimeSpan.FromSeconds(10), Ct);
        store.Slow.SetResult();
        store.Slow = null;
        store.SlowAdd = null;
        adding.SetResult();

        await Task.WhenAll(underWay, forms.WhenDefinedAsync(Seoul)).WaitAsync(TimeSpan.FromSeconds(10), Ct);
        (await forms.EngineAsync(Seoul)).Settled.Should().Be(41, "the new engine read the store before the save was in it");
    }

    [Fact]
    public async Task A_form_defined_twice_in_a_row_answers_by_the_later_definition()
    {
        var store = new SlowChoice(await StoreWith(Seoul, EngineTests.Alternating(40)));
        using var forms = new LowlineForms(store);
        forms.Define("intake", EngineTests.Intake);
        await forms.ProposeAsync(Seoul, "new", Customer("Acme"), cancellationToken: Ct);

        store.Slow = new TaskCompletionSource();
        forms.Define("intake", IntakeWith("park"));
        forms.Define("intake", IntakeWith("choi"));
        store.Slow.SetResult();
        store.Slow = null;
        await forms.WhenDefinedAsync(Seoul).WaitAsync(TimeSpan.FromSeconds(10), Ct);

        await forms.SettleAsync(Seoul, "c1", Owned("Gamma", "choi"), null, cancellationToken: Ct);
        var park = () => forms.SettleAsync(Seoul, "p1", Owned("Gamma", "park"), null, cancellationToken: Ct);
        (await park.Should().ThrowAsync<LowlineRefusedException>()).Which.Refusal.Reason
            .Should().Be(RefusalReason.NotAChoice);
    }

    [Fact]
    public async Task A_form_whose_new_engine_could_not_be_built_is_built_on_its_next_use()
    {
        var store = new SlowChoice(await StoreWith(Seoul, EngineTests.Alternating(40)));
        using var forms = new LowlineForms(store);
        forms.Define("intake", EngineTests.Intake);
        var running = await forms.EngineAsync(Seoul);

        store.FailRead = new IOException("the store is away");
        forms.Define("intake", IntakeWith("park"));
        var defined = () => forms.WhenDefinedAsync(Seoul);
        await defined.Should().ThrowAsync<IOException>();

        await forms.SettleAsync(Seoul, "p1", Owned("Gamma", "park"), null, cancellationToken: Ct);
        var engine = await forms.EngineAsync(Seoul);
        engine.Should().NotBeSameAs(running);
        engine.Settled.Should().Be(41);
    }

    /// <summary>A store whose reads of the records, once <see cref="Slow"/> is set, answer only when it completes —
    /// with the records as they were when asked, as a long choice of thresholds would see them.</summary>
    private sealed class SlowChoice(InMemoryLowlineStore inner) : ILowlineStore
    {
        public TaskCompletionSource? Slow { get; set; }

        public TaskCompletionSource? SlowAdd { get; set; }

        /// <summary>Completes once a save has reached the store while <see cref="SlowAdd"/> holds it.</summary>
        public TaskCompletionSource Adding { get; } = new(TaskCreationOptions.RunContinuationsAsynchronously);

        /// <summary>When set, the next read of the records fails with it.</summary>
        public Exception? FailRead { get; set; }

        /// <summary>Completes once a read has taken the records while <see cref="Slow"/> holds it.</summary>
        public TaskCompletionSource Read { get; } = new(TaskCreationOptions.RunContinuationsAsynchronously);

        public async Task<IReadOnlyList<SettledRecord>> ReadRecordsAsync(
            LowlineScope scope, CancellationToken cancellationToken = default)
        {
            if (FailRead is { } failure)
            {
                FailRead = null;
                throw failure;
            }

            var records = await inner.ReadRecordsAsync(scope, cancellationToken);
            if (Slow is { } slow)
            {
                Read.TrySetResult();
                await slow.Task;
            }

            return records;
        }

        public async Task AddRecordAsync(
            LowlineScope scope, SettledRecord record, CancellationToken cancellationToken = default)
        {
            if (SlowAdd is { } slow)
            {
                Adding.TrySetResult();
                await slow.Task;
            }

            await inner.AddRecordAsync(scope, record, cancellationToken);
        }

        public Task<IReadOnlyList<LowlineScope>> ReadScopesAsync(CancellationToken cancellationToken = default) =>
            inner.ReadScopesAsync(cancellationToken);

        public Task<IReadOnlyList<string>> ReadRecordIdsAsync(
            LowlineScope scope, CancellationToken cancellationToken = default) =>
            inner.ReadRecordIdsAsync(scope, cancellationToken);

        public Task<string?> ReadTuningAsync(LowlineScope scope, CancellationToken cancellationToken = default) =>
            inner.ReadTuningAsync(scope, cancellationToken);

        public Task WriteTuningAsync(LowlineScope scope, string tuning, CancellationToken cancellationToken = default) =>
            inner.WriteTuningAsync(scope, tuning, cancellationToken);

        public Task<IReadOnlyList<string>> ForgetBeforeAsync(
            LowlineScope scope, DateTimeOffset before, CancellationToken cancellationToken = default) =>
            inner.ForgetBeforeAsync(scope, before, cancellationToken);

        public Task<bool> ForgetAsync(LowlineScope scope, string id, CancellationToken cancellationToken = default) =>
            inner.ForgetAsync(scope, id, cancellationToken);
    }

    [Fact]
    public async Task Forgotten_records_no_longer_answer()
    {
        var store = await StoreWith(Seoul, EngineTests.Alternating(40));
        using var forms = new LowlineForms(store);
        forms.Define("intake", EngineTests.Intake);
        (await forms.ProposeAsync(Seoul, "new", Customer("Beta"), cancellationToken: Ct))[0].Suggestion.Should().NotBeNull();

        var gone = await forms.ForgetBeforeAsync(Seoul, EngineTests.Start.AddDays(1), Ct);
        gone.Should().Be(40);
        (await store.ReadRecordsAsync(Seoul, Ct)).Should().BeEmpty();
        (await forms.ProposeAsync(Seoul, "new", Customer("Beta"), cancellationToken: Ct))[0].Suggestion.Should().BeNull();
    }

    [Fact]
    public async Task A_record_forgotten_while_its_engine_runs_answers_no_more()
    {
        var records = EngineTests.Alternating(40);
        var store = await StoreWith(Seoul, records);
        using var forms = new LowlineForms(store);
        forms.Define("intake", EngineTests.Intake);
        (await forms.ProposeAsync(Seoul, "new", Customer("Acme"), cancellationToken: Ct))[0].Suggestion!.Value.Should().Be("kim");

        // Every Acme record goes, one by one, while the engine runs: it forgets each, and Acme is answered no more.
        foreach (var id in Enumerable.Range(0, 40).Where(i => i % 2 == 0).Select(i => $"r{i}"))
        {
            (await forms.ForgetAsync(Seoul, id, Ct)).Should().BeTrue();
        }

        (await forms.ForgetAsync(Seoul, "r0", Ct)).Should().BeFalse();
        (await forms.ProposeAsync(Seoul, "new", Customer("Acme"), cancellationToken: Ct))[0].Suggestion.Should().BeNull();
        await forms.WhenTunedAsync(Seoul);
        (await forms.ProposeAsync(Seoul, "new", Customer("Beta"), cancellationToken: Ct))[0].Suggestion!.Value.Should().Be("lee");
    }

    [Fact]
    public void A_form_the_engine_refuses_is_refused_as_it_is_defined()
    {
        const string lone = """
            { "form": { "fields": [
              { "name": "company", "kind": "text" },
              { "name": "industry", "kind": "choice", "choices": ["finance", "retail"], "together": "alone" }
            ] } }
            """;
        using var forms = new LowlineForms(new InMemoryLowlineStore());
        var define = () => forms.Define("lone", lone);
        define.Should().Throw<ArgumentException>().WithMessage("Form 'lone' is refused: *no other field*");
        // Through the options, too: a host whose forms do not resolve fails as it starts, not on each request.
        var options = () => new LowlineOptions().Form("lone", lone);
        options.Should().Throw<ArgumentException>().WithMessage("Form 'lone' is refused: *");
        var notObject = () => forms.Define("x", "[]");
        notObject.Should().Throw<ArgumentException>().WithMessage("Form 'x' is refused: *not a JSON object*");
        // Text that is not JSON at all is refused the same way, naming the form.
        var notJson = () => new LowlineOptions().Form("order", "not json");
        notJson.Should().Throw<ArgumentException>().WithMessage("Form 'order' is refused: *not JSON*")
            .WithInnerException<System.Text.Json.JsonException>();
    }

    [Fact]
    public async Task An_undefined_form_is_refused()
    {
        using var forms = new LowlineForms(new InMemoryLowlineStore());
        var act = () => forms.ProposeAsync(new LowlineScope("nothing", "x"), "r", Customer("Acme"), cancellationToken: Ct);
        await act.Should().ThrowAsync<ArgumentException>().WithMessage("No form is defined as 'nothing'.*");
    }

    private static readonly DateTimeOffset Monday = new(2026, 11, 9, 0, 0, 0, TimeSpan.Zero);

    private static Task<SettledRecord> Save(LowlineForms forms, LowlineScope scope, string id) => forms.SettleAsync(
        scope, id, new Dictionary<string, FieldValue> { ["customer"] = "Acme", ["owner"] = "kim" },
        EngineTests.Shown("owner", "kim"), cancellationToken: Ct);

    [Fact]
    public async Task Counts_are_handed_on_once_a_week_whole_and_without_names()
    {
        var definition = System.Text.Json.Nodes.JsonNode.Parse(EngineTests.Intake)!.AsObject();
        definition["formVersion"] = "owners-2";
        var clock = new Clock(Monday);
        var taken = new List<LowlineSharedCounts>();
        var sharing = new LowlineSharing(
            scope => scope == Seoul ? "a1" : null,
            (counts, _) => { taken.Add(counts); return Task.CompletedTask; });
        using var forms = new LowlineForms(new InMemoryLowlineStore(), clock, sharing: sharing);
        forms.Define("intake", definition.ToJsonString());

        await Save(forms, Seoul, "rec-1");
        await forms.WhenSharedAsync(Seoul);
        taken.Should().ContainSingle().Which.Decisions.Should().Be(0, "no week is over yet");
        clock.Now = Monday.AddDays(7).AddTicks(-1);
        await Save(forms, Seoul, "rec-2");
        await forms.WhenSharedAsync(Seoul);
        taken.Should().ContainSingle("the week is the same");

        clock.Now = Monday.AddDays(7);
        await Save(forms, Seoul, "rec-3");
        await forms.WhenSharedAsync(Seoul);
        await Save(forms, Seoul, "rec-4");
        await forms.WhenSharedAsync(Seoul);
        await Save(forms, Busan, "rec-5");
        await forms.WhenSharedAsync(Busan);
        taken.Should().HaveCount(2, "once for the week, and never for the space kept out");
        var counts = taken[1];
        (counts.Format, counts.Source, counts.Decisions).Should().Be(("lowline-counts/1", "a1", 2));
        counts.TargetPrecision.Should().Be(0.8, "the engine's own target");
        var cut = counts.Cuts.Should().ContainSingle().Subject;
        (cut.Week, cut.FormVersion, cut.Usage[1].Accepted).Should().Be(("2026-W46", 1, 2));
        System.Text.Json.JsonSerializer.Serialize(counts, LowlineJson.Default.LowlineSharedCounts)
            .Should().Contain("\"coarse\":[]").And.Contain("\"unkept\":[]", "said even when there is nothing to say")
            .And.NotContainAny("owner", "intake", "seoul", "kim", "Acme", "rec-");

        await forms.ForgetAsync(Seoul, "rec-1", Ct);
        await Save(forms, Seoul, "rec-6");
        await forms.WhenSharedAsync(Seoul);
        taken.Should().HaveCount(3);
        taken[2].Decisions.Should().Be(1, "what was forgotten leaves the counts");
    }

    [Fact]
    public async Task A_save_neither_waits_for_the_receiver_nor_fails_by_it()
    {
        var clock = new Clock(Monday);
        var asked = 0;
        var answer = new TaskCompletionSource();
        var sharing = new LowlineSharing(_ => "a1", (_, _) => { asked++; return answer.Task; });
        using var forms = new LowlineForms(new InMemoryLowlineStore(), clock, sharing: sharing);
        forms.Define("intake", EngineTests.Intake);

        await Save(forms, Seoul, "r1");
        await Save(forms, Seoul, "r2");
        answer.SetException(new HttpRequestException("away"));
        var shared = () => forms.WhenSharedAsync(Seoul);
        await shared.Should().ThrowAsync<HttpRequestException>();
        asked.Should().Be(1);

        answer = new TaskCompletionSource();
        answer.SetResult();
        clock.Now = Monday.AddMinutes(59);
        await Save(forms, Seoul, "r3");
        asked.Should().Be(1, "it failed less than an hour ago");
        clock.Now = Monday.AddMinutes(60);
        await Save(forms, Seoul, "r4");
        await forms.WhenSharedAsync(Seoul);
        asked.Should().Be(2);
    }

    [Fact]
    public async Task Stopping_the_forms_stops_a_receiver_still_taking()
    {
        var stopped = new TaskCompletionSource();
        var taking = new TaskCompletionSource();
        var sharing = new LowlineSharing(_ => "a1", async (_, stopping) =>
        {
            stopping.Register(() => stopped.SetResult());
            taking.SetResult();
            await Task.Delay(Timeout.Infinite, stopping);
        });
        var forms = new LowlineForms(new InMemoryLowlineStore(), sharing: sharing);
        forms.Define("intake", EngineTests.Intake);
        await Save(forms, Seoul, "r1");
        await taking.Task.WaitAsync(TimeSpan.FromSeconds(10), Ct);
        forms.Dispose();
        await stopped.Task.WaitAsync(TimeSpan.FromSeconds(10), Ct);
    }

    private sealed class Clock(DateTimeOffset now) : TimeProvider
    {
        public DateTimeOffset Now { get; set; } = now;

        public override DateTimeOffset GetUtcNow() => Now;
    }
}
