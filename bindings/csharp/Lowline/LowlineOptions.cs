namespace Lowline;

/// <summary>What a host's forms run on: the store their records are kept in, and the forms themselves.</summary>
public class LowlineOptions
{
    private readonly Dictionary<string, LowlineForms.Definition> _definitions = [];

    /// <summary>The store the settled records and the tuning are kept in.</summary>
    public ILowlineStore? Store { get; set; }

    /// <summary>The host's model, which fills a form from what a person wrote; filling is off without one.</summary>
    public ILowlineModel? Model { get; set; }

    /// <summary>Where the host hands on how its suggestions went; nothing is handed on without one.</summary>
    public LowlineSharing? Sharing { get; set; }

    /// <summary>The forms defined so far, by name.</summary>
    public IReadOnlyDictionary<string, string> Forms => _definitions.ToDictionary(d => d.Key, d => d.Value.Json);

    /// <summary>Keeps the records in <paramref name="store"/>.</summary>
    public LowlineOptions UseStore(ILowlineStore store)
    {
        ArgumentNullException.ThrowIfNull(store);
        Store = store;
        return this;
    }

    /// <summary>Fills forms from what a person wrote through <paramref name="model"/>.</summary>
    public LowlineOptions UseModel(ILowlineModel model)
    {
        ArgumentNullException.ThrowIfNull(model);
        Model = model;
        return this;
    }

    /// <summary>Hands on how the suggestions went, once for each week that is over, to <paramref name="receive"/> — see
    /// <see cref="LowlineSharing"/>. <paramref name="source"/> names each scope to whoever receives its counts, or keeps it
    /// out with <c>null</c>.</summary>
    public LowlineOptions ShareCounts(
        Func<LowlineScope, string?> source, Func<LowlineSharedCounts, CancellationToken, Task> receive)
    {
        Sharing = new LowlineSharing(source, receive);
        return this;
    }

    /// <summary>Defines form <paramref name="name"/>, with <paramref name="priors"/> to answer from until its own
    /// records choose thresholds — see <see cref="LowlineForms.Define"/>. A definition or prior the engine refuses is
    /// refused here, so a host whose forms do not resolve fails as it starts.</summary>
    /// <exception cref="ArgumentException">The definition is not a JSON object, or the engine refuses it, or a prior is
    /// not JSON of a prior's shape.</exception>
    /// <exception cref="LowlinePriorRefusedException">The engine refuses a prior.</exception>
    public LowlineOptions Form(string name, string definitionJson, IEnumerable<string>? priors = null)
    {
        ArgumentException.ThrowIfNullOrEmpty(name);
        ArgumentException.ThrowIfNullOrEmpty(definitionJson);
        _definitions[name] = LowlineForms.Checked(name, definitionJson, priors);
        return this;
    }

    /// <summary>The forms these options describe, over their store.</summary>
    /// <exception cref="InvalidOperationException">No store was given.</exception>
    public LowlineForms Build(TimeProvider? time = null)
    {
        var forms = new LowlineForms(
            Store ?? throw new InvalidOperationException(
                "Lowline has no store to keep its records in: give one with UseStore, or UseSqlite from Lowline.Sqlite."),
            time,
            Model,
            Sharing);
        foreach (var (name, definition) in _definitions)
        {
            forms.DefineChecked(name, definition);
        }

        return forms;
    }
}
