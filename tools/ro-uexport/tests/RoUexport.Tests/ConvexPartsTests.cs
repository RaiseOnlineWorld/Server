using RoUexport.Heightmap;
using RoUexport.NavExport;
using Xunit;

namespace RoUexport.Tests;

/// <summary>Polygons that are not convex are cut, and every way in and out stays (docs/tools/ro-uexport.md section 11a).</summary>
public sealed class ConvexPartsTests
{
    private static NavVertex V(int x, int y) => new(x, y, 0);

    private static long Area2(IReadOnlyList<NavVertex> points, IEnumerable<int> part)
    {
        var p = part.Select(i => points[i]).ToArray();
        return Enumerable.Range(0, p.Length).Sum(i => NavMeshBuilder.Turn(p[0], p[i], p[(i + 1) % p.Length]));
    }

    [Fact]
    public void A_convex_polygon_stays_whole_even_with_a_straight_corner()
    {
        var points = new[] { V(0, 0), V(50, 0), V(100, 0), V(100, 100), V(0, 100) };
        Assert.Equal(new[] { 0, 1, 2, 3, 4 }, Assert.Single(ConvexParts.Of(points)!));
    }

    [Fact]
    public void The_notched_polygon_of_dorion_becomes_two_parts_of_the_same_area()
    {
        // Tile (179, 57), polygon 5 of L_Dorion, client 2026-12-17.
        var points = new[] { V(-177821, -56525), V(-177840, -56316), V(-177840, -57076), V(-177365, -56544) };
        var parts = ConvexParts.Of(points)!;
        Assert.Equal(2, parts.Count);
        Assert.All(parts, p => Assert.True(Area2(points, p) > 0));
        Assert.Equal(Area2(points, new[] { 0, 1, 2, 3 }), parts.Sum(p => Area2(points, p)));
    }

    [Fact]
    public void A_corner_that_repeats_its_neighbour_goes()
    {
        var part = Assert.Single(ConvexParts.Of(new[] { V(0, 0), V(100, 0), V(100, 0), V(0, 100) })!);
        Assert.Equal(new[] { 0, 2, 3 }, part);
    }

    [Fact]
    public void A_polygon_that_crosses_itself_is_refused()
    {
        Assert.Null(ConvexParts.Of(new[] { V(0, 0), V(100, 100), V(100, 0), V(0, 100) }));
    }

    [Fact]
    public void Ways_lead_into_the_part_that_has_the_edge_and_back()
    {
        // Polygon 0: an arrow head, its notch at (30, 50). Polygons 1 and 2 lie at its two long sides, 3 is alone.
        var vertices = new[] { V(0, 0), V(100, 50), V(0, 100), V(30, 50), V(100, 0), V(100, 100), V(300, 0), V(310, 0), V(300, 10) };
        const ushort End = ushort.MaxValue;
        var mesh = new NavMeshData(
            new NavLayout(0, 0, 400, 35, 144, 35),
            new[] { new NavCell(0, 0, 3), new NavCell(1, 0, 1) },
            vertices,
            new[]
            {
                new NavPolygon(new[] { 0, 1, 2, 3 }, 63, new[] { new NavLink(1, 0, 0, End), new NavLink(2, 1, 0, End) }),
                new NavPolygon(new[] { 0, 4, 1 }, 63, new[] { new NavLink(0, 2, 0, End) }),
                new NavPolygon(new[] { 1, 5, 2 }, 63, new[] { new NavLink(0, 2, 0, End) }),
                new NavPolygon(new[] { 6, 7, 8 }, 63, Array.Empty<NavLink>()),
            },
            new NavBuildStats());

        var split = ConvexParts.Split(mesh);

        Assert.Equal(1, split.Stats.PolygonsMadeConvex);
        Assert.Equal(new[] { new NavCell(0, 0, 4), new NavCell(1, 0, 1) }, split.Cells);
        Assert.Equal(5, split.Polygons.Length);
        // both parts of the arrow are joined, and each long side leads to its neighbour and back
        for (var p = 0; p < split.Polygons.Length; p++)
        {
            foreach (var link in split.Polygons[p].Links)
            {
                var back = Assert.Single(split.Polygons[link.Target].Links, l => l.Target == p);
                var (a, b) = (split.Polygons[p].Corners, split.Polygons[link.Target].Corners);
                Assert.Equal(a[link.Edge], b[(back.Edge + 1) % b.Length]);
                Assert.Equal(a[(link.Edge + 1) % a.Length], b[back.Edge]);
            }
        }

        Assert.Equal(new[] { 2, 2, 1, 1, 0 }, split.Polygons.Select(p => p.Links.Length));
    }
}
