using System.Globalization;
using RoUexport;

// ro-uexport: the permanent pak and level exporter (task 14E, decision K71). See docs/tools/ro-uexport.md.
CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
CultureInfo.DefaultThreadCurrentUICulture = CultureInfo.InvariantCulture;
CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
CultureInfo.CurrentUICulture = CultureInfo.InvariantCulture;

static void Log(string message) => Console.Error.WriteLine($"[ro-uexport] {message}");

const string Usage = """
    usage: ro-uexport <command> --build <name> [--out <dir>] [--native-defaults <file>] [--enum-names <file>]

    commands:
      datatables   data/database/pak_mmo_datatables.jsonl
      worldmap     data/worldmap/pak_worldmap_assets.jsonl, worldmap-pois.jsonl, worldmap-maps.json
      database     data/database/pak_mmo_database.jsonl, monster-info.jsonl (runs worldmap too)
      quests       data/quests/pak_quest_assets.jsonl
      assets       data/assets/pak_data_assets.jsonl
      levels       data/levels/level-actors.jsonl, data/levels/DefaultGame.ini
      all          every file above
      selftest     two complete exports, then the SHA-256 of every file must be equal
      heightmap    the ground height of every level: <repo>/data/zones/<build>/*.rozh + manifest.json
                   (options: --build, --out, --enum-names, --cell <cm>, --only <package text>)
      navmesh      the navmesh of every level: <repo>/data/navmesh/<build>/*.ronm + manifest.json
                   (options: --build, --out, --enum-names, --only <package text>)
      kismet       the Blueprint bytecode of the packages a pattern matches: <out>/kismet.jsonl + kismet-report.json
                   (options: --build, --match <regex>, --out, --enum-names, --on-error stop|record)
      list         the paths a pattern matches: <out>/filelist.txt (options: --build, --match, --out, --enum-names)
      locres       the client's game text, every .locres file: <out>/locres.json (default <repo>/tmp/locres/<build>/;
                   options: --build, --out, --enum-names, --only <path text>)
      export       {path, exports} of the packages a pattern matches: <out>/export.jsonl (same options as list)
                   (kismet, list, export: default output <repo>/tmp/match/<build>/; --match is case-insensitive)

    configuration (environment or .env, never on the command line):
      RO_CLIENT_PAKS_DIR, RO_PAK_AES_KEY, RO_USMAP_PATH
    default output: <repo>/tmp/uexport/<build>/ (selftest: <repo>/tmp/uexport/<build>-selftest/run-1, run-2)
    """;

try
{
    if (args.Length == 0 || args[0] is "help" or "--help" or "-h")
    {
        Console.Out.Write(Usage);
        return args.Length == 0 ? 2 : 0;
    }

    // Usage is checked before the configuration is read.
    var command = args[0];
    if (command == "heightmap")
    {
        return Cli.HeightmapCommand(args.Skip(1).ToArray(), Log);
    }

    if (command == "navmesh")
    {
        return Cli.NavMeshCommand(args.Skip(1).ToArray(), Log);
    }

    if (command == "locres")
    {
        return Cli.LocresCommand(args.Skip(1).ToArray(), Log);
    }

    if (command is "kismet" or "list" or "export")
    {
        return Cli.MatchCommand(command, args.Skip(1).ToArray(), Log);
    }

    var steps = Cli.Steps(command);
    var options = Cli.ParseOptions(args.Skip(1).ToArray());
    var build = options.GetValueOrDefault("--build") ?? throw new UsageException("--build <name> is required (the client build, e.g. 2026-12-04)");
    Cli.CheckBuildName(build);
    var repo = new Lazy<string>(Cli.FindRepoRoot);
    var nativeDefaults = options.GetValueOrDefault("--native-defaults") ?? Path.Combine(repo.Value, "tools", "ro-uexport", "native-defaults.json");
    var enumNames = EnumNames.Load(options.GetValueOrDefault("--enum-names") ?? Path.Combine(repo.Value, "tools", "ro-uexport", "enum-names.json"));
    var config = ExportConfig.Load(Environment.GetEnvironmentVariable, Directory.GetCurrentDirectory());
    Secrets.Key = config.AesKey;

    if (command != "selftest")
    {
        var outDir = options.GetValueOrDefault("--out") ?? Path.Combine(repo.Value, "tmp", "uexport", build);
        using var pp = PinnedProvider.Open(config, enumNames, Log);
        new Runner(pp, outDir, build, nativeDefaults, Log).Run(steps);
        Log($"done -> {outDir}");
        return 0;
    }

    var root = options.GetValueOrDefault("--out") ?? Path.Combine(repo.Value, "tmp", "uexport", build + "-selftest");
    var runs = new[] { Path.Combine(root, "run-1"), Path.Combine(root, "run-2") };
    foreach (var run in runs)
    {
        Cli.PrepareRunDirectory(run);
        Log($"self-test run {run}");
        using var pp = PinnedProvider.Open(config, enumNames, Log);
        new Runner(pp, run, build, nativeDefaults, Log).Run(steps);
    }

    var result = SelfTest.Compare(runs[0], runs[1], Runner.AllFiles);
    foreach (var f in result.Files)
    {
        Console.Out.WriteLine($"{(f.Same ? "same" : "DIFF")} {f.ShaA ?? "-"} {f.ShaB ?? "-"} {f.Path}");
    }

    Console.Out.WriteLine(result.Identical
        ? $"self-test passed: {result.Files.Count} files identical over two runs"
        : $"self-test FAILED: {result.Mismatches.Count} of {result.Files.Count} files differ or are missing/unexpected");
    return result.Identical ? 0 : 1;
}
catch (UsageException e)
{
    Log("usage error: " + e.Message);
    Console.Error.Write(Usage);
    return 2;
}
catch (ExportException e)
{
    Log("error: " + Secrets.Scrub(e.Message, Secrets.Key));
    return 1;
}
catch (Exception e)
{
    // Anything else (I/O, CUE4Parse) stops the run too; CUE4Parse messages may quote the key.
    Log($"error: {e.GetType().Name}: {Secrets.Scrub(e.Message, Secrets.Key)}");
    return 1;
}

internal static class Cli
{
    /// <summary>The export steps of a command; an unknown command is a usage error.</summary>
    public static string[] Steps(string command) => command switch
    {
        "all" or "selftest" => Runner.Steps,
        _ when Runner.Steps.Contains(command, StringComparer.Ordinal) => new[] { command },
        _ => throw new UsageException($"unknown command {command}"),
    };

    /// <summary>
    /// The <c>heightmap</c> command (docs/tools/ro-uexport.md section 10): the ground height of every level into
    /// <c>&lt;repo&gt;/data/zones/&lt;build&gt;/</c>. <c>--cell</c> is the cell size in cm; <c>--only</c> keeps the
    /// level packages containing the text (a development aid; the manifest then lists only those).
    /// </summary>
    public static int HeightmapCommand(string[] args, Action<string> log)
    {
        var options = ParseOptions(args, "--build", "--out", "--enum-names", "--cell", "--only");
        var build = options.GetValueOrDefault("--build") ?? throw new UsageException("--build <name> is required (the client build, e.g. 2026-12-04)");
        CheckBuildName(build);
        var cell = RoUexport.Heightmap.HeightmapExporter.DefaultCellSize;
        if (options.TryGetValue("--cell", out var cellText)
            && !(double.TryParse(cellText, System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out cell) && cell > 0))
        {
            throw new UsageException("--cell must be a positive number of cm");
        }

        var repo = new Lazy<string>(FindRepoRoot);
        var enumNames = EnumNames.Load(options.GetValueOrDefault("--enum-names") ?? Path.Combine(repo.Value, "tools", "ro-uexport", "enum-names.json"));
        var outDir = options.GetValueOrDefault("--out") ?? Path.Combine(repo.Value, "data", "zones", build);
        var config = ExportConfig.Load(Environment.GetEnvironmentVariable, Directory.GetCurrentDirectory());
        Secrets.Key = config.AesKey;
        using var pp = PinnedProvider.Open(config, enumNames, log);
        var exporter = new RoUexport.Heightmap.HeightmapExporter(pp, cell, log);
        var levels = exporter.Levels();
        if (options.TryGetValue("--only", out var only))
        {
            levels = levels.Where(l => l.Contains(only, StringComparison.Ordinal)).ToList();
        }

        var total = exporter.Run(outDir, build, levels);
        log($"done -> {outDir} ({levels.Count} levels, {total} bytes of grids)");
        return 0;
    }

    /// <summary>
    /// The <c>navmesh</c> command (docs/tools/ro-uexport.md section 11): the navmesh of every level into
    /// <c>&lt;repo&gt;/data/navmesh/&lt;build&gt;/</c>. <c>--only</c> as in <see cref="HeightmapCommand"/>.
    /// </summary>
    public static int NavMeshCommand(string[] args, Action<string> log)
    {
        var options = ParseOptions(args, "--build", "--out", "--enum-names", "--only");
        var build = options.GetValueOrDefault("--build") ?? throw new UsageException("--build <name> is required (the client build, e.g. 2026-12-04)");
        CheckBuildName(build);
        var repo = new Lazy<string>(FindRepoRoot);
        var enumNames = EnumNames.Load(options.GetValueOrDefault("--enum-names") ?? Path.Combine(repo.Value, "tools", "ro-uexport", "enum-names.json"));
        var outDir = options.GetValueOrDefault("--out") ?? Path.Combine(repo.Value, "data", "navmesh", build);
        var config = ExportConfig.Load(Environment.GetEnvironmentVariable, Directory.GetCurrentDirectory());
        Secrets.Key = config.AesKey;
        using var pp = PinnedProvider.Open(config, enumNames, log);
        var levels = new RoUexport.Heightmap.HeightmapExporter(pp, RoUexport.Heightmap.HeightmapExporter.DefaultCellSize, log).Levels();
        if (options.TryGetValue("--only", out var only))
        {
            levels = levels.Where(l => l.Contains(only, StringComparison.Ordinal)).ToList();
        }

        var total = new RoUexport.NavExport.NavMeshExporter(pp, log).Run(outDir, build, levels);
        log($"done -> {outDir} ({levels.Count} levels, {total} bytes of meshes)");
        return 0;
    }

    /// <summary>
    /// The <c>kismet</c>, <c>list</c> and <c>export</c> commands (docs/tools/ro-uexport.md section 12): the packages or
    /// paths whose path matches <c>--match</c>. <c>kismet</c> exits with 1 when a failure was recorded
    /// (<c>--on-error record</c>): its file is then incomplete.
    /// </summary>
    public static int MatchCommand(string command, string[] args, Action<string> log)
    {
        var options = command == "kismet"
            ? ParseOptions(args, "--build", "--match", "--out", "--enum-names", "--on-error")
            : ParseOptions(args, "--build", "--match", "--out", "--enum-names");
        var build = options.GetValueOrDefault("--build") ?? throw new UsageException("--build <name> is required (the client build, e.g. 2026-12-04)");
        CheckBuildName(build);
        var matchText = options.GetValueOrDefault("--match") ?? throw new UsageException("--match <regex> is required (e.g. ClanSubSystem)");
        var pattern = RoUexport.Kismet.KismetExporter.Pattern(matchText);
        var recordErrors = RoUexport.Kismet.KismetExporter.RecordErrors(options.GetValueOrDefault("--on-error"));
        var repo = new Lazy<string>(FindRepoRoot);
        var enumNames = EnumNames.Load(options.GetValueOrDefault("--enum-names") ?? Path.Combine(repo.Value, "tools", "ro-uexport", "enum-names.json"));
        var outDir = options.GetValueOrDefault("--out") ?? Path.Combine(repo.Value, "tmp", "match", build);
        var config = ExportConfig.Load(Environment.GetEnvironmentVariable, Directory.GetCurrentDirectory());
        Secrets.Key = config.AesKey;
        using var pp = PinnedProvider.Open(config, enumNames, log);
        var failures = 0;
        switch (command)
        {
            case "kismet":
                failures = RoUexport.Kismet.KismetExporter.Run(pp, pattern, matchText, outDir, build, recordErrors, log);
                break;
            case "list":
                RoUexport.Kismet.MatchedExport.List(pp, pattern, outDir, log);
                break;
            default:
                RoUexport.Kismet.MatchedExport.Export(pp, pattern, outDir, log);
                break;
        }

        log($"done -> {outDir}");
        return failures == 0 ? 0 : 1;
    }

    /// <summary>
    /// The <c>locres</c> command (docs/tools/ro-uexport.md section 13, P9-459): the client's game text into
    /// <c>&lt;repo&gt;/tmp/locres/&lt;build&gt;/locres.json</c>. <c>--only</c> keeps the files whose path holds the text
    /// (e.g. <c>GamePlayLocalization</c>). The pak key comes from the configuration as for every command.
    /// </summary>
    public static int LocresCommand(string[] args, Action<string> log)
    {
        var options = ParseOptions(args, "--build", "--out", "--enum-names", "--only");
        var build = options.GetValueOrDefault("--build") ?? throw new UsageException("--build <name> is required (the client build, e.g. 2026-12-23)");
        CheckBuildName(build);
        var repo = new Lazy<string>(FindRepoRoot);
        var enumNames = EnumNames.Load(options.GetValueOrDefault("--enum-names") ?? Path.Combine(repo.Value, "tools", "ro-uexport", "enum-names.json"));
        var outDir = options.GetValueOrDefault("--out") ?? Path.Combine(repo.Value, "tmp", "locres", build);
        var config = ExportConfig.Load(Environment.GetEnvironmentVariable, Directory.GetCurrentDirectory());
        Secrets.Key = config.AesKey;
        using var pp = PinnedProvider.Open(config, enumNames, log);
        var (files, strings) = RoUexport.Locres.LocresExporter.Run(pp, outDir, options.GetValueOrDefault("--only"), log);
        log($"done -> {outDir} ({files} .locres files, {strings} strings)");
        return 0;
    }

    public static Dictionary<string, string> ParseOptions(string[] args) => ParseOptions(args, "--build", "--out", "--native-defaults", "--enum-names");

    public static Dictionary<string, string> ParseOptions(string[] args, params string[] names)
    {
        var known = new HashSet<string>(names, StringComparer.Ordinal);
        var result = new Dictionary<string, string>(StringComparer.Ordinal);
        for (var i = 0; i < args.Length; i++)
        {
            if (!known.Contains(args[i]))
            {
                throw new UsageException($"unknown option {args[i]}");
            }

            if (i + 1 >= args.Length)
            {
                throw new UsageException($"option {args[i]} needs a value");
            }

            result[args[i]] = args[i + 1];
            i++;
        }

        return result;
    }

    public static void CheckBuildName(string build)
    {
        if (build.Length == 0 || build.Any(c => !(char.IsAsciiLetterOrDigit(c) || c is '-' or '_' or '.')) || build.StartsWith('.'))
        {
            throw new UsageException("--build must contain only letters, digits, '-', '_' and '.'");
        }
    }

    /// <summary>The repository root: the first directory upwards (from the working directory, then the tool) with Cargo.toml and .git.</summary>
    public static string FindRepoRoot()
    {
        foreach (var start in new[] { Directory.GetCurrentDirectory(), AppContext.BaseDirectory })
        {
            for (var dir = new DirectoryInfo(start); dir is not null; dir = dir.Parent)
            {
                var git = Path.Combine(dir.FullName, ".git");
                if (File.Exists(Path.Combine(dir.FullName, "Cargo.toml")) && (Directory.Exists(git) || File.Exists(git)))
                {
                    return dir.FullName;
                }
            }
        }

        throw new ExportException("repository root not found (run inside the rizeonline repository or pass --out and --native-defaults)");
    }

    /// <summary>A self-test run directory must be new, or a previous run (it holds a report): it is emptied.</summary>
    public static void PrepareRunDirectory(string dir)
    {
        if (Directory.Exists(dir))
        {
            var isRun = File.Exists(Path.Combine(dir, Runner.ReportFile)) || !Directory.EnumerateFileSystemEntries(dir).Any();
            if (!isRun)
            {
                throw new ExportException($"{dir} exists and is not a previous self-test run; not deleting it");
            }

            Directory.Delete(dir, recursive: true);
        }

        Directory.CreateDirectory(dir);
    }
}
