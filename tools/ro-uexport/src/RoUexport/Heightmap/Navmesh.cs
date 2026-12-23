namespace RoUexport.Heightmap;

/// <summary>A triangle in UE world space (cm).</summary>
internal readonly record struct Triangle(double Ax, double Ay, double Az, double Bx, double By, double Bz, double Cx, double Cy, double Cz);

/// <summary>A point in Recast space (Y up), cm.</summary>
internal readonly record struct RecastPoint(double X, double Y, double Z);

/// <summary>One Detour polygon: its vertex indices (the first <c>VertCount</c> are used) and its area and type byte.</summary>
internal sealed record NavPoly(ushort[] Verts, int VertCount, byte AreaAndType);

/// <summary>One Detour detail mesh: the polygon's detail vertices and triangles.</summary>
internal readonly record struct NavDetail(uint VertBase, uint TriBase, int VertCount, int TriCount);

/// <summary>
/// One cooked Detour tile as CUE4Parse reads it. With the navmesh version <c>NAVMESHVER_TILEVERT_ENCODING</c>
/// the vertices and detail vertices are offsets from <see cref="BMin"/> (docs/phase-4/ground-height.md section 2c).
/// </summary>
internal sealed record NavTile(RecastPoint BMin, RecastPoint[] Vertices, NavPoly[] Polys, NavDetail[] Details, RecastPoint[] DetailVertices, byte[][] DetailTris);

/// <summary>The walkable surface of a navmesh as triangles in UE space.</summary>
internal static class Navmesh
{
    /// <summary>Detour polygon type of a ground polygon (<c>DT_POLYTYPE_GROUND</c>); the type is the top two bits.</summary>
    public const int GroundPolyType = 0;

    private const int AreaBits = 6;
    private const int AreaMask = (1 << AreaBits) - 1;

    /// <summary>The detail vertex count of a detail triangle record (three indices and one flags byte).</summary>
    private const int DetailTriIndices = 3;

    /// <summary>UE from Recast space: (X, Y, Z) = (-r.x, -r.z, r.y) (UE <c>Recast2UnrealPoint</c>).</summary>
    public static (double X, double Y, double Z) ToUnreal(RecastPoint r) => (-r.X, -r.Z, r.Y);

    public static int Area(byte areaAndType) => areaAndType & AreaMask;

    public static int PolyType(byte areaAndType) => areaAndType >> AreaBits;

    /// <summary>
    /// The detail triangles of every ground polygon whose area is not <paramref name="nullArea"/> (the id of
    /// <c>NavArea_Null</c> in the actor's supported areas, or null when it lists none). Off-mesh connections
    /// are not ground and are skipped.
    /// </summary>
    public static IEnumerable<Triangle> Triangles(NavTile tile, int? nullArea)
    {
        if (tile.Details.Length < tile.Polys.Length)
        {
            throw new ExportException($"navmesh tile with {tile.Polys.Length} polygons has {tile.Details.Length} detail meshes");
        }

        for (var p = 0; p < tile.Polys.Length; p++)
        {
            var poly = tile.Polys[p];
            if (PolyType(poly.AreaAndType) != GroundPolyType || Area(poly.AreaAndType) == nullArea)
            {
                continue;
            }

            var d = tile.Details[p];
            for (var t = 0; t < d.TriCount; t++)
            {
                var ti = (long)d.TriBase + t;
                if (ti >= tile.DetailTris.Length || tile.DetailTris[ti].Length < DetailTriIndices)
                {
                    throw new ExportException($"navmesh detail triangle {ti} is missing");
                }

                var tri = tile.DetailTris[ti];
                var a = ToUnreal(Vertex(tile, poly, d, tri[0]));
                var b = ToUnreal(Vertex(tile, poly, d, tri[1]));
                var c = ToUnreal(Vertex(tile, poly, d, tri[2]));
                yield return new Triangle(a.X, a.Y, a.Z, b.X, b.Y, b.Z, c.X, c.Y, c.Z);
            }
        }
    }

    /// <summary>A detail triangle index: below the polygon's vertex count a polygon vertex, else a detail vertex.</summary>
    private static RecastPoint Vertex(NavTile tile, NavPoly poly, NavDetail d, byte index)
    {
        RecastPoint v;
        if (index < poly.VertCount)
        {
            var vi = poly.Verts[index];
            if (vi >= tile.Vertices.Length)
            {
                throw new ExportException($"navmesh polygon vertex {vi} is out of range");
            }

            v = tile.Vertices[vi];
        }
        else
        {
            var di = (long)d.VertBase + index - poly.VertCount;
            if (di >= tile.DetailVertices.Length)
            {
                throw new ExportException($"navmesh detail vertex {di} is out of range");
            }

            v = tile.DetailVertices[di];
        }

        return new RecastPoint(tile.BMin.X + v.X, tile.BMin.Y + v.Y, tile.BMin.Z + v.Z);
    }
}
