using Newtonsoft.Json.Linq;
using RoUexport;
using RoUexport.Heightmap;
using RoUexport.NavExport;
using Xunit;

namespace RoUexport.FullTests;

/// <summary>
/// The committed navmeshes of the served build 2026-12-23 (17.0.1, data/navmesh/2026-12-23, K263, K341) against a
/// client of that build. The client is that of RO_CLIENT_PAKS_DIR_2026_12_23, else of RO_CLIENT_PAKS_DIR when its
/// program is of that build (<see cref="ClientPaths"/>, K337); the usmap RO_USMAP_PATH_2026_12_23, else
/// RO_USMAP_PATH. Needs the client configuration (docs/tools/ro-uexport.md
/// sections 2 and 2a) and the committed export; fails without them.
/// </summary>
public sealed class NavMeshFullTests
{
    private const string Build = "2026-12-23";

    private static readonly string Repo = Cli.FindRepoRoot();

    private static string Meshes => Path.Combine(Repo, "data", "navmesh", Build);

    [Fact]
    public void Committed_navmeshes_are_reproduced_byte_for_byte()
    {
        var committed = Files(Meshes);
        Assert.True(committed.Count > 1, "vacuum guard: no committed navmesh");
        var outDir = Path.Combine(Repo, "tmp", "navmesh-full-test", Guid.NewGuid().ToString("N"));
        try
        {
            var config = ExportConfig.LoadForBuild(Environment.GetEnvironmentVariable, Repo, Build);
            Secrets.Key = config.AesKey;
            using var pp = PinnedProvider.Open(config, EnumNames.Load(Path.Combine(Repo, "tools", "ro-uexport", "enum-names.json")), _ => { });
            // The manifest names the usmap of the export: a re-export with another one cannot be byte-equal.
            var made = (string)((JObject)Json.Parse(File.ReadAllText(Path.Combine(Meshes, NavMeshExporter.ManifestFile))))["usmapSha256"]!;
            Assert.True(made == pp.UsmapSha256,
                $"{config.UsmapSource} names a usmap with SHA-256 {pp.UsmapSha256}; the committed export of {Build} was made with {made}: set {ClientPaths.PerBuildVariable(ExportConfig.UsmapVariable, Build)} to the usmap of that build");
            var levels = new HeightmapExporter(pp, HeightmapExporter.DefaultCellSize, _ => { }).Levels();
            new NavMeshExporter(pp, _ => { }).Run(outDir, Build, levels);
            Assert.Equal(committed, Files(outDir));
            foreach (var file in committed)
            {
                Assert.True(File.ReadAllBytes(Path.Combine(Meshes, file)).AsSpan().SequenceEqual(File.ReadAllBytes(Path.Combine(outDir, file))), $"{file} differs from a re-export");
            }
        }
        finally
        {
            if (Directory.Exists(outDir))
            {
                Directory.Delete(outDir, recursive: true);
            }
        }
    }

    /// <summary>The ground heights were made from the same tiles: every level with navmesh tiles there has a mesh here.</summary>
    [Fact]
    public void The_levels_with_a_navmesh_are_those_of_the_ground_heights()
    {
        static JArray Levels(string dir) => (JArray)Json.Parse(File.ReadAllText(Path.Combine(dir, NavMeshExporter.ManifestFile)))["levels"]!;
        var ground = Levels(Path.Combine(Repo, "data", "zones", Build)).Where(l => ((int?)l["navmeshTiles"] ?? 0) > 0).Select(l => (string)l["level"]!).ToList();
        // 34 levels with navmesh tiles in 2026-12-23, as in 2026-12-17 (33 in 2026-12-04).
        Assert.Equal(34, ground.Count);
        Assert.Equal(ground, Levels(Meshes).Where(l => (string?)l["file"] is not null).Select(l => (string)l["level"]!).ToList());
    }

    private static List<string> Files(string dir) =>
        Directory.GetFiles(dir, "*", SearchOption.AllDirectories).Select(f => Path.GetRelativePath(dir, f).Replace('\\', '/')).Order(StringComparer.Ordinal).ToList();
}
