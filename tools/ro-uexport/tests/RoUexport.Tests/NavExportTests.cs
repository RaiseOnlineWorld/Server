using RoUexport;
using RoUexport.Heightmap;
using RoUexport.NavExport;
using Xunit;

namespace RoUexport.Tests;

/// <summary>The navmesh export (docs/tools/ro-uexport.md section 11) on hand-made Detour tiles.</summary>
public sealed class NavExportTests
{
    private const double Size = 400;

    private static readonly NavLayout Layout = new(0, 0, Size, 35, 144, 35);

    /// <summary>Border edges by the UE direction they face: UE +X is Recast -X, and so on.</summary>
    private const ushort East = NavSourcePoly.ExternalLink | 4;
    private const ushort North = NavSourcePoly.ExternalLink | 6;
    private const ushort West = NavSourcePoly.ExternalLink | 0;
    private const ushort South = NavSourcePoly.ExternalLink | 2;

    /// <summary>A rectangle in UE cm with the neighbours of its south, east, north and west edge.</summary>
    private sealed record Rect(double X0, double Y0, double X1, double Y1, double Z, ushort S = 0, ushort E = 0, ushort N = 0, ushort W = 0, byte Area = 63);

    /// <summary>The Detour tile of cell (gx, gy) with the rectangles as polygons, as Recast stores them.</summary>
    private static NavSourceTile Tile(int gx, int gy, int layer, params Rect[] rects)
    {
        var (tx, ty) = (-(gx + 1), -(gy + 1));
        var bmin = new RecastPoint(tx * Size, -1000, ty * Size);
        var vertices = new List<RecastPoint>();
        var polys = new List<NavSourcePoly>();
        var details = new List<NavDetail>();
        var tris = new List<byte[]>();
        foreach (var r in rects)
        {
            var first = (ushort)vertices.Count;
            foreach (var (x, y) in new[] { (r.X0, r.Y0), (r.X1, r.Y0), (r.X1, r.Y1), (r.X0, r.Y1) })
            {
                vertices.Add(new RecastPoint(-x - bmin.X, r.Z - bmin.Y, -y - bmin.Z));
            }

            polys.Add(new NavSourcePoly(
                new ushort[] { first, (ushort)(first + 1), (ushort)(first + 2), (ushort)(first + 3), 0, 0 },
                new ushort[] { r.S, r.E, r.N, r.W, 0, 0 },
                4,
                r.Area));
            details.Add(new NavDetail(0, (uint)tris.Count, 0, 2));
            tris.Add(new byte[] { 0, 1, 2, 0 });
            tris.Add(new byte[] { 0, 2, 3, 0 });
        }

        return new NavSourceTile(tx, ty, layer, bmin, vertices.ToArray(), polys.ToArray(), details.ToArray(), Array.Empty<RecastPoint>(), tris.ToArray());
    }

    private static NavMeshData Build(params NavSourceTile[] tiles) => NavMeshBuilder.Build(Layout, tiles, 0);

    /// <summary>Two squares side by side in one tile, linked both ways.</summary>
    private static NavSourceTile Pair() => Tile(0, 0, 0, new Rect(0, 0, 100, 100, 0, E: 2), new Rect(100, 0, 200, 100, 10, W: 1));

    /// <summary>
    /// The payload the server's reader is tested with (<c>PAIR_PAYLOAD</c> in
    /// crates/ro-content/src/navmesh/tests/read.rs): the two sides of the format are pinned to the same bytes.
    /// </summary>
    private const string PairPayload =
        "000000000000000002000000"
        + "000000000000000000000000" + "640000000000000000000000" + "000000006400000000000000" + "9cffffff0000000000000000"
        + "640000009cffffff0a000000" + "640000000000000000000000" + "000000006400000000000000" + "9cffffff0000000000000000"
        + "0404" + "3f3f" + "0101"
        + "00000000" + "01000000" + "01000000" + "01000000" + "01000000" + "01000000" + "01000000" + "01000000"
        + "01000000" + "ffffffff"
        + "0103"
        + "00000000"
        + "ffffffff";

    [Fact]
    public void A_file_has_the_bytes_the_server_reads()
    {
        var mesh = Build(Pair());
        var file = NavMeshFile.Encode(mesh, out var payload);
        Assert.Equal(PairPayload, Convert.ToHexStringLower(payload));

        Assert.Equal("RONM"u8.ToArray(), file[..4]);
        Assert.Equal(new byte[] { 1, 0, 1, 0 }, file[4..8]);
        Assert.Equal(BitConverter.GetBytes(NavMeshFile.Crc32(file.AsSpan(12))), file[8..12]);
        Assert.Equal(BitConverter.GetBytes(400f), file[12..16]);
        Assert.Equal(BitConverter.GetBytes(0.0), file[16..24]);
        Assert.Equal(BitConverter.GetBytes(0.0), file[24..32]);
        Assert.Equal(BitConverter.GetBytes(35f), file[32..36]);
        Assert.Equal(BitConverter.GetBytes(144f), file[36..40]);
        Assert.Equal(BitConverter.GetBytes(35f), file[40..44]);
        var counts = new[] { 1, 8, 2, 8, 2, payload.Length, file.Length - NavMeshFile.HeaderSize };
        Assert.Equal(counts.SelectMany(c => BitConverter.GetBytes(c)).ToArray(), file[44..72]);
        Assert.Equal(file, NavMeshFile.Encode(Build(Pair()), out _));
    }

    [Fact]
    public void The_checksum_is_the_usual_crc_32()
    {
        Assert.Equal(0xCBF43926u, NavMeshFile.Crc32("123456789"u8));
        Assert.Equal(0u, NavMeshFile.Crc32(ReadOnlySpan<byte>.Empty));
    }

    [Fact]
    public void Border_edges_link_where_they_overlap_at_one_height()
    {
        // West of the border one square; east of it a low half, a half 500 cm up, and one more 20 cm up in a second layer.
        var mesh = Build(
            Tile(1, 0, 1, new Rect(400, 50, 500, 100, 20, W: West)),
            Tile(1, 0, 0, new Rect(400, 0, 500, 50, 0, W: West), new Rect(400, 50, 500, 100, 500, W: West)),
            Tile(0, 0, 0, new Rect(300, 0, 400, 100, 0, E: East)));
        Assert.Equal(new[] { new NavCell(0, 0, 1), new NavCell(1, 0, 3) }, mesh.Cells);
        Assert.Equal(new[] { new NavLink(1, 1, 0, 32768), new NavLink(3, 1, 32768, 65535) }, mesh.Polygons[0].Links);
        Assert.Equal(new[] { new NavLink(0, 3, 0, 65535) }, mesh.Polygons[1].Links);
        Assert.Empty(mesh.Polygons[2].Links);
        Assert.Equal(new[] { new NavLink(0, 3, 0, 65535) }, mesh.Polygons[3].Links);
        Assert.Equal(0, mesh.Stats.OneWayLinks);
    }

    [Fact]
    public void Tiles_link_to_the_north_and_not_through_a_closed_edge()
    {
        var south = new Rect(0, 300, 100, 400, 0, N: North);
        Assert.Equal(new[] { new NavLink(1, 2, 0, 65535) }, Build(Tile(0, 0, 0, south), Tile(0, 1, 0, new Rect(0, 400, 100, 500, 0, S: South))).Polygons[0].Links);
        Assert.Empty(Build(Tile(0, 0, 0, south), Tile(0, 1, 0, new Rect(0, 400, 100, 500, 0))).Polygons[0].Links);
    }

    [Fact]
    public void A_clockwise_polygon_is_turned_round_with_its_links()
    {
        var tile = Pair();
        var first = tile.Polys[0];

        // Corners south-west, north-west, north-east, south-east: the shared edge is number 2, from north to south.
        tile.Polys[0] = first with { Verts = new ushort[] { 0, 3, 2, 1, 0, 0 }, Neighbours = new ushort[] { 0, 0, 2, 0, 0, 0 } };
        var mesh = Build(tile);
        var corners = mesh.Polygons[0].Corners.Select(c => mesh.Vertices[c]).ToArray();
        Assert.Equal(new[] { new NavVertex(100, 0, 0), new NavVertex(100, 100, 0), new NavVertex(0, 100, 0), new NavVertex(0, 0, 0) }, corners);
        Assert.Equal(new[] { new NavLink(1, 0, 0, 65535) }, mesh.Polygons[0].Links);
    }

    [Fact]
    public void Null_areas_links_of_the_mesh_and_empty_polygons_are_left_out()
    {
        const byte OffMesh = 1 << 6;
        var mesh = Build(Tile(
            0,
            0,
            0,
            new Rect(0, 0, 100, 100, 0, E: 2),
            new Rect(100, 0, 200, 100, 0, E: 3, W: 1, Area: 0),
            new Rect(200, 0, 300, 100, 0, W: 2),
            new Rect(0, 200, 100, 300, 0, Area: OffMesh | 63),
            new Rect(200, 200, 200, 300, 0)));
        Assert.Equal(2, mesh.Polygons.Length);
        Assert.All(mesh.Polygons, p => Assert.Empty(p.Links));
        Assert.Equal((1, 1, 1), (mesh.Stats.NullAreaPolygons, mesh.Stats.OffMeshPolygons, mesh.Stats.PolygonsWithoutArea));
    }

    [Fact]
    public void A_link_without_a_way_back_is_left_out_and_counted()
    {
        var mesh = Build(Tile(0, 0, 0, new Rect(0, 0, 100, 100, 0, E: 2), new Rect(100, 0, 200, 100, 0)));
        Assert.All(mesh.Polygons, p => Assert.Empty(p.Links));
        Assert.Equal(1, mesh.Stats.OneWayLinks);
    }

    [Fact]
    public void Corners_are_rounded_to_whole_cm_and_the_largest_move_is_kept()
    {
        var mesh = Build(Tile(0, 0, 0, new Rect(0, 0, 100.25, 100, 0)));
        Assert.Contains(new NavVertex(100, 100, 0), mesh.Vertices);
        Assert.Equal(0.25, mesh.Stats.MaxRoundingCm);
    }

    [Fact]
    public void A_polygon_out_of_its_cell_or_across_itself_stops_the_export_and_a_bent_one_is_cut()
    {
        Assert.Throws<ExportException>(() => Build(Tile(0, 0, 0, new Rect(300, 0, 402, 100, 0))));
        Assert.NotEmpty(Build(Tile(0, 0, 0, new Rect(300, 0, 401, 100, 0))).Polygons);
        var bent = Pair();
        bent.Vertices[2] = bent.Vertices[2] with { X = bent.Vertices[2].X + 60, Z = bent.Vertices[2].Z + 60 };
        var cut = Build(bent);
        Assert.Equal((3, 1), (cut.Polygons.Length, cut.Stats.PolygonsMadeConvex));

        var crossed = Pair();
        (crossed.Vertices[1], crossed.Vertices[2]) = (crossed.Vertices[2], crossed.Vertices[1]);
        crossed.Vertices[3] = crossed.Vertices[3] with { Z = crossed.Vertices[3].Z + 50 };
        Assert.Throws<ExportException>(() => Build(crossed));
    }
}
