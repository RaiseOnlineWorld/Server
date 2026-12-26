using System.Text.RegularExpressions;
using CUE4Parse.UE4.Assets.Exports;
using Newtonsoft.Json;

namespace RoUexport;

/// <summary>
/// The package selections of the snapshot files and the generic <c>{path, exports}</c> writer
/// (the record shape of the prototype exporters, read by <c>pak_datatable</c>, <c>quest_asset</c>
/// and <c>pak_data_asset</c>).
/// </summary>
internal static partial class PackageExport
{
    /// <summary>Paths of the pak DataTables (prototype <c>export_pak_databases.py</c>, case-insensitive).</summary>
    [GeneratedRegex("Content/MMO/DataTables/", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    public static partial Regex DataTables();

    /// <summary>Paths of the MonsterInfoDb package folder (prototype <c>export_pak_databases.py</c>).</summary>
    [GeneratedRegex("Content/MMO/Database/", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    public static partial Regex Database();

    /// <summary>
    /// Data assets of group 14i (docs/data/profession-sources.md section 2) and of the upgrade tables
    /// (docs/phase-4/upgrade-tables.md section 4): rewindable recipes, cross exchange groups, item recovery;
    /// the spin board groups and the collection race assets (docs/phase-7/client-event-assets.md).
    /// </summary>
    [GeneratedRegex(@"^RiseOnline/Content/MMO/(MMOObje/(Exchanging|CareerDatabase|NonCareerDatabase|FishSystem|MineObjects)/|MMOObje/[^/]+\.uasset$|Dismantle/|DataTables/(Crafting|DismantleSystem|Gathering)/|RewindableConversion/|Blueprints/UserInterface/Emre/(ItemChangerModule/ItemChangeGroups|ItemRecoverModule|SpinBoard/SpinGroupInfo|CollectionRace/CRAssets)/)", RegexOptions.CultureInvariant)]
    public static partial Regex DataAssets();

    /// <summary>
    /// Every level package (docs/data/level-export.md section 2), and `Bdv_MapV001` wherever it is stored: the level
    /// of zone 15000 "Land of Despair" (`DT_DungeonInfoDB`, RE 4290f1cee), which no export under `Maps/` holds.
    /// </summary>
    [GeneratedRegex(@"^RiseOnline/Content/(Maps/.*|(.*/)?Bdv_MapV001)\.umap$", RegexOptions.CultureInvariant)]
    public static partial Regex Levels();

    public const string DefaultGameIni = "RiseOnline/Config/DefaultGame.ini";

    /// <summary>Quest assets and quest DataTables (prototype <c>cue4parse-quests</c>).</summary>
    public static bool IsQuestPackage(string path)
    {
        var l = path.ToLowerInvariant();
        return l.EndsWith(".uasset", StringComparison.Ordinal)
            && (l.Contains("/mmo/quests/", StringComparison.Ordinal) || l.Contains("/mmo/datatables/quest/", StringComparison.Ordinal) || l.Contains("skillquest", StringComparison.Ordinal));
    }

    /// <summary>World map data assets (prototype <c>cue4parse-worldmap</c>).</summary>
    public static bool IsWorldMapPackage(string path)
    {
        var l = path.ToLowerInvariant();
        return l.EndsWith(".uasset", StringComparison.Ordinal) && l.Contains("worldmapsystem/", StringComparison.Ordinal) && l.Contains("/generated/da_worldmap_", StringComparison.Ordinal);
    }

    public static bool IsUasset(string path) => path.EndsWith(".uasset", StringComparison.OrdinalIgnoreCase);

    /// <summary>
    /// Writes one <c>{path, exports}</c> line per selected package, paths in ordinal order. A package
    /// that fails to load stops the export (the importer rejects error records anyway).
    /// </summary>
    public static (FileSummary Summary, List<string> Lines) Write(PinnedProvider pp, IEnumerable<string> paths, string file, string relative, Action<string> log, bool keepLines = false)
    {
        var selected = paths.ToList();
        var lines = new List<string>();
        using var w = new JsonlWriter(file);
        foreach (var path in selected)
        {
            var line = Serialize(pp, path);
            w.WriteLine(line);
            if (keepLines)
            {
                lines.Add(line);
            }
        }

        var summary = w.Finish(relative);
        log($"{relative}: {summary.Rows} packages");
        return (summary, lines);
    }

    public static string Serialize(PinnedProvider pp, string path)
    {
        try
        {
            var pkg = pp.LoadPackage(path);
            var exports = pkg.GetExports().ToList();
            return JsonConvert.SerializeObject(new { path, exports }, Json.ExportSettings);
        }
        catch (ExportException)
        {
            throw;
        }
        catch (Exception e)
        {
            throw new ExportException($"cannot export {path}: {e.GetType().Name}: {e.Message}", e);
        }
    }

    internal static string Serialize(UObject obj) => JsonConvert.SerializeObject(obj, Json.ExportSettings);
}
