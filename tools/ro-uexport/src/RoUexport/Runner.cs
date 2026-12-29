using Newtonsoft.Json.Linq;
using RoUexport.Derived;
using RoUexport.Levels;

namespace RoUexport;

/// <summary>The export steps and the files they write (paths relative to the output directory, as in the build snapshot).</summary>
internal sealed class Runner
{
    public const string DataTablesFile = "data/database/pak_mmo_datatables.jsonl";
    public const string DatabaseFile = "data/database/pak_mmo_database.jsonl";
    public const string MonsterInfoFile = "data/database/monster-info.jsonl";
    public const string QuestsFile = "data/quests/pak_quest_assets.jsonl";
    public const string WorldMapAssetsFile = "data/worldmap/pak_worldmap_assets.jsonl";
    public const string WorldMapPoisFile = "data/worldmap/worldmap-pois.jsonl";
    public const string WorldMapMapsFile = "data/worldmap/worldmap-maps.json";
    public const string DataAssetsFile = "data/assets/pak_data_assets.jsonl";
    public const string LevelActorsFile = "data/levels/level-actors.jsonl";
    public const string DefaultGameIniFile = "data/levels/DefaultGame.ini";
    public const string ReportFile = "ro-uexport-report.json";

    public static readonly string[] Steps = { "datatables", "worldmap", "database", "quests", "assets", "levels" };

    /// <summary>The files a complete export (<c>all</c>) writes.</summary>
    public static readonly IReadOnlyList<string> AllFiles = new[]
    {
        DataAssetsFile, MonsterInfoFile, DatabaseFile, DataTablesFile, DefaultGameIniFile, LevelActorsFile,
        QuestsFile, WorldMapAssetsFile, WorldMapMapsFile, WorldMapPoisFile, ReportFile,
    }.Order(StringComparer.Ordinal).ToArray();

    private readonly PinnedProvider _pp;
    private readonly string _out;
    private readonly string _build;
    private readonly string _nativeDefaultsFile;
    private readonly Action<string> _log;
    private readonly List<FileSummary> _files = new();
    private readonly JObject _counts = new();
    private List<JObject>? _poiRows;

    public Runner(PinnedProvider pp, string outDir, string build, string nativeDefaultsFile, Action<string> log)
    {
        _pp = pp;
        _out = outDir;
        _build = build;
        _nativeDefaultsFile = nativeDefaultsFile;
        _log = log;
    }

    /// <summary>Runs the given steps (in the fixed step order; <c>database</c> needs <c>worldmap</c>) and writes the report.</summary>
    public void Run(IReadOnlyCollection<string> steps)
    {
        // A report marks a finished run: remove an old one first, so a failed or partial run never
        // leaves a report that lists files it did not write.
        var report = Full(ReportFile);
        if (File.Exists(report))
        {
            File.Delete(report);
        }

        var wanted = new HashSet<string>(steps, StringComparer.Ordinal);
        if (wanted.Contains("database"))
        {
            wanted.Add("worldmap");
        }

        foreach (var step in Steps.Where(wanted.Contains))
        {
            switch (step)
            {
                case "datatables":
                    Packages(DataTablesFile, p => PackageExport.IsUasset(p) && PackageExport.DataTables().IsMatch(p), "pakDataTablePackages");
                    break;
                case "worldmap":
                    WorldMapStep();
                    break;
                case "database":
                    DatabaseStep();
                    break;
                case "quests":
                    Packages(QuestsFile, PackageExport.IsQuestPackage, "questPackages");
                    break;
                case "assets":
                    AssetsStep();
                    break;
                case "levels":
                    LevelsStep();
                    break;
            }
        }

        WriteReport(wanted);
    }

    private string Full(string relative) => Path.Combine(_out, relative.Replace('/', Path.DirectorySeparatorChar));

    private List<string> Select(Func<string, bool> filter) => _pp.Paths.Where(filter).ToList();

    private List<string> Packages(string relative, Func<string, bool> filter, string countKey, bool keepLines = false)
    {
        var paths = Select(filter);
        if (paths.Count == 0)
        {
            throw new ExportException($"{relative}: no package matched");
        }

        var (summary, lines) = PackageExport.Write(_pp, paths, Full(relative), relative, _log, keepLines);
        _files.Add(summary);
        _counts[countKey] = summary.Rows;
        return lines;
    }

    private void WorldMapStep()
    {
        var lines = Packages(WorldMapAssetsFile, PackageExport.IsWorldMapPackage, "worldMapPackages", keepLines: true);
        var result = WorldMap.Build(lines.Select(Json.Parse));
        using (var w = new JsonlWriter(Full(WorldMapPoisFile)))
        {
            foreach (var row in result.Rows)
            {
                w.WriteLine(Json.Compact(row));
            }

            _files.Add(w.Finish(WorldMapPoisFile));
        }

        _files.Add(Json.WriteIndentedDocument(Full(WorldMapMapsFile), WorldMapMapsFile, result.Maps));
        _poiRows = result.Rows.ToList();
        _counts["worldMapMaps"] = result.Maps.Count;
        _counts["worldMapPois"] = result.Rows.Count;
        var layers = new JObject();
        foreach (var g in result.Rows.GroupBy(r => (string?)r["layer"] ?? string.Empty).OrderBy(g => g.Key, StringComparer.Ordinal))
        {
            layers[g.Key] = g.Count();
        }

        _counts["worldMapPoisPerLayer"] = layers;
        _log($"{WorldMapPoisFile}: {result.Rows.Count} rows, {result.Maps.Count} maps");
    }

    private void DatabaseStep()
    {
        var lines = Packages(DatabaseFile, p => PackageExport.IsUasset(p) && PackageExport.Database().IsMatch(p), "databasePackages", keepLines: true);
        var monster = lines.Select(Json.Parse).LastOrDefault(r => ((string?)r["path"] ?? string.Empty).EndsWith(MonsterInfo.PackageSuffix, StringComparison.Ordinal))
            ?? throw new ExportException("MonsterInfoDb not found under Content/MMO/Database/");
        var rows = MonsterInfo.Build(monster, _poiRows ?? throw new ExportException("world map rows missing"));
        using var w = new JsonlWriter(Full(MonsterInfoFile));
        foreach (var row in rows)
        {
            w.WriteLine(Json.Compact(row));
        }

        _files.Add(w.Finish(MonsterInfoFile));
        _counts["monsterInfoRows"] = rows.Count;
        _log($"{MonsterInfoFile}: {rows.Count} rows");
    }

    private void AssetsStep()
    {
        var lines = Packages(DataAssetsFile, p => PackageExport.IsUasset(p) && PackageExport.DataAssets().IsMatch(p), "dataAssetPackages", keepLines: true);
        var perType = new SortedDictionary<string, long>(StringComparer.Ordinal);
        foreach (var line in lines)
        {
            foreach (var e in Json.Parse(line)["exports"] ?? new JArray())
            {
                var t = (string?)e["Type"] ?? "None";
                perType[t] = perType.GetValueOrDefault(t) + 1;
            }
        }

        var obj = new JObject();
        foreach (var (k, v) in perType)
        {
            obj[k] = v;
        }

        _counts["dataAssetExportsPerType"] = obj;
    }

    private void LevelsStep()
    {
        var native = NativeDefaults.Load(_nativeDefaultsFile);
        var exporter = new LevelExporter(_pp, native);
        var levels = Select(PackageExport.Levels().IsMatch).Where(p => p.EndsWith(".umap", StringComparison.Ordinal) && !LevelPackages.IsCell(p)).ToList();
        if (levels.Count == 0)
        {
            throw new ExportException("no level package matched");
        }

        using (var w = new JsonlWriter(Full(LevelActorsFile)))
        {
            var n = 0;
            var cellCounts = new JObject();
            foreach (var level in levels)
            {
                n++;
                JObject? line;
                var cells = LevelPackages.Cells(_pp.Paths, level);
                if (cells.Count > 0)
                {
                    cellCounts[level] = cells.Count;
                }

                try
                {
                    line = exporter.ExportLevel(level, cells);
                }
                catch (ExportException)
                {
                    throw;
                }
                catch (Exception e)
                {
                    throw new ExportException($"cannot export level {level}: {e.GetType().Name}: {e.Message}", e);
                }

                if (line is not null)
                {
                    w.WriteLine(Json.Compact(line));
                }

                _log($"level {n}/{levels.Count} {level}: {(line is null ? 0 : ((JArray)line["exports"]!).Count)} exports");
            }

            _counts["levelCellPackages"] = cellCounts;
            var unmatched = LevelClasses.Unmatched(exporter.MatchedPatterns);
            if (unmatched.Count > 0)
            {
                throw new ExportException($"no placed actor of the mapped classes {string.Join(", ", unmatched)} (a client patch removed or renamed them?)");
            }

            if (exporter.ActorsWithoutRoot.Count > 0)
            {
                throw new ExportException($"{exporter.ActorsWithoutRoot.Count} placed actors lost their root component: the usmap does not fit their native class (docs/tools/ro-uexport.md section 5a): {string.Join(", ", exporter.ActorsWithoutRoot.Take(5))}");
            }

            exporter.AddRuntimeClassDefaults(LevelClasses.RuntimeClassAssets);
            foreach (var line in exporter.ClassDefaultLines())
            {
                w.WriteLine(Json.Compact(line));
            }

            _files.Add(w.Finish(LevelActorsFile));
        }

        using (var w = new JsonlWriter(Full(DefaultGameIniFile)))
        {
            var bytes = _pp.ReadBytes(PackageExport.DefaultGameIni);
            w.WriteBytes(bytes);
            const byte lineFeed = 0x0A;
            _files.Add(w.Finish(DefaultGameIniFile, rows: bytes.Count(b => b == lineFeed)));
        }

        _counts["levelPackages"] = levels.Count;
        _counts["levelExports"] = exporter.ExportsWritten;
        _counts["levelActorsPerClass"] = ToJson(exporter.ClassCounts);
        var perLevel = new JObject();
        foreach (var (level, counts) in exporter.ClassCountsPerLevel)
        {
            perLevel[level] = ToJson(counts);
        }

        _counts["levelActorsPerLevel"] = perLevel;
        var placedPerLevel = new JObject();
        foreach (var (level, counts) in exporter.PlacedClassCountsPerLevel)
        {
            placedPerLevel[level] = ToJson(counts);
        }

        _counts["placedClassesPerLevel"] = placedPerLevel;
        _counts["resolvedPropertiesPerStep"] = ToJson(exporter.StepCounts);
        _counts["missingNativeDefaults"] = ToJson(exporter.MissingNativeDefaults);
        _counts["suspiciousDecodes"] = new JArray(exporter.SuspiciousExports);
        _counts["blueprintMembersWithoutDefault"] = new JArray(exporter.BlueprintMembersWithoutDefault);
        _counts["nativeMembersWithoutDefault"] = new JArray(exporter.NativeMembersWithoutDefault);
        _counts["nativeDefaultValuesByStatus"] = ToJson(exporter.NativeValuesByStatus);
        _counts["nativeDefaultsSha256"] = native.Sha256;
    }

    internal static string? CueVersion()
    {
        var asm = typeof(CUE4Parse.FileProvider.DefaultFileProvider).Assembly;
        var info = asm.GetCustomAttributes(typeof(System.Reflection.AssemblyInformationalVersionAttribute), false)
            .OfType<System.Reflection.AssemblyInformationalVersionAttribute>()
            .FirstOrDefault()?.InformationalVersion;
        return info ?? asm.GetName().Version?.ToString();
    }

    private static JObject ToJson(SortedDictionary<string, long> d)
    {
        var o = new JObject();
        foreach (var (k, v) in d)
        {
            o[k] = v;
        }

        return o;
    }

    private void WriteReport(HashSet<string> steps)
    {
        var files = new JArray();
        foreach (var f in _files.OrderBy(f => f.Path, StringComparer.Ordinal))
        {
            files.Add(new JObject
            {
                ["path"] = f.Path,
                ["rows"] = f.Rows,
                ["bytes"] = f.Bytes,
                ["sha256"] = f.Sha256,
                ["replacedCharacters"] = f.ReplacedCharacters,
            });
        }

        // Deterministic on purpose (no time, no machine data): the self-test compares it too.
        var report = new JObject
        {
            ["tool"] = "ro-uexport",
            ["build"] = _build,
            ["cue4parse"] = CueVersion(),
            ["usmapSha256"] = _pp.UsmapSha256,
            ["steps"] = new JArray(Steps.Where(steps.Contains)),
            ["pinning"] = new JObject
            {
                ["paths"] = _pp.Stats.Paths,
                ["pathsWithSeveralCopies"] = _pp.Stats.PathsWithSeveralCopies,
                ["pathsHashed"] = _pp.Stats.PathsHashed,
                ["copiesHashed"] = _pp.Stats.CopiesHashed,
                ["packageIds"] = _pp.Stats.PackageIds,
                ["containersMounted"] = _pp.Stats.ContainersMounted,
                ["containersNotMounted"] = _pp.Stats.ContainersNotMounted,
            },
            ["enumNames"] = new JObject
            {
                ["sha256"] = _pp.EnumNamesSha256,
                ["numberedNamesApplied"] = _pp.EnumResult.Applied,
                ["enumsStillAmbiguous"] = new JArray(_pp.EnumResult.StillAmbiguous),
                ["aliasedValuesKept"] = new JArray(_pp.EnumResult.AliasesKept),
            },
            ["files"] = files,
            ["counts"] = Json.SortKeys(_counts),
            ["readerMessages"] = ReaderMessages.ToJson(),
        };
        var temp = Full(ReportFile) + ".tmp";
        Json.WriteIndentedDocument(temp, ReportFile, report);
        File.Move(temp, Full(ReportFile), overwrite: true);
        _log($"{ReportFile} written");
    }
}
