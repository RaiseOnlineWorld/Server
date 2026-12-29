using CUE4Parse.UE4.Localization;
using CUE4Parse.UE4.Readers;
using Newtonsoft.Json;

namespace RoUexport.Locres;

/// <summary>
/// The client's game text (P9-459, docs/tools/ro-uexport.md section 13): every <c>.locres</c> file of the provider
/// whose path holds <c>only</c> (all without it), as <c>{file: {namespace: {key: text}}}</c>, every level sorted
/// ordinally so that two runs give the same bytes. A file that does not read stops the run: no text is left out
/// silently.
/// </summary>
internal static class LocresExporter
{
    /// <summary>The file the command writes in its output directory.</summary>
    public const string OutputFile = "locres.json";

    /// <summary>Exports the text into <c>outDir</c>; the number of files and of strings.</summary>
    public static (int Files, int Strings) Run(PinnedProvider pp, string outDir, string? only, Action<string> log)
    {
        var result = new SortedDictionary<string, SortedDictionary<string, SortedDictionary<string, string>>>(StringComparer.Ordinal);
        var strings = 0;
        var paths = pp.Provider.Files.Keys
            .Where(path => path.EndsWith(".locres", StringComparison.OrdinalIgnoreCase))
            .Where(path => only is null || path.Contains(only, StringComparison.Ordinal))
            .Order(StringComparer.Ordinal)
            .ToList();
        if (paths.Count == 0)
        {
            throw new ExportException(only is null ? "the client holds no .locres file" : $"no .locres file matches {only}");
        }

        foreach (var path in paths)
        {
            var bytes = pp.Provider.SaveAsset(path);
            var locres = new FTextLocalizationResource(new FByteArchive(path, bytes));
            var file = new SortedDictionary<string, SortedDictionary<string, string>>(StringComparer.Ordinal);
            foreach (var space in locres.Entries)
            {
                var texts = new SortedDictionary<string, string>(StringComparer.Ordinal);
                foreach (var entry in space.Value)
                {
                    texts[entry.Key.Str ?? string.Empty] = entry.Value.LocalizedString ?? string.Empty;
                }

                file[space.Key.Str ?? string.Empty] = texts;
                strings += texts.Count;
            }

            result[path] = file;
            log($"{path}: {file.Values.Sum(texts => texts.Count)} strings");
        }

        Directory.CreateDirectory(outDir);
        File.WriteAllText(Path.Combine(outDir, OutputFile), JsonConvert.SerializeObject(result, Formatting.Indented) + "\n");
        return (paths.Count, strings);
    }
}
