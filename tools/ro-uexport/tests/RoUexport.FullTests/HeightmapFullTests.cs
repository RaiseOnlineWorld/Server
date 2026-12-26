using System.Text.RegularExpressions;
using Newtonsoft.Json.Linq;
using RoUexport;
using RoUexport.Heightmap;
using Xunit;

namespace RoUexport.FullTests;

/// <summary>
/// The committed ground heights against a client of build 2026-12-23 and the build snapshot (docs/tools/ro-uexport.md
/// section 10e). The re-export checks build 2026-12-23 (<see cref="ReexportBuild"/>, K341), the client installed: no
/// copy of the 2026-12-04 or 17.0.0 paks is kept, and five of the 65 levels changed with 17.0.1. The client is that
/// of RO_CLIENT_PAKS_DIR_2026_12_23, else of RO_CLIENT_PAKS_DIR when its program is of that build
/// (<see cref="ClientPaths"/>, K337); the usmap RO_USMAP_PATH_2026_12_23, else RO_USMAP_PATH. The checks that read only committed files keep build 2026-12-04, the one the server serves.
/// Needs those, RO_PAK_AES_KEY (environment or .env) and the snapshot data/builds/2026-12-04; fails without them.
/// </summary>
public sealed partial class HeightmapFullTests : IClassFixture<HeightmapFullTests.ClientFixture>
{
    private readonly ClientFixture _client;

    public HeightmapFullTests(ClientFixture client) => _client = client;

    /// <summary>One pinned provider over the client of <see cref="ReexportBuild"/> for the tests of this class.</summary>
    public sealed class ClientFixture : IDisposable
    {
        private readonly Lazy<(PinnedProvider Pp, HeightmapExporter Exporter, string UsmapSource)> _open = new(() =>
        {
            var config = ExportConfig.LoadForBuild(Environment.GetEnvironmentVariable, Repo, ReexportBuild);
            Secrets.Key = config.AesKey;
            var pp = PinnedProvider.Open(config, EnumNames.Load(Path.Combine(Repo, "tools", "ro-uexport", "enum-names.json")), _ => { });
            var cell = (double)ManifestOf(ReexportZones)["cellSize"]!;
            return (pp, new HeightmapExporter(pp, cell, _ => { }), config.UsmapSource);
        });

        internal HeightmapExporter Exporter => _open.Value.Exporter;

        /// <summary>The SHA-256 of the configured usmap.</summary>
        internal string UsmapSha256 => _open.Value.Pp.UsmapSha256;

        /// <summary>The variable the usmap came from.</summary>
        internal string UsmapSource => _open.Value.UsmapSource;

        public void Dispose()
        {
            if (_open.IsValueCreated)
            {
                _open.Value.Pp.Dispose();
            }
        }
    }
    private const string Build = "2026-12-04";

    private static readonly string Repo = Cli.FindRepoRoot();

    /// <summary>The build a re-export reproduces: the build of the client copy the tests read.</summary>
    private const string ReexportBuild = "2026-12-23";

    private static string Zones => Path.Combine(Repo, "data", "zones", Build);

    private static string ReexportZones => Path.Combine(Repo, "data", "zones", ReexportBuild);

    private static JObject ManifestOf(string zones) => (JObject)Json.Parse(File.ReadAllText(Path.Combine(zones, HeightmapExporter.ManifestFile)));

    private static JObject Manifest() => ManifestOf(Zones);

    [Fact]
    public void Committed_heightmaps_are_reproduced_byte_for_byte()
    {
        var manifest = ManifestOf(ReexportZones);
        var committed = Directory.GetFiles(ReexportZones, "*", SearchOption.AllDirectories)
            .Select(f => Path.GetRelativePath(ReexportZones, f).Replace('\\', '/'))
            .Order(StringComparer.Ordinal)
            .ToList();
        var files = ((JArray)manifest["levels"]!).Select(l => (string?)l["file"]).OfType<string>().ToList();
        Assert.True(files.Count > 0, "vacuum guard: the committed manifest lists no grid file");
        Assert.Equal(files.Append(HeightmapExporter.ManifestFile).Order(StringComparer.Ordinal), committed);

        var outDir = Path.Combine(Repo, "tmp", "zones-full-test", Guid.NewGuid().ToString("N"));
        try
        {
            var exporter = _client.Exporter;
            // The manifest names the usmap of the export: a re-export with another one cannot be byte-equal.
            Assert.True((string)manifest["usmapSha256"]! == _client.UsmapSha256,
                $"{_client.UsmapSource} names a usmap with SHA-256 {_client.UsmapSha256}; the committed export of {ReexportBuild} was made with {manifest["usmapSha256"]}: set {ClientPaths.PerBuildVariable(ExportConfig.UsmapVariable, ReexportBuild)} to the usmap of that build");
            exporter.Run(outDir, ReexportBuild, exporter.Levels());
            foreach (var rel in committed)
            {
                var again = File.ReadAllBytes(Path.Combine(outDir, rel));
                Assert.True(File.ReadAllBytes(Path.Combine(ReexportZones, rel)).AsSpan().SequenceEqual(again), $"{rel} differs from a re-export");
            }

            Assert.Equal(committed.Count, Directory.GetFiles(outDir, "*", SearchOption.AllDirectories).Length);
        }
        finally
        {
            if (Directory.Exists(outDir))
            {
                Directory.Delete(outDir, recursive: true);
            }
        }
    }

    /// <summary>The spawner classes of content.spawn_point (docs/data/tables/spawn_point.md) and the boss point of spawn_point_location.</summary>
    private static readonly HashSet<string> SpawnClasses = new(StringComparer.Ordinal)
    {
        "BP_SpawnerSlot_C", "bossSpawner_C", "bossTimeSpawner_C", "dungeonSpawner_C", "PortalTimeSpawner_C", "monomentSpawner_C",
        "BP_DeadSpawnerSlot_C", "EgyptionEventSpawner_C", "EvennRoomActorSpawner_C", "AICharacter_ChildKule_C", "bossPoint_C",
    };

    /// <summary>The root component locations of the spawn actors of one level in the snapshot's level export.</summary>
    internal static List<(string Name, double X, double Y, double Z)> SpawnPoints(string package)
    {
        var file = Path.Combine(Repo, "data", "builds", Build, "data", "levels", "level-actors.jsonl");
        var prefix = "{\"path\":\"" + package + "\"";
        foreach (var line in File.ReadLines(file))
        {
            if (!line.StartsWith(prefix, StringComparison.Ordinal))
            {
                continue;
            }

            var exports = ((JArray)Json.Parse(line)["exports"]!).Cast<JObject>().ToList();
            var byIndex = exports.ToDictionary(e => (long)e["index"]!);
            var points = new List<(string, double, double, double)>();
            foreach (var e in exports.Where(e => SpawnClasses.Contains((string)e["class"]!)))
            {
                var root = (string?)e["properties"]?["RootComponent"]?["ObjectPath"] ?? throw new InvalidOperationException($"{e["name"]}: no root component");
                var rootIndex = long.Parse(root[(root.LastIndexOf('.') + 1)..], System.Globalization.CultureInfo.InvariantCulture);
                var loc = byIndex[rootIndex]["properties"]?["RelativeLocation"] ?? throw new InvalidOperationException($"{e["name"]}: no location");
                points.Add(((string)e["name"]!, (double)loc["X"]!, (double)loc["Y"]!, (double)loc["Z"]!));
            }

            return points;
        }

        throw new InvalidOperationException($"{package} is not in {file}");
    }

    /// <summary>Half a cell rounding step: heights are stored in whole cm.</summary>
    private const double RoundingCm = 0.5;

    /// <summary>
    /// The Dorion spawn points against the grid (docs/phase-4/ground-height.md section 6c). Every point must lie
    /// inside the grid over a cell with ground. Its ground is picked with the rule of section 7c
    /// (<see cref="LayeredGrid.TryPick"/>, step = the manifest's <c>mergeDistance</c>) and compared with its Z, with
    /// the tolerance a cell-centre sample allows: a point is at most half a cell diagonal (cellSize / sqrt 2) from the
    /// centre, so the ground under it can differ from the sample by that distance times the local gradient (the
    /// largest step to the layer picked the same way in the 8 neighbouring cells, over the centre distance), plus
    /// the rounding, plus the navmesh cell height (the manifest's <c>navmeshCellHeight</c>, read from the tiles)
    /// when the picked layer has no landscape sample (a navmesh-only layer). The points beyond it are pinned by
    /// name, offset and layer source in dorion-off-ground-spawns.txt, so any change of the grid or the level shows.
    /// The actual list is written to tmp/dorion-off-ground-spawns.actual.txt for review.
    /// </summary>
    [Fact]
    public void Dorion_spawn_points_lie_on_the_grid_ground_or_are_the_pinned_off_ground_spawners()
    {
        const string package = "RiseOnline/Content/Maps/Dorion/L_Dorion.umap";
        var points = SpawnPoints(package);
        Assert.True(points.Count >= 300, $"vacuum guard: {points.Count} Dorion spawn points read");
        var entry = ((JArray)Manifest()["levels"]!).Single(l => (string)l["level"]! == HeightmapExporter.Names(package).Level);
        var grid = ZoneHeightFile.Decode(File.ReadAllBytes(Path.Combine(Zones, (string)entry["file"]!)));
        var step = (double)entry["mergeDistance"]!;
        var navCellHeight = (double?)entry["navmeshCellHeight"] ?? throw new InvalidOperationException("L_Dorion has no navmesh cell height");
        Assert.True(navCellHeight > 0, "vacuum guard: navmesh cell height");
        var spec = grid.Spec;

        // The landscape samples of the same cells, to tell a landscape layer from a navmesh-only one.
        var landSampler = new GridSampler(spec);
        foreach (var s in _client.Exporter.LandscapeSurfaces(package))
        {
            landSampler.AddLandscape(s);
        }

        var land = landSampler.Build(0);
        Assert.True(land.CellsWithGround > 0, "vacuum guard: no landscape sample in L_Dorion");

        int Cell(int gx, int gy) => gx < 0 || gy < 0 || gx >= spec.Width || gy >= spec.Height ? -1 : (gy * spec.Width) + gx;
        var off = new List<string>();
        var on = 0;
        foreach (var (name, x, y, z) in points)
        {
            var cell = grid.CellOf(x, y);
            Assert.True(cell >= 0, $"{name} ({x}, {y}) is outside the grid");
            Assert.True(LayeredGrid.TryPick(grid.Layers(cell), z, step, out var ground), $"{name} ({x}, {y}) is over a cell without ground");
            var gx = cell % spec.Width;
            var gy = cell / spec.Width;
            var gradient = 0.0;
            for (var dy = -1; dy <= 1; dy++)
            {
                for (var dx = -1; dx <= 1; dx++)
                {
                    if ((dx != 0 || dy != 0) && LayeredGrid.TryPick(grid.Layers(Cell(gx + dx, gy + dy)), ground, step, out var n))
                    {
                        gradient = Math.Max(gradient, Math.Abs(n - ground) / (spec.CellSize * Math.Sqrt((dx * dx) + (dy * dy))));
                    }
                }
            }

            var fromLandscape = land.Layers(cell).Contains(ground);
            var tolerance = (gradient * spec.CellSize / Math.Sqrt(2)) + RoundingCm + (fromLandscape ? 0 : navCellHeight);
            if (Math.Abs(z - ground) <= tolerance)
            {
                on++;
            }
            else
            {
                off.Add(string.Create(System.Globalization.CultureInfo.InvariantCulture, $"{name} {Math.Round(z - ground)} {(fromLandscape ? "landscape" : "navmesh")}"));
            }
        }

        off = off.Order(StringComparer.Ordinal).ToList();
        var actual = Path.Combine(Repo, "tmp", "dorion-off-ground-spawns.actual.txt");
        Directory.CreateDirectory(Path.GetDirectoryName(actual)!);
        File.WriteAllLines(actual, off);
        var pinned = File.ReadAllLines(Path.Combine(AppContext.BaseDirectory, "dorion-off-ground-spawns.txt"))
            .Where(l => l.Length > 0 && !l.StartsWith('#'))
            .ToList();
        Assert.True(on > 0, "vacuum guard: no spawn point lies on the grid ground");
        Assert.Equal(pinned, off);
    }
    [GeneratedRegex(@"\(-?\d+, '(/Game/Maps/[^']+)'")]
    private static partial Regex ZoneMapRow();

    [Fact]
    public void Every_zone_level_has_a_heightmap()
    {
        // content.zone_map seed rows (migrations/content/0000_baseline.sql); zone ids may be negative (-1 .. -5).
        var sql = File.ReadAllText(Path.Combine(Repo, "migrations", "content", "0000_baseline.sql"));
        var at = sql.IndexOf("INSERT INTO content.zone_map", StringComparison.Ordinal);
        Assert.True(at >= 0, "the zone_map seed is not in the baseline migration");
        var end = sql.IndexOf(";\n", at, StringComparison.Ordinal);
        var levels = ZoneMapRow().Matches(sql[at..end]).Select(m => m.Groups[1].Value).Distinct().ToList();
        Assert.True(levels.Count >= 34, $"vacuum guard: {levels.Count} zone_map levels read");

        var byLevel = ((JArray)Manifest()["levels"]!).ToDictionary(l => (string)l["level"]!, l => l);
        foreach (var level in levels)
        {
            Assert.True(byLevel.TryGetValue(level, out var entry), $"{level} is not in the manifest");
            var file = (string?)entry!["file"];
            Assert.False(file is null, $"{level} has no heightmap");
            var grid = ZoneHeightFile.Decode(File.ReadAllBytes(Path.Combine(Zones, file!)));
            Assert.True(grid.CellsWithGround > 0, $"{level}: no cell has ground");
            Assert.Equal(0L, (long)entry["landscapeEdgeMismatches"]!);
        }
    }
}
