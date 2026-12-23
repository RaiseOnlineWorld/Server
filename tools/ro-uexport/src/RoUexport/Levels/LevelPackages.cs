using CUE4Parse.UE4.Assets;
using Newtonsoft.Json.Linq;

namespace RoUexport.Levels;

/// <summary>
/// The packages of a level. Since client 17.0.0 the large maps are World Partition levels: the cook puts the
/// spatially loaded actors into one package per cell, <c>&lt;level&gt;/_Generated_/&lt;cell&gt;.umap</c>, and leaves the
/// always loaded ones (spawners, gathering nodes, gates, start points, the landscape, the navmesh) in the level's
/// own package. The server streaming of these maps is off, so the official server has every cell loaded: a level
/// is its own package and all its cells together (docs/tools/ro-uexport.md section 4d).
/// </summary>
internal static class LevelPackages
{
    private const string Extension = ".umap";
    private const string CellFolder = "/_Generated_/";
    private const string ContentPrefix = "RiseOnline/Content/";

    /// <summary>Whether a level package is a cell of another level, not a level of its own.</summary>
    public static bool IsCell(string path) => path.Contains(CellFolder, StringComparison.Ordinal);

    /// <summary>The cell packages of a level, ordinal order; empty for a level without World Partition.</summary>
    public static IReadOnlyList<string> Cells(IEnumerable<string> paths, string level)
    {
        if (!level.EndsWith(Extension, StringComparison.Ordinal))
        {
            throw new ExportException($"{level} is not a level package");
        }

        var folder = level[..^Extension.Length] + CellFolder;
        return paths.Where(p => p.StartsWith(folder, StringComparison.Ordinal) && p.EndsWith(Extension, StringComparison.Ordinal))
            .Order(StringComparer.Ordinal)
            .ToList();
    }

    /// <summary>The names of the export classes of a package, without reading the exports.</summary>
    public static IEnumerable<string> ClassNames(IPackage package) =>
        package is IoPackage io
            ? io.ExportMap.Select(e => io.ResolveObjectIndex(e.ClassIndex)?.Name.Text ?? "None")
            : throw new ExportException($"{package.Name} is not an IoStore package");

    /// <summary>
    /// Refuses a level whose cells hold one of <paramref name="classes"/>: the caller reads those from the level's own
    /// package only, and a part in a cell would be missing without a word.
    /// </summary>
    public static void RefuseInCells(PinnedProvider pp, string level, IReadOnlySet<string> classes)
    {
        foreach (var cell in Cells(pp.Paths, level))
        {
            var found = ClassNames(pp.LoadPackage(cell)).FirstOrDefault(classes.Contains);
            if (found is not null)
            {
                throw new ExportException($"{level}: the cell {cell} holds a {found}, which is read from the level package only");
            }
        }
    }

    /// <summary>The object path of a package, <c>/Game/Maps/Dorion/L_Dorion</c>.</summary>
    public static string GamePath(string path) =>
        path.StartsWith(ContentPrefix, StringComparison.Ordinal) && path.EndsWith(Extension, StringComparison.Ordinal)
            ? "/Game/" + path[ContentPrefix.Length..^Extension.Length]
            : throw new ExportException($"{path} is not a level package under {ContentPrefix}");

    /// <summary>
    /// Rewrites the object paths into <paramref name="cells"/> (cell object path to the index its export 0 has in the
    /// joined level) as paths into the level: <c>/Game/…/_Generated_/X.12</c> becomes <c>/Game/…/L_Dorion.10945</c>.
    /// </summary>
    public static void JoinReferences(JToken token, string level, IReadOnlyDictionary<string, int> cells)
    {
        foreach (var value in token.SelectTokens("$..ObjectPath").OfType<JValue>().ToList())
        {
            if (value.Value is not string text)
            {
                continue;
            }

            var dot = text.LastIndexOf('.');
            if (dot > 0
                && cells.TryGetValue(text[..dot], out var first)
                && int.TryParse(text.AsSpan(dot + 1), System.Globalization.NumberStyles.None, System.Globalization.CultureInfo.InvariantCulture, out var index))
            {
                value.Value = string.Create(System.Globalization.CultureInfo.InvariantCulture, $"{level}.{first + index}");
            }
        }
    }
}
