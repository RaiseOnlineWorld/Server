namespace RoUexport;

/// <summary>
/// Determinism check: two complete exports into two directories must give byte-identical files.
/// </summary>
internal static class SelfTest
{
    public sealed record FileComparison(string Path, string? ShaA, string? ShaB)
    {
        public bool Same => ShaA is not null && string.Equals(ShaA, ShaB, StringComparison.Ordinal);
    }

    public sealed record Result(IReadOnlyList<FileComparison> Files)
    {
        public IReadOnlyList<string> Mismatches => Files.Where(f => !f.Same).Select(f => f.Path).ToList();

        /// <summary>True only when at least one file was compared (vacuum guard) and all are equal.</summary>
        public bool Identical => Files.Count > 0 && Files.All(f => f.Same);
    }

    /// <summary>Compares every file of both trees by SHA-256; paths are relative, with '/', ordinal order.</summary>
    public static Result Compare(string dirA, string dirB) => Compare(dirA, dirB, expected: null);

    /// <summary>
    /// As <see cref="Compare(string, string)"/>; with <paramref name="expected"/>, both trees must hold exactly
    /// these files: a missing expected file or an unexpected file is a mismatch.
    /// </summary>
    public static Result Compare(string dirA, string dirB, IReadOnlyCollection<string>? expected)
    {
        var a = HashTree(dirA);
        var b = HashTree(dirB);
        var all = a.Keys.Union(b.Keys, StringComparer.Ordinal).Union(expected ?? Array.Empty<string>(), StringComparer.Ordinal).Order(StringComparer.Ordinal);
        var allowed = expected is null ? null : new HashSet<string>(expected, StringComparer.Ordinal);
        return new Result(all.Select(p => allowed is null || allowed.Contains(p)
            ? new FileComparison(p, a.GetValueOrDefault(p), b.GetValueOrDefault(p))
            : new FileComparison(p, null, null)).ToList());
    }

    private static Dictionary<string, string> HashTree(string root)
    {
        var result = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (var file in Directory.EnumerateFiles(root, "*", SearchOption.AllDirectories))
        {
            var rel = Path.GetRelativePath(root, file).Replace('\\', '/');
            result[rel] = Hashing.Sha256File(file);
        }

        return result;
    }
}
