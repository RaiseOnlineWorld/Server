using System.Text.RegularExpressions;

namespace RoUexport.Kismet;

/// <summary>
/// The <c>list</c> and <c>export</c> commands (docs/tools/ro-uexport.md section 12): the paths a pattern matches, and the
/// <c>{path, exports}</c> records of the packages it matches. Ports of the prototype's <c>cue4parse-export list</c> and
/// <c>export</c> modes for research; the snapshot files keep their fixed selections (section 4).
/// </summary>
internal static class MatchedExport
{
    public const string ListFile = "filelist.txt";
    public const string ExportFile = "export.jsonl";

    /// <summary>Every path (any file type) the pattern matches, in the given (ordinal) order.</summary>
    public static List<string> SelectAll(IEnumerable<string> paths, Regex pattern) => paths.Where(p => pattern.IsMatch(p)).ToList();

    /// <summary>The file list text: one path per line, LF.</summary>
    public static string ListText(IEnumerable<string> paths) => string.Concat(paths.Select(p => p + "\n"));

    /// <summary>Writes <see cref="ListFile"/>; returns its summary.</summary>
    public static FileSummary List(PinnedProvider pp, Regex pattern, string outDir, Action<string> log)
    {
        var paths = SelectAll(pp.Paths, pattern);
        if (paths.Count == 0)
        {
            throw new ExportException("list: no path matches --match");
        }

        using var w = new JsonlWriter(Path.Combine(outDir, ListFile));
        w.WriteRaw(ListText(paths));
        var summary = w.Finish(ListFile, paths.Count);
        log($"list: {paths.Count} paths -> {ListFile}");
        return summary;
    }

    /// <summary>Writes <see cref="ExportFile"/> (one <c>{path, exports}</c> line per matched package); a failing package stops the run.</summary>
    public static FileSummary Export(PinnedProvider pp, Regex pattern, string outDir, Action<string> log)
    {
        var paths = KismetExporter.Select(pp.Paths, pattern);
        if (paths.Count == 0)
        {
            throw new ExportException("export: no .uasset or .umap path matches --match");
        }

        return PackageExport.Write(pp, paths, Path.Combine(outDir, ExportFile), ExportFile, log).Summary;
    }
}
