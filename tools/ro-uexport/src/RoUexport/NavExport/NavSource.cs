using RoUexport.Heightmap;

namespace RoUexport.NavExport;

/// <summary>
/// One Detour polygon as cooked: vertex indices and, per edge, its neighbour (0 none, <see cref="ExternalLink"/>
/// plus a side for the tile border, else the polygon's index in the same tile plus 1).
/// </summary>
internal sealed record NavSourcePoly(ushort[] Verts, ushort[] Neighbours, int VertCount, byte AreaAndType)
{
    /// <summary>Detour <c>DT_EXT_LINK</c>: the edge lies on the tile border; the low byte is the side.</summary>
    public const ushort ExternalLink = 0x8000;

    /// <summary>The side bits of a border edge (<c>dtNavMesh::connectExtLinks</c>).</summary>
    public const ushort SideMask = 0xFF;
}

/// <summary>One cooked Detour tile. Vertices are offsets from <see cref="BMin"/>, in Recast space (Y up).</summary>
internal sealed record NavSourceTile(
    int X,
    int Y,
    int Layer,
    RecastPoint BMin,
    RecastPoint[] Vertices,
    NavSourcePoly[] Polys,
    NavDetail[] Details,
    RecastPoint[] DetailVertices,
    byte[][] DetailTris)
{
    public string Name => $"tile ({X}, {Y}) layer {Layer}";

    /// <summary>Vertex <paramref name="index"/> of the tile in Recast world space.</summary>
    public RecastPoint Vertex(int index)
    {
        if (index >= Vertices.Length)
        {
            throw new ExportException($"navmesh {Name}: vertex {index} is out of range");
        }

        return World(Vertices[index]);
    }

    /// <summary>
    /// The height of polygon <paramref name="poly"/>'s detail mesh at (<paramref name="x"/>, <paramref name="z"/>):
    /// Detour's <c>getHeightFromDMesh</c>, which returns 0 when no detail triangle holds the point.
    /// </summary>
    public double DetailHeight(int poly, double x, double z)
    {
        if (poly >= Details.Length)
        {
            return 0;
        }

        var d = Details[poly];
        var p = Polys[poly];
        for (var t = 0; t < d.TriCount; t++)
        {
            var ti = d.TriBase + t;
            if (ti >= DetailTris.Length || DetailTris[ti].Length < 3)
            {
                throw new ExportException($"navmesh {Name}: detail triangle {ti} is missing");
            }

            var tri = DetailTris[ti];
            if (HeightInTriangle(x, z, DetailVertex(p, d, tri[0]), DetailVertex(p, d, tri[1]), DetailVertex(p, d, tri[2])) is { } h)
            {
                return h;
            }
        }

        return 0;
    }

    private RecastPoint World(RecastPoint v) => new(BMin.X + v.X, BMin.Y + v.Y, BMin.Z + v.Z);

    private RecastPoint DetailVertex(NavSourcePoly poly, NavDetail detail, byte index)
    {
        if (index < poly.VertCount)
        {
            return Vertex(poly.Verts[index]);
        }

        var di = (long)detail.VertBase + index - poly.VertCount;
        if (di >= DetailVertices.Length)
        {
            throw new ExportException($"navmesh {Name}: detail vertex {di} is out of range");
        }

        return World(DetailVertices[di]);
    }

    /// <summary>Detour <c>dtClosestHeightPointTriangle</c>.</summary>
    private static double? HeightInTriangle(double x, double z, RecastPoint a, RecastPoint b, RecastPoint c)
    {
        const double Epsilon = 1.0e-6;
        var (cx, cz) = (c.X - a.X, c.Z - a.Z);
        var (bx, bz) = (b.X - a.X, b.Z - a.Z);
        var (px, pz) = (x - a.X, z - a.Z);
        var denominator = (cx * bz) - (cz * bx);
        if (Math.Abs(denominator) < Epsilon)
        {
            return null;
        }

        var u = ((bz * px) - (bx * pz)) / denominator;
        var v = ((cx * pz) - (cz * px)) / denominator;
        return u >= -Epsilon && v >= -Epsilon && u + v <= 1 + Epsilon
            ? a.Y + ((c.Y - a.Y) * u) + ((b.Y - a.Y) * v)
            : null;
    }
}

/// <summary>The sizes of a navmesh: tile grid origin (Recast X and Z), tile size and agent, all cm.</summary>
internal sealed record NavLayout(double OriginX, double OriginZ, double TileSize, float AgentRadius, float AgentHeight, float AgentClimb);
