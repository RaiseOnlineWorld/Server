using CUE4Parse.UE4.Assets.Exports;
using CUE4Parse.UE4.Assets.Exports.Actor;
using CUE4Parse.UE4.Assets.Exports.Component;
using CUE4Parse.UE4.Assets.Exports.Component.Landscape;
using CUE4Parse.UE4.Assets.Exports.NavigationSystem;
using CUE4Parse.UE4.Assets.Objects;
using CUE4Parse.UE4.Objects.UObject;
using Newtonsoft.Json.Linq;
using RoUexport.Levels;

namespace RoUexport.Heightmap;

/// <summary>
/// The <c>heightmap</c> command: one <c>.rozh</c> ground-height file per level with ground data and a
/// <c>manifest.json</c> (docs/tools/ro-uexport.md section 10, docs/phase-4/ground-height.md).
/// </summary>
internal sealed class HeightmapExporter
{
    public const string ManifestFile = "manifest.json";

    /// <summary>The default cell size, cm: 200 (K185; docs/phase-4/ground-height.md section 6d).</summary>
    public const double DefaultCellSize = 200;

    public const string LevelRoot = "RiseOnline/Content/Maps/";

    private const string GamePrefix = "/Game/Maps/";
    private const string LevelExtension = ".umap";

    /// <summary>The navmesh version whose tiles CUE4Parse and this tool decode.</summary>
    internal const string TileVertexEncoding = "NAVMESHVER_TILEVERT_ENCODING";
    private const string NullAreaClass = "NavArea_Null";

    /// <summary>
    /// What this tool reads from a level's own package. A World Partition level could hold it in its cells; none of
    /// client 17.0.0 does, and one that did would lose ground without this check.
    /// </summary>
    internal static readonly IReadOnlySet<string> GroundClasses = new HashSet<string>(StringComparer.Ordinal)
    {
        "Landscape", "LandscapeProxy", "LandscapeStreamingProxy", "RecastNavMesh", "NavigationDataChunkActor",
    };

    private readonly PinnedProvider _pp;
    private readonly double _cellSize;
    private readonly Action<string> _log;

    public HeightmapExporter(PinnedProvider pp, double cellSize, Action<string> log)
    {
        _pp = pp;
        _cellSize = cellSize;
        _log = log;
    }

    /// <summary>Every level package (the levels of docs/data/level-export.md section 2), ordinal order.</summary>
    public IReadOnlyList<string> Levels() =>
        _pp.Paths.Where(p => p.StartsWith(LevelRoot, StringComparison.Ordinal) && p.EndsWith(LevelExtension, StringComparison.Ordinal) && !LevelPackages.IsCell(p)).ToList();

    /// <summary>Exports the levels into <paramref name="outDir"/> and writes the manifest; returns the total bytes of the grid files.</summary>
    public long Run(string outDir, string build, IReadOnlyList<string> levels)
    {
        if (levels.Count == 0)
        {
            throw new ExportException("no level package matched");
        }

        Directory.CreateDirectory(outDir);
        var entries = new JArray();
        long total = 0;
        foreach (var level in levels)
        {
            JObject entry;
            try
            {
                entry = ExportLevel(level, outDir);
            }
            catch (ExportException)
            {
                throw;
            }
            catch (Exception e)
            {
                throw new ExportException($"cannot export the ground of {level}: {e.GetType().Name}: {e.Message}", e);
            }

            total += (long?)entry["bytes"] ?? 0;
            entries.Add(entry);
            _log($"heightmap {level}: {(string?)entry["file"] ?? "no ground data"} {(long?)entry["bytes"] ?? 0} bytes");
        }

        var manifest = new JObject
        {
            ["format"] = "rozh",
            ["version"] = ZoneHeightFile.Version,
            ["tool"] = "ro-uexport",
            ["build"] = build,
            ["cue4parse"] = Runner.CueVersion(),
            ["usmapSha256"] = _pp.UsmapSha256,
            ["cellSize"] = _cellSize,
            ["levels"] = entries,
            ["totalBytes"] = total,
        };
        Json.WriteIndentedDocument(Path.Combine(outDir, ManifestFile), ManifestFile, Json.SortKeys(manifest));
        return total;
    }

    /// <summary>The <c>/Game</c> path of a level package and its file path relative to the output directory.</summary>
    public static (string Level, string File) Names(string package)
    {
        if (!package.StartsWith(LevelRoot, StringComparison.Ordinal) || !package.EndsWith(LevelExtension, StringComparison.Ordinal))
        {
            throw new ExportException($"{package} is not a level under {LevelRoot}");
        }

        var inner = package[LevelRoot.Length..^LevelExtension.Length];
        return (GamePrefix + inner, inner + ZoneHeightFile.Extension);
    }

    /// <summary>The landscapes of a level package, in world space (used by the full tests to tell layer sources apart).</summary>
    public IReadOnlyList<LandscapeSurface> LandscapeSurfaces(string package) =>
        _pp.LoadPackage(package).GetExports().OfType<ALandscapeProxy>().Select(Surface).ToList();

    /// <summary>
    /// The navmesh cell height, cm, read from the tiles: Detour stores a polygon vertex height as a whole number of
    /// cell heights above the tile's <c>BMin</c>, so the greatest common divisor of the vertex height offsets is the
    /// cell height (10 cm for build 2026-12-04). Null when an offset is not a whole cm or every offset is 0.
    /// </summary>
    public static int? CellHeight(IEnumerable<NavTile> tiles)
    {
        long g = 0;
        foreach (var t in tiles)
        {
            foreach (var v in t.Vertices)
            {
                var r = Math.Round(v.Y);
                if (r != v.Y)
                {
                    return null;
                }

                g = Gcd(g, Math.Abs((long)r));
            }
        }

        return g == 0 || g > int.MaxValue ? null : (int)g;
    }

    private static long Gcd(long a, long b)
    {
        while (b != 0)
        {
            (a, b) = (b, a % b);
        }

        return a;
    }

    private JObject ExportLevel(string package, string outDir)
    {
        var (levelName, relative) = Names(package);
        LevelPackages.RefuseInCells(_pp, package, GroundClasses);
        var exports = _pp.LoadPackage(package).GetExports().ToList();
        var surfaces = exports.OfType<ALandscapeProxy>().Select(Surface).ToList();
        var navmeshes = exports.OfType<ARecastNavMesh>().Where(n => n.RecastNavMeshImpl is not null).ToList();
        var tiles = new List<(NavTile Tile, int? NullArea)>();
        var mergeDistances = new SortedSet<float>();
        foreach (var n in navmeshes)
        {
            if (n.NavMeshVersion.ToString() != TileVertexEncoding)
            {
                throw new ExportException($"{package}: navmesh version {n.NavMeshVersion} (only {TileVertexEncoding} is decoded)");
            }

            var impl = n.RecastNavMeshImpl!;
            mergeDistances.Add(impl.DetourNavMeshParams.WalkableClimb);
            var nullArea = NullArea(n);
            foreach (var t in impl.DetourMeshTiles)
            {
                if (t.IsValid && t.Tile is not null)
                {
                    tiles.Add((Tile(t.Tile), nullArea));
                }
            }
        }

        var entry = new JObject { ["level"] = levelName };
        if (surfaces.Count == 0 && tiles.Count == 0)
        {
            entry["file"] = null;
            entry["reason"] = "no landscape and no navmesh";
            return entry;
        }

        if (mergeDistances.Count > 1)
        {
            throw new ExportException($"{package}: navmeshes with different walkable climbs {string.Join(", ", mergeDistances)}");
        }

        // Without a navmesh only overlapping landscapes can meet in a cell; they merge only when equal.
        double mergeDistance = mergeDistances.Count == 0 ? 0 : mergeDistances.Min;
        double minX = double.MaxValue, minY = double.MaxValue, maxX = double.MinValue, maxY = double.MinValue;
        foreach (var s in surfaces)
        {
            (minX, minY, maxX, maxY) = (Math.Min(minX, s.MinX), Math.Min(minY, s.MinY), Math.Max(maxX, s.MaxX), Math.Max(maxY, s.MaxY));
        }

        foreach (var (t, _) in tiles)
        {
            foreach (var v in t.Vertices.Concat(t.DetailVertices))
            {
                var (x, y, _) = Navmesh.ToUnreal(new RecastPoint(t.BMin.X + v.X, t.BMin.Y + v.Y, t.BMin.Z + v.Z));
                (minX, minY, maxX, maxY) = (Math.Min(minX, x), Math.Min(minY, y), Math.Max(maxX, x), Math.Max(maxY, y));
            }
        }

        var spec = GridSpec.Covering(minX, minY, maxX, maxY, _cellSize);
        var sampler = new GridSampler(spec);
        foreach (var s in surfaces)
        {
            sampler.AddLandscape(s);
        }

        foreach (var (t, nullArea) in tiles)
        {
            foreach (var tri in Navmesh.Triangles(t, nullArea))
            {
                sampler.AddTriangle(tri);
            }
        }

        var grid = sampler.Build(mergeDistance);
        var file = ZoneHeightFile.Encode(grid, out var payload);
        var full = Path.Combine(outDir, relative.Replace('/', Path.DirectorySeparatorChar));
        Directory.CreateDirectory(Path.GetDirectoryName(full)!);
        File.WriteAllBytes(full, file);

        var histogram = new JObject();
        foreach (var (bucket, count) in sampler.Stats.NavMinusLandscape)
        {
            histogram[bucket.ToString(System.Globalization.CultureInfo.InvariantCulture)] = count;
        }

        entry["file"] = relative;
        entry["cellSize"] = spec.CellSize;
        entry["originX"] = spec.OriginX;
        entry["originY"] = spec.OriginY;
        entry["width"] = spec.Width;
        entry["height"] = spec.Height;
        entry["bounds"] = new JObject { ["minX"] = spec.OriginX, ["minY"] = spec.OriginY, ["maxX"] = spec.MaxX, ["maxY"] = spec.MaxY };
        entry["baseZ"] = grid.HeightsCm.Length == 0 ? 0 : grid.HeightsCm.Min();
        entry["layers"] = grid.HeightsCm.Length;
        entry["spanCm"] = grid.HeightsCm.Length == 0 ? 0 : grid.HeightsCm.Max() - grid.HeightsCm.Min();
        entry["cellsWithGround"] = grid.CellsWithGround;
        entry["maxLayersPerCell"] = grid.MaxLayers;
        entry["mergeDistance"] = mergeDistance;
        entry["navmeshCellHeight"] = CellHeight(tiles.Select(x => x.Tile));
        entry["landscapeActors"] = surfaces.Count;
        entry["landscapeComponents"] = surfaces.Sum(s => s.ComponentCount);
        entry["landscapeEdgeMismatches"] = surfaces.Sum(s => s.SharedEdgeMismatches());
        entry["landscapeSamples"] = sampler.Stats.LandscapeSamples;
        entry["navmeshTiles"] = tiles.Count;
        entry["navmeshTriangles"] = sampler.Stats.NavmeshTriangles;
        entry["navmeshSamples"] = sampler.Stats.NavmeshSamples;
        entry["layersWithLandscapeAndNavmesh"] = sampler.Stats.LayersWithLandscape;
        entry["layersLandscapeOnly"] = sampler.Stats.LayersLandscapeOnly;
        entry["layersNavmeshOnly"] = sampler.Stats.LayersNavmeshOnly;
        entry["navMinusLandscapeCm"] = histogram;
        entry["bytes"] = file.Length;
        entry["sha256"] = Hashing.Sha256Hex(file);
        entry["payloadSha256"] = Hashing.Sha256Hex(payload);
        entry["sourceSha256"] = Hashing.Sha256Hex(_pp.ReadBytes(package));
        return entry;
    }

    private static LandscapeSurface Surface(ALandscapeProxy proxy)
    {
        var root = proxy.GetOrDefault<FPackageIndex>("RootComponent")?.Load<USceneComponent>()
            ?? throw new ExportException($"landscape {proxy.Name} has no root component");
        if (root.GetAttachParent() is not null)
        {
            throw new ExportException($"landscape {proxy.Name} is attached to another component");
        }

        var rot = root.GetRelativeRotation();
        var loc = root.GetRelativeLocation();
        var scale = root.GetRelativeScale3D();
        var comps = new List<LandscapeComponentHeights>();
        foreach (var index in proxy.LandscapeComponents)
        {
            var c = index.Load<ULandscapeComponent>() ?? throw new ExportException($"landscape {proxy.Name}: a component does not load");
            comps.Add(Heights(proxy.Name, c));
        }

        return new LandscapeSurface(loc.X, loc.Y, loc.Z, rot.Pitch, rot.Yaw, rot.Roll, scale.X, scale.Y, scale.Z, comps);
    }

    private static LandscapeComponentHeights Heights(string landscape, ULandscapeComponent c)
    {
        var tex = c.GetHeightmap() ?? throw new ExportException($"landscape {landscape} {c.Name}: no heightmap texture");
        var mip = tex.GetFirstMip() ?? throw new ExportException($"landscape {landscape} {c.Name}: heightmap has no mip");
        var platform = tex.PlatformData ?? throw new ExportException($"landscape {landscape} {c.Name}: heightmap has no platform data");
        if (mip.SizeX != platform.SizeX || mip.SizeY != platform.SizeY)
        {
            throw new ExportException($"landscape {landscape} {c.Name}: heightmap mip 0 ({platform.SizeX} x {platform.SizeY}) is not loaded");
        }

        if (tex.Format.ToString() != "PF_B8G8R8A8")
        {
            throw new ExportException($"landscape {landscape} {c.Name}: heightmap format {tex.Format}");
        }

        var data = mip.BulkData?.Data ?? throw new ExportException($"landscape {landscape} {c.Name}: heightmap mip 0 has no data");
        var offX = Texel(c.HeightmapScaleBias.Z, mip.SizeX, landscape, c.Name);
        var offY = Texel(c.HeightmapScaleBias.W, mip.SizeY, landscape, c.Name);
        var local = LandscapeTexture.DecodeComponent(data, mip.SizeX, mip.SizeY, offX, offY, c.ComponentSizeQuads, c.SubsectionSizeQuads, c.NumSubsections);
        return new LandscapeComponentHeights(c.SectionBaseX, c.SectionBaseY, c.ComponentSizeQuads, local);
    }

    /// <summary>A UV offset of <c>HeightmapScaleBias</c> as a whole texel offset.</summary>
    private static int Texel(double uv, int size, string landscape, string component)
    {
        var texel = uv * size;
        var whole = Math.Round(texel);
        if (texel != whole)
        {
            throw new ExportException($"landscape {landscape} {component}: heightmap offset {uv} is not a whole texel of {size}");
        }

        return (int)whole;
    }

    /// <summary>The area id of <c>NavArea_Null</c> in the actor's supported areas; null when it lists none.</summary>
    internal static int? NullArea(ARecastNavMesh n)
    {
        if (!n.TryGetValue(out FStructFallback[] areas, "SupportedAreas"))
        {
            return null;
        }

        foreach (var a in areas)
        {
            if (a.GetOrDefault<string>("AreaClassName") == NullAreaClass)
            {
                return a.GetOrDefault<int>("AreaID");
            }
        }

        return null;
    }

    private static NavTile Tile(CUE4Parse.UE4.Assets.Exports.NavigationSystem.Detour.DetourMeshTile t)
    {
        static RecastPoint P(CUE4Parse.UE4.Objects.Core.Math.FVector v) => new(v.X, v.Y, v.Z);
        return new NavTile(
            P(t.Header.BMin),
            t.Vertices.Select(P).ToArray(),
            t.Polys.Select(p => new NavPoly(p.Verts, p.VertCount, p.AreaAndType)).ToArray(),
            t.DetailMeshes.Select(d => new NavDetail(d.VertBase, d.TriBase, d.VertCount, d.TriCount)).ToArray(),
            t.DetailVertices.Select(P).ToArray(),
            t.DetailTris);
    }
}
