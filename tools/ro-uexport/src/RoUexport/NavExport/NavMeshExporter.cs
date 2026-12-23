using CUE4Parse.UE4.Assets.Exports.NavigationSystem;
using CUE4Parse.UE4.Assets.Exports.NavigationSystem.Detour;
using CUE4Parse.UE4.Assets.Objects;
using Newtonsoft.Json.Linq;
using RoUexport.Heightmap;
using RoUexport.Levels;

namespace RoUexport.NavExport;

/// <summary>
/// The <c>navmesh</c> command: one <c>.ronm</c> file per level with a cooked navmesh and a <c>manifest.json</c>
/// (docs/tools/ro-uexport.md section 11; Phase 8 Task 9, K18, K178).
/// </summary>
internal sealed class NavMeshExporter
{
    public const string ManifestFile = "manifest.json";

    private readonly PinnedProvider _pp;
    private readonly Action<string> _log;

    public NavMeshExporter(PinnedProvider pp, Action<string> log)
    {
        _pp = pp;
        _log = log;
    }

    /// <summary>Exports the levels into <paramref name="outDir"/> and writes the manifest; returns the total bytes of the mesh files.</summary>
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
            catch (ExportException e)
            {
                throw new ExportException($"{level}: {e.Message}", e);
            }
            catch (Exception e)
            {
                throw new ExportException($"cannot export the navmesh of {level}: {e.GetType().Name}: {e.Message}", e);
            }

            total += (long?)entry["bytes"] ?? 0;
            entries.Add(entry);
            _log($"navmesh {level}: {(string?)entry["file"] ?? "none"} {(long?)entry["polygons"] ?? 0} polygons {(long?)entry["bytes"] ?? 0} bytes");
        }

        var manifest = new JObject
        {
            ["format"] = "ronm",
            ["version"] = NavMeshFile.Version,
            ["tool"] = "ro-uexport",
            ["build"] = build,
            ["cue4parse"] = Runner.CueVersion(),
            ["usmapSha256"] = _pp.UsmapSha256,
            ["levels"] = entries,
            ["totalBytes"] = total,
        };
        Json.WriteIndentedDocument(Path.Combine(outDir, ManifestFile), ManifestFile, Json.SortKeys(manifest));
        return total;
    }

    private JObject ExportLevel(string package, string outDir)
    {
        var (levelName, heightFile) = HeightmapExporter.Names(package);
        LevelPackages.RefuseInCells(_pp, package, HeightmapExporter.GroundClasses);
        var entry = new JObject { ["level"] = levelName };
        var actors = _pp.LoadPackage(package).GetExports().OfType<ARecastNavMesh>()
            .Where(n => n.RecastNavMeshImpl?.DetourMeshTiles.Any(t => t is { IsValid: true }) == true)
            .ToList();
        if (actors.Count == 0)
        {
            entry["file"] = null;
            entry["reason"] = "no navmesh";
            return entry;
        }

        if (actors.Count > 1)
        {
            // One agent, one mesh: with several the server could not tell which one a monster uses.
            throw new ExportException($"{actors.Count} navmeshes: {string.Join(", ", actors.Select(n => n.Name))}");
        }

        var actor = actors[0];
        if (actor.NavMeshVersion.ToString() != HeightmapExporter.TileVertexEncoding)
        {
            throw new ExportException($"navmesh version {actor.NavMeshVersion} (only {HeightmapExporter.TileVertexEncoding} is decoded)");
        }

        var source = actor.RecastNavMeshImpl!.DetourMeshTiles.Where(t => t is { IsValid: true }).Select(t => t.Tile!).ToList();
        var mesh = NavMeshBuilder.Build(Layout(actor.RecastNavMeshImpl.DetourNavMeshParams), source.Select(Tile), HeightmapExporter.NullArea(actor));
        entry["offMeshConnections"] = source.Sum(t => t.OffMeshConnections.Length);
        entry["offMeshSegments"] = source.Sum(t => t.OffMeshSegments.Length);
        entry["nullAreaPolygons"] = mesh.Stats.NullAreaPolygons;
        entry["offMeshPolygons"] = mesh.Stats.OffMeshPolygons;
        entry["polygonsWithoutArea"] = mesh.Stats.PolygonsWithoutArea;
        entry["polygonsMadeConvex"] = mesh.Stats.PolygonsMadeConvex;
        if (mesh.Polygons.Length == 0)
        {
            entry["file"] = null;
            entry["reason"] = "the navmesh has no ground polygon";
            return entry;
        }

        var relative = heightFile[..^ZoneHeightFile.Extension.Length] + NavMeshFile.Extension;
        var file = NavMeshFile.Encode(mesh, out var payload);
        var full = Path.Combine(outDir, relative.Replace('/', Path.DirectorySeparatorChar));
        Directory.CreateDirectory(Path.GetDirectoryName(full)!);
        File.WriteAllBytes(full, file);

        entry["file"] = relative;
        entry["tiles"] = source.Count;
        entry["tileSize"] = mesh.Layout.TileSize;
        entry["originX"] = mesh.OriginX;
        entry["originY"] = mesh.OriginY;
        entry["agentRadius"] = mesh.Layout.AgentRadius;
        entry["agentHeight"] = mesh.Layout.AgentHeight;
        entry["agentClimb"] = mesh.Layout.AgentClimb;
        entry["cells"] = mesh.Cells.Length;
        entry["vertices"] = mesh.Vertices.Length;
        entry["polygons"] = mesh.Polygons.Length;
        entry["corners"] = mesh.Polygons.Sum(p => p.Corners.Length);
        entry["links"] = mesh.Polygons.Sum(p => p.Links.Length);
        entry["maxPolygonsPerCell"] = mesh.Cells.Max(c => c.Polygons);
        entry["maxLinksPerPolygon"] = mesh.Polygons.Max(p => p.Links.Length);
        entry["oneWayLinks"] = mesh.Stats.OneWayLinks;
        entry["maxRoundingCm"] = mesh.Stats.MaxRoundingCm;
        entry["areas"] = Areas(actor, mesh);
        entry["bytes"] = file.Length;
        entry["payloadBytes"] = payload.Length;
        entry["sha256"] = Hashing.Sha256Hex(file);
        entry["payloadSha256"] = Hashing.Sha256Hex(payload);
        entry["sourceSha256"] = Hashing.Sha256Hex(_pp.ReadBytes(package));
        return entry;
    }

    private static NavLayout Layout(DetourNavMeshParams p)
    {
        if (p.TileWidth != p.TileHeight)
        {
            throw new ExportException($"navmesh tiles of {p.TileWidth} x {p.TileHeight} cm are not square");
        }

        return new NavLayout(p.Orig[0], p.Orig[2], p.TileWidth, p.WalkableRadius, p.WalkableHeight, p.WalkableClimb);
    }

    /// <summary>The area ids the mesh uses with their classes and polygon counts; the class is null for an id the actor does not list.</summary>
    private static JArray Areas(ARecastNavMesh actor, NavMeshData mesh)
    {
        var classes = new Dictionary<int, string?>();
        if (actor.TryGetValue(out FStructFallback[] areas, "SupportedAreas"))
        {
            foreach (var a in areas)
            {
                classes[a.GetOrDefault<int>("AreaID")] = a.GetOrDefault<string>("AreaClassName");
            }
        }

        return new JArray(mesh.Polygons.GroupBy(p => p.Area).OrderBy(g => g.Key).Select(g => new JObject
        {
            ["id"] = g.Key,
            ["class"] = classes.GetValueOrDefault(g.Key),
            ["polygons"] = g.Count(),
        }));
    }

    private static NavSourceTile Tile(DetourMeshTile t)
    {
        static RecastPoint P(CUE4Parse.UE4.Objects.Core.Math.FVector v) => new(v.X, v.Y, v.Z);
        return new NavSourceTile(
            t.Header.X,
            t.Header.Y,
            t.Header.Layer,
            P(t.Header.BMin),
            t.Vertices.Select(P).ToArray(),
            t.Polys.Select(p => new NavSourcePoly(p.Verts, p.Neis, p.VertCount, p.AreaAndType)).ToArray(),
            t.DetailMeshes.Select(d => new NavDetail(d.VertBase, d.TriBase, d.VertCount, d.TriCount)).ToArray(),
            t.DetailVertices.Select(P).ToArray(),
            t.DetailTris);
    }
}
