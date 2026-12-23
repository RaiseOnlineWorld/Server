using RoUexport;
using RoUexport.Heightmap;
using Xunit;

namespace RoUexport.Tests;

/// <summary>The ground-height export (docs/tools/ro-uexport.md section 10) on synthetic landscapes and navmeshes.</summary>
public sealed class HeightmapTests
{
    /// <summary>A B8G8R8A8 texture whose texel (x, y) holds the 16-bit height <paramref name="height"/>(x, y).</summary>
    private static byte[] Texture(int w, int h, Func<int, int, int> height)
    {
        var bytes = new byte[w * h * LandscapeTexture.BytesPerTexel];
        for (var y = 0; y < h; y++)
        {
            for (var x = 0; x < w; x++)
            {
                var v = height(x, y);
                var i = ((y * w) + x) * LandscapeTexture.BytesPerTexel;
                bytes[i] = 0x11; // B: normal, ignored
                bytes[i + 1] = (byte)(v & 0xFF); // G: low byte
                bytes[i + 2] = (byte)(v >> 8); // R: high byte
                bytes[i + 3] = 0x22; // A: normal, ignored
            }
        }

        return bytes;
    }

    private static int Raw(double local) => (int)Math.Round((local * 128) + 32768);

    [Fact]
    public void Texel_height_is_r_high_g_low_around_32768_over_128()
    {
        Assert.Equal(0f, LandscapeTexture.LocalZ(0x80, 0x00));
        Assert.Equal(-4f / 128f, LandscapeTexture.LocalZ(0x7F, 0xFC));
        Assert.Equal(1f, LandscapeTexture.LocalZ(0x80, 0x80));
        Assert.Equal(-256f, LandscapeTexture.LocalZ(0x00, 0x00));
    }

    [Fact]
    public void One_subsection_component_reads_its_block_at_the_texel_offset()
    {
        // 8 x 8 texture, component of 3 quads (4 x 4 vertices) at texel offset (4, 2).
        var tex = Texture(8, 8, (x, y) => Raw((x * 10) + y));
        var z = LandscapeTexture.DecodeComponent(tex, 8, 8, 4, 2, 3, 3, 1);
        Assert.Equal(16, z.Length);
        for (var y = 0; y < 4; y++)
        {
            for (var x = 0; x < 4; x++)
            {
                Assert.Equal(((x + 4) * 10) + y + 2, z[(y * 4) + x]);
            }
        }
    }

    [Fact]
    public void Two_subsections_skip_the_duplicated_shared_edge_texel()
    {
        // Component of 4 quads in 2 x 2 subsections of 2 quads: 6 x 6 texels, vertex 2 is texel 3 (block 1, first).
        var tex = Texture(6, 6, (x, y) => Raw((x * 10) + y));
        var z = LandscapeTexture.DecodeComponent(tex, 6, 6, 0, 0, 4, 2, 2);
        int[] texelOf = { 0, 1, 3, 4, 5 };
        for (var y = 0; y < 5; y++)
        {
            for (var x = 0; x < 5; x++)
            {
                Assert.Equal((texelOf[x] * 10) + texelOf[y], z[(y * 5) + x]);
            }
        }
    }

    [Fact]
    public void A_component_outside_its_texture_or_with_a_bad_layout_is_refused()
    {
        var tex = Texture(4, 4, (_, _) => Raw(0));
        Assert.Throws<ExportException>(() => LandscapeTexture.DecodeComponent(tex, 4, 4, 1, 0, 3, 3, 1));
        Assert.Throws<ExportException>(() => LandscapeTexture.DecodeComponent(tex, 4, 4, 0, 0, 3, 2, 2));
        Assert.Throws<ExportException>(() => LandscapeTexture.DecodeComponent(new byte[10], 4, 4, 0, 0, 3, 3, 1));
    }

    private static LandscapeComponentHeights Component(int baseX, int baseY, int size, Func<int, int, double> local)
    {
        var n = size + 1;
        var z = new float[n * n];
        for (var y = 0; y < n; y++)
        {
            for (var x = 0; x < n; x++)
            {
                z[(y * n) + x] = (float)local(baseX + x, baseY + y);
            }
        }

        return new LandscapeComponentHeights(baseX, baseY, size, z);
    }

    [Fact]
    public void Landscape_quads_split_along_the_00_11_diagonal()
    {
        // One quad, only corner (1, 1) raised to 100: the 00-11 diagonal gives 50 at the centre,
        // the other diagonal would give 0.
        var c = Component(0, 0, 1, (x, y) => x == 1 && y == 1 ? 100 : 0);
        var s = new LandscapeSurface(0, 0, 0, 1, 1, 1, new[] { c });
        Assert.True(s.TryHeight(0.5, 0.5, out var centre));
        Assert.Equal(50, centre, 9);
        Assert.True(s.TryHeight(0.75, 0.25, out var lower));
        Assert.Equal(25, lower, 9);
        Assert.True(s.TryHeight(0.25, 0.75, out var upper));
        Assert.Equal(25, upper, 9);
        Assert.True(s.TryHeight(0.9, 0.1, out var nearX));
        Assert.Equal(10, nearX, 9);
    }

    [Fact]
    public void Landscape_world_height_applies_the_actor_location_and_scale()
    {
        // Local height = 2x + 3y on two 4-quad components; actor at (1000, -500, 70), 50 cm quads, Z scale 100.
        Func<int, int, double> plane = (x, y) => (2 * x) + (3 * y);
        var comps = new[] { Component(0, 0, 4, plane), Component(4, 0, 4, plane) };
        var s = new LandscapeSurface(1000, -500, 70, 50, 50, 100, comps);
        Assert.Equal((1000.0, -500.0, 1400.0, -300.0), (s.MinX, s.MinY, s.MaxX, s.MaxY));
        Assert.Equal(0, s.SharedEdgeMismatches());
        foreach (var (qx, qy) in new[] { (0.0, 0.0), (1.3, 2.7), (5.5, 0.25), (8.0, 4.0), (3.99, 3.99) })
        {
            Assert.True(s.TryHeight(1000 + (qx * 50), -500 + (qy * 50), out var z));
            Assert.Equal(70 + (((2 * qx) + (3 * qy)) * 100), z, 6);
        }

        Assert.False(s.TryHeight(999, -400, out _));
        Assert.False(s.TryHeight(1100, -299 + 100, out _));
    }

    [Fact]
    public void Shared_edge_mismatches_count_unwelded_border_vertices()
    {
        var a = Component(0, 0, 2, (_, _) => 0);
        var b = Component(2, 0, 2, (x, y) => x == 2 && y == 1 ? 5 : 0);
        Assert.Equal(1, new LandscapeSurface(0, 0, 0, 1, 1, 1, new[] { a, b }).SharedEdgeMismatches());
    }

    [Fact]
    public void Navmesh_detail_triangles_are_offset_by_bmin_and_converted_to_unreal_space()
    {
        // Recast (x, y up, z) -> UE (-x, -z, y). One square polygon (4 verts) with one detail vertex.
        var bmin = new RecastPoint(1000, -50, 2000);
        RecastPoint[] verts = { new(0, 10, 0), new(100, 10, 0), new(100, 10, 100), new(0, 10, 100) };
        var poly = new NavPoly(new ushort[] { 0, 1, 2, 3, 0, 0 }, 4, 63);
        var offMesh = new NavPoly(new ushort[] { 0, 1, 0, 0, 0, 0 }, 2, (byte)((1 << 6) | 63));
        var nullPoly = new NavPoly(new ushort[] { 0, 1, 2, 0, 0, 0 }, 3, 0);
        var details = new[] { new NavDetail(0, 0, 1, 2), new NavDetail(0, 2, 0, 1), new NavDetail(0, 3, 0, 1) };
        RecastPoint[] detailVerts = { new(50, 40, 50) };
        byte[][] tris = { new byte[] { 0, 1, 4, 0 }, new byte[] { 2, 3, 4, 0 }, new byte[] { 0, 1, 0, 0 }, new byte[] { 0, 1, 2, 0 } };
        var tile = new NavTile(bmin, verts, new[] { poly, offMesh, nullPoly }, details, detailVerts, tris);

        var result = Navmesh.Triangles(tile, nullArea: 0).ToList();

        Assert.Equal(2, result.Count);
        Assert.Equal(new Triangle(-1000, -2000, -40, -1100, -2000, -40, -1050, -2050, -10), result[0]);
        Assert.Equal(new Triangle(-1100, -2100, -40, -1000, -2100, -40, -1050, -2050, -10), result[1]);
        Assert.Equal(3, Navmesh.Triangles(tile, nullArea: null).Count());
    }

    [Fact]
    public void Grid_origin_is_a_multiple_of_the_cell_and_covers_the_bounds()
    {
        var g = GridSpec.Covering(-250, 130, 1010, 330, 100);
        Assert.Equal(new GridSpec(-300, 100, 100, 14, 3), g);
        Assert.Equal(-250, g.CenterX(0));
        Assert.Equal(1050, g.CenterX(13));
        Assert.Throws<ExportException>(() => GridSpec.Covering(0, 0, 0, 10, 100));
    }

    private static LandscapeSurface Flat(double z, double size) =>
        new(0, 0, z, 100, 100, 1, new[] { Component(0, 0, (int)size, (_, _) => 0) });

    [Fact]
    public void Landscape_only_grid_has_one_layer_per_covered_cell()
    {
        var spec = GridSpec.Covering(0, 0, 400, 300, 100);
        var s = new GridSampler(spec);
        s.AddLandscape(new LandscapeSurface(0, 0, 12.3, 100, 100, 1, new[] { Component(0, 0, 3, (x, y) => x * 10) }));
        var grid = s.Build(35);
        Assert.Equal(12, grid.Counts.Length);
        // Columns 0..2 lie on the 3-quad landscape (x up to 300); column 3 does not.
        Assert.Equal(new byte[] { 1, 1, 1, 0, 1, 1, 1, 0, 1, 1, 1, 0 }, grid.Counts);
        // Centre x = 50, 150, 250 cm = 0.5, 1.5, 2.5 quads: local 5, 15, 25 -> 12.3 + local.
        Assert.Equal(new[] { 17, 27, 37, 17, 27, 37, 17, 27, 37 }, grid.HeightsCm);
        Assert.Equal(9, s.Stats.LayersLandscapeOnly);
    }

    [Fact]
    public void Navmesh_within_the_merge_distance_of_the_landscape_takes_the_landscape_height()
    {
        var spec = GridSpec.Covering(0, 0, 200, 100, 100);
        var s = new GridSampler(spec);
        s.AddLandscape(Flat(0, 2));
        s.AddTriangle(new Triangle(0, 0, 30, 200, 0, 30, 0, 100, 30)); // covers centre (50, 50) only
        s.AddTriangle(new Triangle(0, 0, 500, 300, 0, 500, 0, 300, 500)); // a floor 5 m up over both cells
        var grid = s.Build(35);
        Assert.Equal(new byte[] { 2, 2 }, grid.Counts);
        Assert.Equal(new[] { 0, 500, 0, 500 }, grid.HeightsCm);
        Assert.Equal(1, s.Stats.LayersWithLandscape);
        Assert.Equal(30, s.Stats.NavMinusLandscape.Single().Key);
        Assert.Equal(2, s.Stats.LayersNavmeshOnly);
    }

    [Fact]
    public void Navmesh_only_layers_take_the_highest_sample_of_the_layer()
    {
        var spec = GridSpec.Covering(0, 0, 100, 100, 100);
        var s = new GridSampler(spec);
        s.AddTriangle(new Triangle(0, 0, 10, 100, 0, 10, 0, 100, 10));
        s.AddTriangle(new Triangle(0, 0, 40.4, 100, 0, 40.4, 0, 100, 40.4));
        s.AddTriangle(new Triangle(0, 0, 400, 100, 0, 400, 0, 100, 400));
        var grid = s.Build(35);
        Assert.Equal(new byte[] { 2 }, grid.Counts);
        Assert.Equal(new[] { 40, 400 }, grid.HeightsCm);
    }

    [Fact]
    public void A_triangle_without_xy_area_gives_no_sample()
    {
        var s = new GridSampler(GridSpec.Covering(0, 0, 100, 100, 100));
        s.AddTriangle(new Triangle(0, 50, 0, 100, 50, 0, 50, 50, 100));
        Assert.Empty(s.Build(35).HeightsCm);
        Assert.Equal(1, s.Stats.NavmeshTriangles);
        Assert.Equal(0, s.Stats.NavmeshSamples);
    }

    [Fact]
    public void Rozh_file_round_trips_and_pins_its_header()
    {
        var spec = new GridSpec(-1000, 2000, 100, 3, 2);
        var grid = new LayeredGrid(spec, new byte[] { 1, 0, 2, 1, 1, 0 }, new[] { -50, -40, 65000, 7, -50 });
        var file = ZoneHeightFile.Encode(grid, out var payload);

        // Header (52 bytes): magic, version 1, flags 1 (deflate), origin, cell, size, base, layers, lengths.
        Assert.Equal("ROZH"u8.ToArray(), file[..4]);
        Assert.Equal(new byte[] { 1, 0, 1, 0 }, file[4..8]);
        Assert.Equal(BitConverter.GetBytes(-1000.0), file[8..16]);
        Assert.Equal(BitConverter.GetBytes(2000.0), file[16..24]);
        Assert.Equal(BitConverter.GetBytes(100f), file[24..28]);
        Assert.Equal(BitConverter.GetBytes(3u), file[28..32]);
        Assert.Equal(BitConverter.GetBytes(2u), file[32..36]);
        Assert.Equal(BitConverter.GetBytes(-50), file[36..40]);
        Assert.Equal(BitConverter.GetBytes(5u), file[40..44]);
        Assert.Equal(BitConverter.GetBytes(16u), file[44..48]);
        Assert.Equal(BitConverter.GetBytes((uint)(file.Length - ZoneHeightFile.HeaderSize)), file[48..52]);

        // Payload: counts, then u16 offsets from the base as wrapping deltas: 0, 10, 65050 - 10, 57 - 65050, 0 - 57.
        Assert.Equal(new byte[] { 1, 0, 2, 1, 1, 0, 0, 0, 10, 0, 0x10, 0xFE, 0x1F, 0x02, 0xC7, 0xFF }, payload);

        var back = ZoneHeightFile.Decode(file);
        Assert.Equal(spec, back.Spec);
        Assert.Equal(grid.Counts, back.Counts);
        Assert.Equal(grid.HeightsCm, back.HeightsCm);
    }

    [Fact]
    public void Rozh_file_refuses_a_span_beyond_u16_and_a_damaged_file()
    {
        var spec = new GridSpec(0, 0, 100, 1, 1);
        Assert.Throws<ExportException>(() => ZoneHeightFile.Encode(new LayeredGrid(spec, new byte[] { 2 }, new[] { 0, 65536 }), out _));
        var file = ZoneHeightFile.Encode(new LayeredGrid(spec, new byte[] { 2 }, new[] { 0, 65535 }), out _);
        Assert.Equal(new[] { 0, 65535 }, ZoneHeightFile.Decode(file).HeightsCm);
        Assert.Throws<ExportException>(() => ZoneHeightFile.Decode(file[..^1]));
        var bad = (byte[])file.Clone();
        bad[0] = (byte)'X';
        Assert.Throws<ExportException>(() => ZoneHeightFile.Decode(bad));
    }

    [Fact]
    public void Encoding_is_byte_reproducible()
    {
        var spec = new GridSpec(0, 0, 50, 64, 64);
        var counts = Enumerable.Range(0, spec.Cells).Select(i => (byte)(i % 3)).ToArray();
        var heights = Enumerable.Range(0, counts.Sum(c => c)).Select(i => (i * 37 % 5000) - 2000).ToArray();
        var grid = new LayeredGrid(spec, counts, heights);
        Assert.Equal(ZoneHeightFile.Encode(grid, out _), ZoneHeightFile.Encode(grid, out _));
    }

    [Fact]
    public void Rotation_axes_follow_ue_frotationmatrix()
    {
        var (x, y, z) = LandscapeSurface.Axes(0, 90, 0);
        Assert.Equal(new[] { 0.0, 1, 0 }, x.Select(v => Math.Round(v, 12)));
        Assert.Equal(new[] { -1.0, 0, 0 }, y.Select(v => Math.Round(v, 12)));
        Assert.Equal(new[] { 0.0, 0, 1 }, z.Select(v => Math.Round(v, 12)));
        (x, y, z) = LandscapeSurface.Axes(90, 0, 0);
        Assert.Equal(new[] { 0.0, 0, 1 }, x.Select(v => Math.Round(v, 12)));
        Assert.Equal(new[] { 0.0, 1, 0 }, y.Select(v => Math.Round(v, 12)));
        Assert.Equal(new[] { -1.0, 0, 0 }, z.Select(v => Math.Round(v, 12)));
    }

    [Fact]
    public void A_rotated_landscape_is_sampled_through_its_world_triangles()
    {
        // Yaw 90: quad x runs along world +Y, quad y along world -X. Local height 10 per quad along x.
        var s = new LandscapeSurface(0, 0, 0, 0, 90, 0, 100, 100, 1, new[] { Component(0, 0, 2, (x, _) => 10 * x) });
        Assert.True(s.IsRotated);
        Assert.Equal((-200.0, 0.0, 0.0, 200.0), (Math.Round(s.MinX, 9), Math.Round(s.MinY, 9), Math.Round(s.MaxX, 9), Math.Round(s.MaxY, 9)));
        var sampler = new GridSampler(GridSpec.Covering(-200, 0, 0, 200, 100));
        sampler.AddLandscape(s);
        var grid = sampler.Build(35);
        // Cell centres x = -150, -50 (quad y 1.5, 0.5), y = 50, 150 (quad x 0.5, 1.5): heights 5 and 15.
        Assert.Equal(new byte[] { 1, 1, 1, 1 }, grid.Counts);
        Assert.Equal(new[] { 5, 5, 15, 15 }, grid.HeightsCm);
        Assert.Equal(4, sampler.Stats.LandscapeSamples);
    }

    [Fact]
    public void A_cell_centre_on_a_shared_triangle_edge_takes_one_landscape_sample()
    {
        // 100 cm quads offset by half a cell: the centre (50, 50) is the vertex (1, 1) that six triangles share.
        var s = new LandscapeSurface(-50, -50, 0, 100, 100, 1, new[] { Component(0, 0, 2, (x, y) => x + y) });
        var sampler = new GridSampler(GridSpec.Covering(0, 0, 100, 100, 100));
        sampler.AddLandscape(s);
        var grid = sampler.Build(0);
        Assert.Equal(new byte[] { 1 }, grid.Counts);
        Assert.Equal(new[] { 2 }, grid.HeightsCm);
        Assert.Equal(1, sampler.Stats.LandscapeSamples);
    }

    [Fact]
    public void The_sampler_rasterises_quads_along_the_00_11_diagonal()
    {
        // The same raised corner as above, through the world triangles the export uses: 50 at the quad centre.
        var c = Component(0, 0, 1, (x, y) => x == 1 && y == 1 ? 100 : 0);
        var sampler = new GridSampler(new GridSpec(0, 0, 1, 1, 1));
        sampler.AddLandscape(new LandscapeSurface(0, 0, 0, 1, 1, 1, new[] { c }));
        Assert.Equal(new[] { 50 }, sampler.Build(0).HeightsCm);
    }

    private static byte[] Header(Action<byte[]> edit)
    {
        var file = ZoneHeightFile.Encode(new LayeredGrid(new GridSpec(0, 0, 100, 2, 1), new byte[] { 1, 0 }, new[] { 7 }), out _);
        edit(file);
        return file;
    }

    [Fact]
    public void Rozh_reader_refuses_headers_it_must_not_allocate_for()
    {
        Assert.Equal(new[] { 7 }, ZoneHeightFile.Decode(Header(_ => { })).HeightsCm);
        void Refused(Action<byte[]> edit) => Assert.Throws<ExportException>(() => ZoneHeightFile.Decode(Header(edit)));
        Refused(f => BitConverter.GetBytes(double.NaN).CopyTo(f, 8));
        Refused(f => BitConverter.GetBytes(double.PositiveInfinity).CopyTo(f, 16));
        Refused(f => BitConverter.GetBytes(0f).CopyTo(f, 24));
        Refused(f => BitConverter.GetBytes(-100f).CopyTo(f, 24));
        Refused(f => BitConverter.GetBytes(float.NaN).CopyTo(f, 24));
        Refused(f => BitConverter.GetBytes(0u).CopyTo(f, 28));
        Refused(f => BitConverter.GetBytes(0u).CopyTo(f, 32));
        // width * height overflows u32 but not u64: the lengths no longer match.
        Refused(f => { BitConverter.GetBytes(uint.MaxValue).CopyTo(f, 28); BitConverter.GetBytes(uint.MaxValue).CopyTo(f, 32); });
        // A huge consistent payload claim from a few compressed bytes: refused before the allocation.
        Refused(f => { BitConverter.GetBytes(60000u).CopyTo(f, 28); BitConverter.GetBytes(60000u).CopyTo(f, 32); BitConverter.GetBytes(0u).CopyTo(f, 40); BitConverter.GetBytes(3_600_000_000u).CopyTo(f, 44); });
        Refused(f => BitConverter.GetBytes(int.MaxValue).CopyTo(f, 36));
        // A damaged DEFLATE stream is an ExportException, not an InvalidDataException.
        Refused(f => { for (var i = ZoneHeightFile.HeaderSize; i < f.Length; i++) { f[i] = 0xFF; } });
    }

    [Fact]
    public void Ground_rule_takes_the_highest_layer_within_a_step_else_the_nearest_lower_on_a_tie()
    {
        int[] layers = { 0, 100, 400 };
        int Pick(double z, double step) => LayeredGrid.TryPick(layers, z, step, out var g) ? g : int.MinValue;
        Assert.Equal(100, Pick(120, 35)); // standing on 100
        Assert.Equal(100, Pick(70, 35)); // 100 is one step up from 70
        Assert.Equal(0, Pick(60, 35)); // 100 is out of reach: the ground below
        Assert.Equal(400, Pick(1600, 35)); // a spawner metres up: the surface under it
        Assert.Equal(0, Pick(-50, 35)); // below every layer: the nearest
        Assert.Equal(0, Pick(-20, 0)); // step 0 (no navmesh): nothing at or below, nearest
        Assert.Equal(5, LayeredGrid.TryPick(new[] { 5, 15 }, -100, 0, out var low) ? low : int.MinValue); // all above: the nearest
        Assert.False(LayeredGrid.TryPick(ReadOnlySpan<int>.Empty, 0, 35, out _));
    }

    [Fact]
    public void Grid_lookup_refuses_non_finite_and_outside_positions()
    {
        var grid = ZoneHeightFile.Decode(ZoneHeightFile.Encode(new LayeredGrid(new GridSpec(-200, 0, 100, 2, 2), new byte[] { 1, 2, 0, 1 }, new[] { 1, 2, 3, 4 }), out _));
        Assert.Equal(1, grid.CellOf(-50, 50));
        Assert.Equal(new[] { 2, 3 }, grid.Layers(1).ToArray());
        Assert.Equal(new[] { 4 }, grid.Layers(grid.CellOf(-1, 199)).ToArray());
        Assert.Equal(-1, grid.CellOf(double.NaN, 0));
        Assert.Equal(-1, grid.CellOf(0, double.PositiveInfinity));
        Assert.Equal(-1, grid.CellOf(0, 50));
        Assert.Equal(-1, grid.CellOf(-201, 50));
        Assert.True(grid.Layers(-1).IsEmpty);
        Assert.False(grid.TryGround(-150, 150, 10, 35, out _));
    }

    [Fact]
    public void Navmesh_cell_height_is_the_gcd_of_the_vertex_height_offsets()
    {
        static NavTile T(params double[] ys) => new(new RecastPoint(0, -55.5, 0), ys.Select(y => new RecastPoint(0, y, 0)).ToArray(), Array.Empty<NavPoly>(), Array.Empty<NavDetail>(), Array.Empty<RecastPoint>(), Array.Empty<byte[]>());
        Assert.Equal(10, HeightmapExporter.CellHeight(new[] { T(0, 140, 100), T(170, 30) }));
        Assert.Null(HeightmapExporter.CellHeight(new[] { T(0, 0) }));
        Assert.Null(HeightmapExporter.CellHeight(new[] { T(10, 12.5) }));
    }
    [Fact]
    public void Level_package_maps_to_its_game_path_and_file()
    {
        Assert.Equal(("/Game/Maps/Dorion/L_Dorion", "Dorion/L_Dorion.rozh"), HeightmapExporter.Names("RiseOnline/Content/Maps/Dorion/L_Dorion.umap"));
        Assert.Equal(("/Game/Maps/L_SoloDungeon", "L_SoloDungeon.rozh"), HeightmapExporter.Names("RiseOnline/Content/Maps/L_SoloDungeon.umap"));
        Assert.Throws<ExportException>(() => HeightmapExporter.Names("RiseOnline/Content/MMO/X.uasset"));
    }
}
