using RoUexport.Heightmap;

namespace RoUexport.NavExport;

/// <summary>One cell of the exported mesh: column, row and its number of polygons.</summary>
internal readonly record struct NavCell(int Gx, int Gy, int Polygons);

/// <summary>A vertex in UE world space, whole cm.</summary>
internal readonly record struct NavVertex(int X, int Y, int Z);

/// <summary>
/// A way from one polygon into another: over which edge, and the open part of that edge as shares of its length
/// (0 its first corner, <see cref="ushort.MaxValue"/> its second).
/// </summary>
internal readonly record struct NavLink(int Target, byte Edge, ushort Lo, ushort Hi);

/// <summary>A polygon: vertex numbers, counter-clockwise with X to the right and Y up, the Recast area id and the links by edge.</summary>
internal sealed record NavPolygon(int[] Corners, byte Area, NavLink[] Links);

/// <summary>What the build left out or changed; written to the manifest.</summary>
internal sealed record NavBuildStats
{
    public int NullAreaPolygons { get; set; }

    public int OffMeshPolygons { get; set; }

    public int PolygonsWithoutArea { get; set; }

    /// <summary>Polygons that were not convex and were cut into convex parts (<see cref="ConvexParts"/>).</summary>
    public int PolygonsMadeConvex { get; set; }

    /// <summary>Border links whose target has none back (Detour takes the first matching edge of a polygon only).</summary>
    public int OneWayLinks { get; set; }

    /// <summary>The largest distance a vertex moved along an axis when it was rounded to whole cm.</summary>
    public double MaxRoundingCm { get; set; }
}

/// <summary>
/// The navmesh of one level as the server uses it (docs/tools/ro-uexport.md section 11a). Cells ascend by row, then
/// column; the polygons follow the cells.
/// </summary>
internal sealed record NavMeshData(NavLayout Layout, NavCell[] Cells, NavVertex[] Vertices, NavPolygon[] Polygons, NavBuildStats Stats)
{
    /// <summary>The corner of cell (0, 0) in UE space: Recast X and Z point against UE's X and Y.</summary>
    public double OriginX => 0 - Layout.OriginX;

    public double OriginY => 0 - Layout.OriginZ;
}
