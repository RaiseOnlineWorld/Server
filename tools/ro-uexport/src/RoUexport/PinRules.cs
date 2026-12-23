using System.Text.RegularExpressions;

namespace RoUexport;

/// <summary>One copy of a virtual path in one mounted container.</summary>
internal sealed record PinCopy(string Container, long Size);

/// <summary>The copy chosen for a path and the copies of its tier that must be byte-identical.</summary>
internal sealed record PinChoice(int Chosen, int Tier, IReadOnlyList<int> TierCopies);

/// <summary>
/// The pinning rule of docs/data/profession-sources.md section 2a: every path resolves to one copy,
/// the highest patch tier first (<c>_N_P</c> containers over base containers), then the container
/// file name in ordinal order; every copy of the chosen tier must have the same size and SHA-256,
/// otherwise the export stops.
/// </summary>
internal static partial class PinRules
{
    [GeneratedRegex(@"_(\d+)_P\.[A-Za-z]+$", RegexOptions.CultureInvariant)]
    private static partial Regex PatchSuffix();

    /// <summary>0 for a base container, N+1 for a <c>_N_P</c> patch container.</summary>
    public static int Tier(string container)
    {
        var m = PatchSuffix().Match(container);
        return m.Success && int.TryParse(m.Groups[1].ValueSpan, out var n) ? n + 1 : 0;
    }

    public static PinChoice Choose(string path, IReadOnlyList<PinCopy> copies)
    {
        if (copies.Count == 0)
        {
            throw new ExportException($"pinning: no copy of {path}");
        }

        var tier = copies.Max(c => Tier(c.Container));
        var inTier = Enumerable.Range(0, copies.Count)
            .Where(i => Tier(copies[i].Container) == tier)
            .OrderBy(i => copies[i].Container, StringComparer.Ordinal)
            .ToList();
        var size = copies[inTier[0]].Size;
        var differing = inTier.FirstOrDefault(i => copies[i].Size != size, -1);
        if (differing >= 0)
        {
            throw new ExportException(
                $"pinning: copies of {path} in tier {tier} differ in size ({copies[inTier[0]].Container} {size} bytes, {copies[differing].Container} {copies[differing].Size} bytes)");
        }

        return new PinChoice(inTier[0], tier, inTier);
    }

    public static void CheckHashes(string path, IReadOnlyList<string> sha256)
    {
        if (sha256.Any(h => !string.Equals(h, sha256[0], StringComparison.Ordinal)))
        {
            throw new ExportException($"pinning: copies of {path} in the chosen tier differ in SHA-256");
        }
    }
}
