namespace Lowline;

/// <summary>Where a host hands on how its suggestions went, once for each week that is over
/// (<see cref="LowlineSharedCounts"/>). Nothing is handed on unless the host gives this, and the engine opens no
/// connection of its own: <paramref name="receive"/> is the host's, and what it does with the counts is too.</summary>
/// <param name="source">What to call a form's memory space to whoever receives its counts — best a string that means
/// nothing elsewhere, and a different one for each scope; <c>null</c> for a scope whose counts are not handed on. Asked
/// each time, so a scope can be turned on and off while the host runs.</param>
/// <param name="receive">Takes the counts. They are whole: they take the place of the ones before them from the same
/// source. It may be handed the same counts again — after a restart, or when it failed.</param>
/// <remarks>The first save of a scope after a week ends, or after the host starts, hands its counts on in the background;
/// a save neither waits for it nor fails by it. When it fails, the first save an hour or more later tries again. Nothing
/// is stored about what was handed on.</remarks>
public sealed class LowlineSharing(
    Func<LowlineScope, string?> source, Func<LowlineSharedCounts, CancellationToken, Task> receive)
{
    internal static readonly TimeSpan RetryAfter = TimeSpan.FromHours(1);

    internal Func<LowlineScope, string?> Source { get; } = source ?? throw new ArgumentNullException(nameof(source));

    internal Func<LowlineSharedCounts, CancellationToken, Task> Receive { get; } =
        receive ?? throw new ArgumentNullException(nameof(receive));
}
