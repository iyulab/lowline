using System.Collections.Concurrent;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace Lowline;

/// <summary>The engines of a host's forms over its store: one engine per form and memory space, started from the
/// stored records and tuning when first asked, each save stored and learned, the thresholds chosen again and stored
/// when they no longer stand.</summary>
/// <remarks>Safe to share across threads. Proposals for one scope run alongside each other; saves to one scope run one
/// at a time.</remarks>
public sealed class LowlineForms : IDisposable
{
    private readonly ILowlineStore _store;
    private readonly TimeProvider _time;
    private readonly ILowlineModel? _model;
    private readonly LowlineSharing? _sharing;
    private readonly ConcurrentDictionary<string, Definition> _definitions = new();
    private readonly ConcurrentDictionary<LowlineScope, Lazy<Task<Running>>> _running = new();
    private readonly ConcurrentDictionary<LowlineScope, Task> _defining = new();

    /// <summary>Forms over <paramref name="store"/>; <paramref name="time"/> stamps each save (the system clock when
    /// left out); <paramref name="model"/>, when given, fills forms from what a person wrote; <paramref name="sharing"/>,
    /// when given, is handed how the suggestions went, once for each week that is over.</summary>
    public LowlineForms(
        ILowlineStore store, TimeProvider? time = null, ILowlineModel? model = null, LowlineSharing? sharing = null)
    {
        ArgumentNullException.ThrowIfNull(store);
        _store = store;
        _time = time ?? TimeProvider.System;
        _model = model;
        _sharing = sharing;
    }

    /// <summary>Whether forms can be filled from what a person wrote: the host gave a model.</summary>
    public bool CanFill => _model is not null;

    /// <summary>Fills a record from <paramref name="text"/> and what the person showed (<paramref name="attachments"/>)
    /// through the host's model: the model is told the fields still empty, and what it answers is shown as suggestions
    /// from elsewhere — see <see cref="LowlineEngine.Fill"/>. Nothing is asked when no field is left to fill or nothing
    /// is written or shown.</summary>
    /// <exception cref="InvalidOperationException">The host gave no model.</exception>
    public async Task<IReadOnlyList<Proposal>> FillAsync(
        LowlineScope scope,
        IReadOnlyDictionary<string, FieldValue> values,
        string text,
        IReadOnlyDictionary<string, IReadOnlyList<string>>? allowed = null,
        IReadOnlyList<LowlineAttachment>? attachments = null,
        CancellationToken cancellationToken = default)
    {
        var model = _model
            ?? throw new InvalidOperationException("Lowline has no model to fill forms with: give one with UseModel.");
        var fields = await AnswerAsync(scope, engine => engine.Describe(values, allowed), cancellationToken)
            .ConfigureAwait(false);
        if (fields.Count == 0 || (string.IsNullOrWhiteSpace(text) && (attachments is null || attachments.Count == 0)))
        {
            return [];
        }

        var request = new LowlineFillRequest(scope.Form, fields, text, values) { Attachments = attachments ?? [] };
        var answered = await model.FillAsync(request, cancellationToken).ConfigureAwait(false);
        return await AnswerAsync(scope, engine => engine.Fill(values, answered, allowed), cancellationToken)
            .ConfigureAwait(false);
    }

    /// <summary>Answers, through the host's model, the decided fields of record <paramref name="id"/> the records
    /// could not: each field a proposal left as <see cref="Abstain.NeedsJudgement"/> with something to read is put to
    /// the model with what it asked to read — one with nothing to read yet is left as it is — and the model's values are
    /// offered back — see <see cref="LowlineEngine.Offer"/>. Gives the
    /// proposals of those fields only, in the form's order; none when every field was answered from the records. Kept
    /// apart from <see cref="ProposeAsync"/>, which answers at once: a model takes longer.</summary>
    /// <exception cref="InvalidOperationException">The host gave no model.</exception>
    public async Task<IReadOnlyList<Proposal>> JudgeAsync(
        LowlineScope scope,
        string id,
        IReadOnlyDictionary<string, FieldValue> values,
        IReadOnlyDictionary<string, IReadOnlyList<string>>? allowed = null,
        CancellationToken cancellationToken = default)
    {
        var model = _model
            ?? throw new InvalidOperationException("Lowline has no model to judge with: give one with UseModel.");
        var (asking, choices) = await AnswerAsync(
            scope,
            engine => (
                engine.Propose(id, values, allowed)
                    .Where(p => p.Abstain == Abstain.NeedsJudgement && p.Asks.Count > 0)
                    .ToList(),
                engine.Describe(values, allowed).ToDictionary(f => f.Name, f => f.Choices)),
            cancellationToken).ConfigureAwait(false);
        if (asking.Count == 0)
        {
            return [];
        }

        var judged = await Task.WhenAll(asking.Select(async asked =>
        {
            var evidence = asked.Asks.Select(pair => KeyValuePair.Create(pair[0], pair[1])).ToList();
            var request = new LowlineJudgeRequest(
                scope.Form, asked.Field, choices.GetValueOrDefault(asked.Field), evidence, values);
            var ranked = await model.JudgeAsync(request, cancellationToken).ConfigureAwait(false);
            return await AnswerAsync(
                    scope, engine => engine.Offer(id, values, asked.Field, ranked, allowed) ?? asked, cancellationToken)
                .ConfigureAwait(false);
        })).ConfigureAwait(false);
        return judged;
    }

    /// <summary>Defines form <paramref name="form"/> by its definition (see <see cref="LowlineEngine.Create"/>; its
    /// <c>name</c> is set to the form's), with <paramref name="priors"/> — thresholds measured on records kept
    /// elsewhere, such as a sample shipped with the form, as <see cref="LowlineEngine.Prior"/> gives them — for its
    /// engines to answer a field with while their own thresholds for it do not stand (see
    /// <see cref="LowlineEngine.RestorePrior"/>): a form whose records are still too few suggests from them all the
    /// same. A form defined again — its choices changed, say — has each of its running
    /// engines built anew in the background from the store, with what they learned; meanwhile the engine running answers,
    /// and a save waits for the new one, which learns every record stored until it takes over.
    /// <see cref="WhenDefinedAsync"/> waits for that.</summary>
    /// <exception cref="ArgumentException">The definition is not a JSON object, or the engine refuses it — a form that
    /// does not resolve is refused here, not on each request — or a prior is not JSON of a prior's shape.</exception>
    /// <exception cref="LowlinePriorRefusedException">The form cannot take a prior; the form is left as it was.</exception>
    public void Define(string form, string definitionJson, IEnumerable<string>? priors = null) =>
        DefineChecked(form, Checked(form, definitionJson, priors));

    /// <summary>Defines form <paramref name="form"/> by a definition already checked.</summary>
    internal void DefineChecked(string form, Definition definition)
    {
        _definitions[form] = definition;
        foreach (var (scope, running) in _running.Where(r => r.Key.Form == form).ToList())
        {
            _defining[scope] = Task.Run(() => ReplaceAsync(scope, running, definition));
        }
    }

    /// <summary>Completes when the scope's engine, if being built anew for its form's latest definition, has taken over —
    /// and fails as building it did; the scope's engine is then built from the store on its next use. Completes at once
    /// when nothing is being built.</summary>
    public Task WhenDefinedAsync(LowlineScope scope) =>
        _defining.TryGetValue(scope, out var defining) ? defining : Task.CompletedTask;

    /// <summary>The definition of form <paramref name="form"/>, named for it, and its priors, once the engine takes
    /// them.</summary>
    /// <exception cref="ArgumentException">The definition is not a JSON object, or the engine refuses it, or a prior is
    /// not JSON of a prior's shape.</exception>
    /// <exception cref="LowlinePriorRefusedException">The engine refuses a prior.</exception>
    internal static Definition Checked(string form, string definitionJson, IEnumerable<string>? priors = null)
    {
        ArgumentException.ThrowIfNullOrEmpty(form);
        JsonNode? parsed;
        try
        {
            parsed = JsonNode.Parse(definitionJson);
        }
        catch (JsonException unreadable)
        {
            throw new ArgumentException(
                $"Form '{form}' is refused: its definition is not JSON ({unreadable.Message})", nameof(definitionJson),
                unreadable);
        }

        if (parsed is not JsonObject definition)
        {
            throw new ArgumentException(
                $"Form '{form}' is refused: its definition is not a JSON object.", nameof(definitionJson));
        }

        definition["name"] = form;
        var named = definition.ToJsonString();
        LowlineEngine engine;
        try
        {
            engine = LowlineEngine.Create(named);
        }
        catch (ArgumentException refused)
        {
            throw new ArgumentException($"Form '{form}' is refused: {refused.Message}", nameof(definitionJson), refused);
        }

        using (engine)
        {
            var taken = priors?.ToList() ?? [];
            foreach (var prior in taken)
            {
                if (engine.RestorePrior(prior) is { } refusal)
                {
                    throw new LowlinePriorRefusedException(
                        $"Form '{form}' is refused: its prior for field '{refusal.Field}' {Why(refusal)}.", refusal);
                }
            }

            return new Definition(named, taken);
        }
    }

    private static string Why(PriorRefusal refusal) => refusal.Kind switch
    {
        PriorRefusalKind.Scale =>
            $"was measured on score scale {refusal.Measured}, and this engine scores on {refusal.Current}",
        PriorRefusalKind.NotDecided => "is for a field the form does not decide",
        _ => $"does not fit the form ({refusal.Why})",
    };

    /// <summary>A form's definition, named for it, and the priors its engines take.</summary>
    internal sealed record Definition(string Json, IReadOnlyList<string> Priors);

    /// <summary>What to show for each decided field of record <paramref name="id"/> that is still open, given its
    /// values so far — see <see cref="LowlineEngine.Propose"/>.</summary>
    public async Task<IReadOnlyList<Proposal>> ProposeAsync(
        LowlineScope scope,
        string id,
        IReadOnlyDictionary<string, FieldValue> values,
        IReadOnlyDictionary<string, IReadOnlyList<string>>? allowed = null,
        CancellationToken cancellationToken = default)
    {
        return await AnswerAsync(scope, engine => engine.Propose(id, values, allowed), cancellationToken)
            .ConfigureAwait(false);
    }

    /// <summary>What to show for the one decided field <paramref name="field"/> of record <paramref name="id"/> while
    /// a person types <paramref name="typed"/> into it — see <see cref="LowlineEngine.ProposeField"/>.</summary>
    public async Task<Proposal?> ProposeFieldAsync(
        LowlineScope scope,
        string id,
        IReadOnlyDictionary<string, FieldValue> values,
        string field,
        string? typed = null,
        IReadOnlyDictionary<string, IReadOnlyList<string>>? allowed = null,
        CancellationToken cancellationToken = default)
    {
        return await AnswerAsync(
                scope, engine => engine.ProposeField(id, values, field, typed, allowed), cancellationToken)
            .ConfigureAwait(false);
    }

    /// <summary>Settles and stores record <paramref name="id"/> as saved — see <see cref="LowlineEngine.Settle"/>.
    /// When the thresholds no longer stand, they are chosen again on every stored record in the background — the
    /// engine answers with the ones it has meanwhile — then put in and stored; <see cref="WhenTunedAsync"/> waits for
    /// that. A host whose server is the trust boundary always gives <paramref name="attestation"/>: without it the
    /// draft's own settler, batch and checks — the client's words — go into the record as sent.</summary>
    public async Task<SettledRecord> SettleAsync(
        LowlineScope scope,
        string id,
        IReadOnlyDictionary<string, FieldValue> saved,
        Draft? draft,
        SettledBy by = SettledBy.Person,
        Attestation? attestation = null,
        CancellationToken cancellationToken = default)
    {
        var running = await StartSavingAsync(scope, cancellationToken).ConfigureAwait(false);
        SettledRecord record;
        try
        {
            record = running.Engine.Settle(id, saved, draft, by, _time.GetUtcNow(), attestation);
            await _store.AddRecordAsync(scope, record, cancellationToken).ConfigureAwait(false);
            if (!running.Engine.IsBroken && running.Engine.Stale is not null)
            {
                running.Retune(() => RetuneAsync(scope, running));
            }
        }
        finally
        {
            running.Saving.Release();
        }

        if (_sharing is { } sharing)
        {
            running.Share(_time.GetUtcNow(), stopping => ShareAsync(scope, running.Engine, sharing, stopping));
        }

        return record;
    }

    /// <summary>Hands the scope's counts to <paramref name="sharing"/>; says whether it did — not when the host keeps the
    /// scope out.</summary>
    private async Task<bool> ShareAsync(
        LowlineScope scope, LowlineEngine engine, LowlineSharing sharing, CancellationToken stopping)
    {
        if (sharing.Source(scope) is not { } source)
        {
            return false;
        }

        var records = await _store.ReadRecordsAsync(scope, stopping).ConfigureAwait(false);
        var counts = engine.Share(records.Select(r => r.Json), source, _time.GetUtcNow());
        await sharing.Receive(counts, stopping).ConfigureAwait(false);
        return true;
    }

    /// <summary>How far the scope's records have come, per decided field in the form's order — the thresholds chosen and
    /// what the replay saw at them, or how close it came — see <see cref="LowlineEngine.Report"/>. Starts the scope's
    /// engine from storage when it is not running, choosing its thresholds if none stand; empty for a form that decides
    /// nothing.</summary>
    public async Task<IReadOnlyList<FieldReport>> ReportAsync(
        LowlineScope scope, CancellationToken cancellationToken = default)
    {
        return await AnswerAsync(scope, engine => engine.Report ?? [], cancellationToken).ConfigureAwait(false);
    }

    /// <summary>The scope's settled records cut by the ISO week and form version each decision was first settled in,
    /// with each cut's usage counts — see <see cref="LowlineEngine.Aggregate"/>: what the host may send on about how its
    /// answers went, with no value, text, settler or record id in it. It names the fields and form versions, for the host's
    /// own eyes; <see cref="SharedCountsAsync"/> gives what is handed on.</summary>
    public async Task<LowlineAggregate> AggregateAsync(
        LowlineScope scope, CancellationToken cancellationToken = default)
    {
        var records = await _store.ReadRecordsAsync(scope, cancellationToken).ConfigureAwait(false);
        return await AnswerAsync(scope, engine => engine.Aggregate(records.Select(r => r.Json)), cancellationToken).ConfigureAwait(false);
    }

    /// <summary>The scope's counts as they would be handed on now as <paramref name="source"/> — see
    /// <see cref="LowlineEngine.Share"/>: for showing a person what leaves the host, or for a host that hands them on at a
    /// time of its own. Nothing is sent.</summary>
    public async Task<LowlineSharedCounts> SharedCountsAsync(
        LowlineScope scope, string source, CancellationToken cancellationToken = default)
    {
        var records = await _store.ReadRecordsAsync(scope, cancellationToken).ConfigureAwait(false);
        return await AnswerAsync(scope, engine => engine.Share(records.Select(r => r.Json), source, _time.GetUtcNow()), cancellationToken).ConfigureAwait(false);
    }

    /// <summary>Completes when the scope's counts, if being handed on after a save (<see cref="LowlineSharing"/>), were
    /// taken — and fails as that did. Completes at once when nothing is being handed on.</summary>
    public async Task WhenSharedAsync(LowlineScope scope)
    {
        if (_running.TryGetValue(scope, out var lazy) && lazy.IsValueCreated)
        {
            await (await lazy.Value.ConfigureAwait(false)).Shared.ConfigureAwait(false);
        }
    }

    /// <summary>Experimental. The decided fields whose suggestions stopped keeping their promise on the scope's settled
    /// records — see <see cref="LowlineEngine.UnkeptPromises"/>. Empty while every field keeps it. It reads every record of
    /// the scope, so ask it now and then — once a day, on a page about the form — not at every save. Suggestions go on as
    /// before; what to do about a field it names is the host's.</summary>
    public async Task<IReadOnlyList<UnkeptPromise>> UnkeptPromisesAsync(
        LowlineScope scope, CancellationToken cancellationToken = default)
    {
        var records = await _store.ReadRecordsAsync(scope, cancellationToken).ConfigureAwait(false);
        return await AnswerAsync(scope, engine => engine.UnkeptPromises(records.Select(r => r.Json)), cancellationToken).ConfigureAwait(false);
    }

    /// <summary>Experimental. How the suggestions of each decided field came back on the scope's settled records, value by
    /// settled value — see <see cref="LowlineEngine.RealizedValues"/>. It reads every record of the scope, so ask it now and
    /// then, on a page about the form, not at every save.</summary>
    public async Task<IReadOnlyList<RealizedValue>> RealizedValuesAsync(
        LowlineScope scope, CancellationToken cancellationToken = default)
    {
        var records = await _store.ReadRecordsAsync(scope, cancellationToken).ConfigureAwait(false);
        return await AnswerAsync(scope, engine => engine.RealizedValues(records.Select(r => r.Json)), cancellationToken).ConfigureAwait(false);
    }

    /// <summary>The values the scope's settled records hold for a closed choice field that are not among its choices — see
    /// <see cref="LowlineEngine.UnlistedValues"/>. It reads every record of the scope: ask it when a form's code list is
    /// revised, not at every save.</summary>
    public async Task<IReadOnlyList<UnlistedValue>> UnlistedValuesAsync(
        LowlineScope scope, CancellationToken cancellationToken = default)
    {
        var records = await _store.ReadRecordsAsync(scope, cancellationToken).ConfigureAwait(false);
        return await AnswerAsync(scope, engine => engine.UnlistedValues(records.Select(r => r.Json)), cancellationToken).ConfigureAwait(false);
    }

    /// <summary>Completes when the scope's thresholds, if being chosen again after a save, are chosen and stored — and
    /// fails as that did. Completes at once when nothing is being chosen.</summary>
    public async Task WhenTunedAsync(LowlineScope scope)
    {
        if (_running.TryGetValue(scope, out var lazy) && lazy.IsValueCreated)
        {
            await (await lazy.Value.ConfigureAwait(false)).Tuned.ConfigureAwait(false);
        }
    }

    /// <summary>Removes the scope's records settled before <paramref name="before"/> from the store, and has its
    /// engine, if running, forget them (see <see cref="LowlineEngine.Forget"/>) — choosing thresholds again in the
    /// background when the rest no longer bear them out; says how many went.</summary>
    public async Task<int> ForgetBeforeAsync(
        LowlineScope scope, DateTimeOffset before, CancellationToken cancellationToken = default)
    {
        IReadOnlyList<string> gone = [];
        await ForgettingAsync(scope, async () =>
        {
            gone = await _store.ForgetBeforeAsync(scope, before, cancellationToken).ConfigureAwait(false);
            return gone;
        }, cancellationToken).ConfigureAwait(false);
        return gone.Count;
    }

    /// <summary>Removes the scope's record <paramref name="id"/> from the store, and has its engine, if running,
    /// forget it — choosing thresholds again in the background when the rest no longer bear them out.</summary>
    public async Task<bool> ForgetAsync(LowlineScope scope, string id, CancellationToken cancellationToken = default)
    {
        var gone = false;
        await ForgettingAsync(scope, async () =>
        {
            gone = await _store.ForgetAsync(scope, id, cancellationToken).ConfigureAwait(false);
            return gone ? [id] : [];
        }, cancellationToken).ConfigureAwait(false);
        return gone;
    }

    /// <summary>Runs <paramref name="forget"/> — removing records from the store, answering their ids — between the
    /// saves to a running engine, which then forgets them. A scope whose engine is still starting starts again from the
    /// store on its next use; one not running reads the store as it is then.</summary>
    private async Task ForgettingAsync(
        LowlineScope scope, Func<Task<IReadOnlyList<string>>> forget, CancellationToken cancellationToken)
    {
        Running running;
        while (true)
        {
            if (!_running.TryGetValue(scope, out var lazy) || !lazy.IsValueCreated || !lazy.Value.IsCompletedSuccessfully)
            {
                var removed = await forget().ConfigureAwait(false);
                if (removed.Count > 0 && lazy is not null)
                {
                    Stop(scope);
                }

                return;
            }

            running = lazy.Value.Result;
            await running.Saving.WaitAsync(cancellationToken).ConfigureAwait(false);
            if (!running.Engine.IsBroken && !running.IsStopped)
            {
                break;
            }

            running.Saving.Release();
            await DiscardAsync(scope, lazy, cancellationToken).ConfigureAwait(false);
        }

        try
        {
            var gone = await forget().ConfigureAwait(false);
            if (gone.Count == 0)
            {
                return;
            }

            running.Engine.Forget(gone);
            running.ShareAgain();
            if (running.Engine.Stale is not null)
            {
                running.Retune(() => RetuneAsync(scope, running));
            }
        }
        finally
        {
            running.Saving.Release();
        }
    }

    /// <summary>The scope's engine, started from the store when it is not running — or when it is broken: the records are
    /// the store's, so building it again loses nothing.</summary>
    private async Task<Running> StartAsync(LowlineScope scope, CancellationToken cancellationToken)
    {
        while (true)
        {
            if (!_definitions.TryGetValue(scope.Form, out var definition))
            {
                throw new ArgumentException($"No form is defined as '{scope.Form}'.", nameof(scope));
            }

            var lazy = _running.GetOrAdd(scope, s => new Lazy<Task<Running>>(() => Begin(s, definition)));
            var started = lazy.Value;
            if (started.IsFaulted || started.IsCanceled)
            {
                // A start that failed (the store unreachable, say) is tried again on the next use.
                _running.TryRemove(KeyValuePair.Create(scope, lazy));
            }

            var running = await started.WaitAsync(cancellationToken).ConfigureAwait(false);
            if (!running.Engine.IsBroken)
            {
                return running;
            }

            await DiscardAsync(scope, lazy, cancellationToken).ConfigureAwait(false);
        }
    }

    /// <summary>As <see cref="StartAsync"/>, holding the engine's <see cref="Running.Saving"/>, which the caller releases. A
    /// save that waited for one that broke the engine, or while the form was defined again, goes to the engine started
    /// after.</summary>
    private async Task<Running> StartSavingAsync(LowlineScope scope, CancellationToken cancellationToken)
    {
        while (true)
        {
            if (_defining.TryGetValue(scope, out var defining) && !defining.IsCompleted)
            {
                // A value only the new definition takes is refused by the engine running.
                await ((Task)defining).ContinueWith(
                    _ => { }, cancellationToken, TaskContinuationOptions.ExecuteSynchronously, TaskScheduler.Default)
                    .ConfigureAwait(false);
                continue;
            }

            var running = await StartAsync(scope, cancellationToken).ConfigureAwait(false);
            await running.Saving.WaitAsync(cancellationToken).ConfigureAwait(false);
            if (!running.Engine.IsBroken && !running.IsStopped)
            {
                return running;
            }

            running.Saving.Release();
        }
    }

    /// <summary>Takes out a broken engine once no save is under way on it: a record being stored is in the store when the
    /// next engine reads it.</summary>
    private async Task DiscardAsync(
        LowlineScope scope, Lazy<Task<Running>> broken, CancellationToken cancellationToken)
    {
        var running = broken.Value.Result;
        await running.Saving.WaitAsync(cancellationToken).ConfigureAwait(false);
        try
        {
            if (_running.TryRemove(KeyValuePair.Create(scope, broken)))
            {
                running.Dispose();
            }
        }
        finally
        {
            running.Saving.Release();
        }
    }

    /// <summary>The scope's running engine, for a test to break.</summary>
    internal async Task<LowlineEngine> EngineAsync(LowlineScope scope) =>
        (await StartAsync(scope, CancellationToken.None).ConfigureAwait(false)).Engine;

    private async Task<Running> Begin(LowlineScope scope, Definition definition) =>
        (await BuildAsync(scope, definition).ConfigureAwait(false)).Running;

    /// <summary>An engine of <paramref name="definition"/> started from the store, with the records it learned.</summary>
    private async Task<(Running Running, IReadOnlyList<SettledRecord> Learned)> BuildAsync(
        LowlineScope scope, Definition definition)
    {
        var engine = LowlineEngine.Create(definition.Json);
        try
        {
            foreach (var prior in definition.Priors)
            {
                // Taken when the form was defined, by an engine of the same build.
                engine.RestorePrior(prior);
            }

            var records = await _store.ReadRecordsAsync(scope).ConfigureAwait(false);
            engine.Learn(records.Select(r => r.Json));
            engine.Restore(await _store.ReadTuningAsync(scope).ConfigureAwait(false));
            if (engine.Stale is not null)
            {
                // Nothing answers until thresholds are chosen, so the first start chooses them before it answers.
                var tuning = engine.Choose(records.Select(r => r.Json));
                engine.Restore(tuning);
                await _store.WriteTuningAsync(scope, tuning, CancellationToken.None).ConfigureAwait(false);
            }

            return (new Running(engine), records);
        }
        catch
        {
            engine.Dispose();
            throw;
        }
    }

    /// <summary>Builds the scope's engine anew for <paramref name="definition"/> while <paramref name="current"/> answers,
    /// then — between saves — has it learn what was stored or forgotten meanwhile and puts it in its place. One built for
    /// a definition no longer the latest is dropped: the build for the latest takes over. One that cannot be built takes
    /// the scope's engine out, to be built from the store on its next use.</summary>
    private async Task ReplaceAsync(LowlineScope scope, Lazy<Task<Running>> current, Definition definition)
    {
        Running old;
        try
        {
            old = await current.Value.ConfigureAwait(false);
        }
        catch
        {
            // It never started; the next use starts with the latest definition.
            _running.TryRemove(KeyValuePair.Create(scope, current));
            return;
        }

        (Running Running, IReadOnlyList<SettledRecord> Learned) built;
        try
        {
            built = await BuildAsync(scope, definition).ConfigureAwait(false);
        }
        catch
        {
            if (Latest(scope, definition))
            {
                await DiscardAsync(scope, current, CancellationToken.None).ConfigureAwait(false);
            }

            throw;
        }

        var next = built.Running;
        var placed = false;
        await old.Saving.WaitAsync().ConfigureAwait(false);
        try
        {
            if (!Latest(scope, definition) || old.IsStopped)
            {
                return;
            }

            var stored = await _store.ReadRecordsAsync(scope).ConfigureAwait(false);
            var learned = built.Learned.ToHashSet();
            var added = stored.Where(r => !learned.Contains(r)).ToList();
            if (added.Count > 0)
            {
                next.Engine.Learn(added.Select(r => r.Json));
            }

            var kept = stored.Select(r => r.Id).ToHashSet();
            var gone = built.Learned.Select(r => r.Id).Where(id => !kept.Contains(id)).Distinct().ToList();
            if (gone.Count > 0)
            {
                next.Engine.Forget(gone);
            }

            var lazy = new Lazy<Task<Running>>(Task.FromResult(next));
            placed = _running.TryUpdate(scope, lazy, current);
            if (!placed)
            {
                return;
            }

            old.Dispose();
            if (next.Engine.Stale is not null)
            {
                next.Retune(() => RetuneAsync(scope, next));
            }
        }
        finally
        {
            old.Saving.Release();
            if (!placed)
            {
                next.Dispose();
            }
        }
    }

    /// <summary>Whether <paramref name="definition"/> is still the latest of the scope's form.</summary>
    private bool Latest(LowlineScope scope, Definition definition) =>
        _definitions.TryGetValue(scope.Form, out var latest) && ReferenceEquals(latest, definition);

    /// <summary>What <paramref name="answer"/> gives from the scope's engine — asked again of the one that took over
    /// when the engine was taken out of use while answering.</summary>
    private async Task<T> AnswerAsync<T>(
        LowlineScope scope, Func<LowlineEngine, T> answer, CancellationToken cancellationToken)
    {
        while (true)
        {
            var running = await StartAsync(scope, cancellationToken).ConfigureAwait(false);
            try
            {
                return answer(running.Engine);
            }
            catch (ObjectDisposedException) when (running.IsStopped)
            {
            }
        }
    }

    private async Task RetuneAsync(LowlineScope scope, Running running)
    {
        var records = await _store.ReadRecordsAsync(scope).ConfigureAwait(false);
        var tuning = running.Engine.Choose(records.Select(r => r.Json));
        running.Engine.Restore(tuning);
        if (!running.IsStopped)
        {
            // An engine taken out of use — its form defined again — does not store over the one that took over.
            await _store.WriteTuningAsync(scope, tuning).ConfigureAwait(false);
        }
    }

    private void Stop(LowlineScope scope)
    {
        if (_running.TryRemove(scope, out var lazy) && lazy.IsValueCreated && lazy.Value.IsCompletedSuccessfully)
        {
            lazy.Value.Result.Dispose();
        }
    }

    /// <summary>Frees every running engine.</summary>
    public void Dispose()
    {
        foreach (var scope in _running.Keys.ToList())
        {
            Stop(scope);
        }
    }

    private sealed class Running(LowlineEngine engine) : IDisposable
    {
        private readonly Lock _gate = new();

        public LowlineEngine Engine { get; } = engine;

        /// <summary>Held by one save at a time. Not disposed with the engine: a save may still be waiting for it, and it
        /// holds nothing to free.</summary>
        public SemaphoreSlim Saving { get; } = new(1, 1);

        /// <summary>Whether the engine was taken out of use.</summary>
        public bool IsStopped => _stopping.IsCancellationRequested;

        private bool _tuning;
        private bool _again;

        /// <summary>The choice of thresholds running after a save, with any it has to run again.</summary>
        public Task Tuned { get; private set; } = Task.CompletedTask;

        /// <summary>Starts <paramref name="retune"/> on a worker. Asked while one runs, it runs once more after that one
        /// if the thresholds then still do not stand — the records saved meanwhile were not in the one running.</summary>
        public void Retune(Func<Task> retune)
        {
            lock (_gate)
            {
                if (_tuning)
                {
                    _again = true;
                    return;
                }

                _tuning = true;
                Tuned = Task.Run(() => Run(retune));
            }
        }

        private async Task Run(Func<Task> retune)
        {
            try
            {
                while (true)
                {
                    await retune().ConfigureAwait(false);
                    lock (_gate)
                    {
                        var again = _again && Engine.Stale is not null;
                        _again = false;
                        if (!again)
                        {
                            _tuning = false;
                            return;
                        }
                    }
                }
            }
            catch
            {
                lock (_gate)
                {
                    _tuning = false;
                    _again = false;
                }

                throw;
            }
        }

        private readonly CancellationTokenSource _stopping = new();
        private bool _sharing;
        private long? _sharedIn;
        private int _forgotten;
        private DateTimeOffset _shareFrom = DateTimeOffset.MinValue;

        /// <summary>The handing on of the counts running after a save.</summary>
        public Task Shared { get; private set; } = Task.CompletedTask;

        /// <summary>Starts <paramref name="share"/> on a worker when the counts were not handed on yet in the week of
        /// <paramref name="now"/> — not while one runs, and not soon after one failed.</summary>
        public void Share(DateTimeOffset now, Func<CancellationToken, Task<bool>> share)
        {
            // Weeks from Monday, UTC: day 0 of DateTime is a Monday.
            var week = now.UtcTicks / TimeSpan.TicksPerDay / 7;
            lock (_gate)
            {
                if (_sharing || _sharedIn == week || now < _shareFrom || _stopping.IsCancellationRequested)
                {
                    return;
                }

                _sharing = true;
                var forgotten = _forgotten;
                Shared = Task.Run(() => HandOn(week, forgotten, now, share));
            }
        }

        /// <summary>Records were forgotten: the counts handed on this week no longer say what the records do.</summary>
        public void ShareAgain()
        {
            lock (_gate)
            {
                _forgotten++;
                _sharedIn = null;
            }
        }

        private async Task HandOn(long week, int forgotten, DateTimeOffset now, Func<CancellationToken, Task<bool>> share)
        {
            try
            {
                var shared = await share(_stopping.Token).ConfigureAwait(false);
                lock (_gate)
                {
                    _sharing = false;
                    if (shared && forgotten == _forgotten)
                    {
                        _sharedIn = week;
                    }
                }
            }
            catch
            {
                lock (_gate)
                {
                    _sharing = false;
                    _shareFrom = now + LowlineSharing.RetryAfter;
                }

                throw;
            }
        }

        public void Dispose()
        {
            Task shared;
            lock (_gate)
            {
                _stopping.Cancel();
                shared = Shared;
            }

            Task.WhenAll(Tuned, shared).ContinueWith(
                _ => Engine.Dispose(),
                CancellationToken.None,
                TaskContinuationOptions.ExecuteSynchronously,
                TaskScheduler.Default);
        }
    }
}
