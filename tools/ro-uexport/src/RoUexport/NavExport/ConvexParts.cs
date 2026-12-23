namespace RoUexport.NavExport;

/// <summary>
/// Cuts the few polygons that are not convex into convex parts. Recast's border simplification leaves such polygons in
/// the cooked meshes (client 2026-12-17, Dorion: a notch of 19 cm); the server's reader takes convex ones only, because
/// a path may cross a polygon in a straight line only then. The parts cover the polygon exactly: no ground is added or
/// lost, and the cuts are open edges.
/// </summary>
internal static class ConvexParts
{
    /// <summary>A part: its corners as positions in the polygon, counter-clockwise.</summary>
    /// <returns>One part with every corner for a convex polygon; null for a polygon that crosses itself.</returns>
    public static List<int[]>? Of(IReadOnlyList<NavVertex> points)
    {
        // An edge without a length after rounding has no direction and no link of any width: its corner goes.
        var rest = Enumerable.Range(0, points.Count).Where(i => !SamePlace(points[i], points[(i + 1) % points.Count])).ToList();
        var parts = new List<int[]>();
        while (!IsConvex(rest, points))
        {
            var ear = rest.Count > 3 ? Ear(rest, points) : -1;
            if (ear < 0)
            {
                return null;
            }

            parts.Add(new[] { rest[(ear + rest.Count - 1) % rest.Count], rest[ear], rest[(ear + 1) % rest.Count] });
            rest.RemoveAt(ear);
        }

        parts.Add(rest.ToArray());
        return parts;
    }

    /// <summary>The mesh with every polygon convex; a mesh that is convex already comes back as it is.</summary>
    public static NavMeshData Split(NavMeshData mesh)
    {
        var parts = new List<int[]>[mesh.Polygons.Length];
        var firstPart = new int[mesh.Polygons.Length];
        var total = 0;
        for (var p = 0; p < parts.Length; p++)
        {
            var points = mesh.Polygons[p].Corners.Select(c => mesh.Vertices[c]).ToArray();
            parts[p] = Of(points) ?? throw new ExportException($"polygon {p} crosses itself: {string.Join(" ", points)}");
            firstPart[p] = total;
            total += parts[p].Count;
            if (parts[p].Count > 1 || parts[p][0].Length < points.Length)
            {
                mesh.Stats.PolygonsMadeConvex++;
            }
        }

        if (mesh.Stats.PolygonsMadeConvex == 0)
        {
            return mesh;
        }

        var polygons = new List<NavPolygon>(total);
        for (var p = 0; p < parts.Length; p++)
        {
            var source = mesh.Polygons[p];
            for (var k = 0; k < parts[p].Count; k++)
            {
                var part = parts[p][k];
                var links = new List<NavLink>();
                for (var e = 0; e < part.Length; e++)
                {
                    var (from, to) = (part[e], part[(e + 1) % part.Length]);
                    var sibling = parts[p].FindIndex(o => HasEdge(o, to, from));
                    if (sibling >= 0)
                    {
                        links.Add(new NavLink(firstPart[p] + sibling, (byte)e, 0, ushort.MaxValue));
                        continue;
                    }

                    // An edge of the polygon itself; where a corner without an edge was left out, its last edge.
                    var edge = (to + source.Corners.Length - 1) % source.Corners.Length;
                    foreach (var link in source.Links.Where(l => l.Edge == from || l.Edge == edge).Distinct())
                    {
                        links.Add(link with { Edge = (byte)e, Target = firstPart[link.Target] + PartBehind(mesh, parts, p, link) });
                    }
                }

                polygons.Add(new NavPolygon(
                    part.Select(c => source.Corners[c]).ToArray(),
                    source.Area,
                    links.OrderBy(l => l.Edge).ThenBy(l => l.Lo).ThenBy(l => l.Target).ToArray()));
            }
        }

        var cells = new NavCell[mesh.Cells.Length];
        var first = 0;
        for (var c = 0; c < cells.Length; c++)
        {
            var end = first + mesh.Cells[c].Polygons;
            cells[c] = mesh.Cells[c] with { Polygons = (end < firstPart.Length ? firstPart[end] : total) - firstPart[first] };
            first = end;
        }

        return mesh with { Cells = cells, Polygons = polygons.ToArray() };
    }

    /// <summary>Which part of the target the link leads into: the one with the edge that leads back.</summary>
    private static int PartBehind(NavMeshData mesh, List<int[]>[] parts, int from, NavLink link)
    {
        var behind = parts[link.Target];
        if (behind.Count == 1)
        {
            return 0;
        }

        // Two polygons can touch along two edges: the way back that lies nearest is this link's.
        var here = Middle(mesh, mesh.Polygons[from], link);
        var back = mesh.Polygons[link.Target].Links.Where(l => l.Target == from)
            .MinBy(l => Distance(here, Middle(mesh, mesh.Polygons[link.Target], l)));
        var corners = mesh.Polygons[link.Target].Corners.Length;
        var part = behind.FindIndex(o => HasEdge(o, back.Edge, (back.Edge + 1) % corners));
        return part >= 0 ? part : throw new ExportException($"polygon {link.Target}: no part has the edge {back.Edge}");
    }

    private static (double X, double Y) Middle(NavMeshData mesh, NavPolygon polygon, NavLink link)
    {
        var (a, b) = (mesh.Vertices[polygon.Corners[link.Edge]], mesh.Vertices[polygon.Corners[(link.Edge + 1) % polygon.Corners.Length]]);
        var share = (link.Lo + (double)link.Hi) / 2 / ushort.MaxValue;
        return (a.X + ((b.X - (double)a.X) * share), a.Y + ((b.Y - (double)a.Y) * share));
    }

    private static double Distance((double X, double Y) a, (double X, double Y) b) => Math.Pow(a.X - b.X, 2) + Math.Pow(a.Y - b.Y, 2);

    private static bool HasEdge(int[] part, int from, int to) =>
        Enumerable.Range(0, part.Length).Any(i => part[i] == from && part[(i + 1) % part.Length] == to);

    private static bool SamePlace(NavVertex a, NavVertex b) => a.X == b.X && a.Y == b.Y;

    private static bool IsConvex(List<int> corners, IReadOnlyList<NavVertex> points)
    {
        long area = 0;
        for (var i = 0; i < corners.Count; i++)
        {
            var (a, b) = (points[corners[i]], points[corners[(i + 1) % corners.Count]]);
            if (SamePlace(a, b) || corners.Any(c => NavMeshBuilder.Turn(a, b, points[c]) < 0))
            {
                return false;
            }

            area += NavMeshBuilder.Turn(points[corners[0]], a, b);
        }

        return area > 0;
    }

    /// <summary>The first corner whose triangle turns left, holds no other corner and leaves an area behind.</summary>
    private static int Ear(List<int> corners, IReadOnlyList<NavVertex> points)
    {
        for (var i = 0; i < corners.Count; i++)
        {
            var (before, at, after) = ((i + corners.Count - 1) % corners.Count, i, (i + 1) % corners.Count);
            var (a, b, c) = (points[corners[before]], points[corners[at]], points[corners[after]]);
            if (NavMeshBuilder.Turn(a, b, c) <= 0)
            {
                continue;
            }

            var free = Enumerable.Range(0, corners.Count).Where(j => j != before && j != at && j != after).Select(j => points[corners[j]])
                .All(o => NavMeshBuilder.Turn(a, b, o) < 0 || NavMeshBuilder.Turn(b, c, o) < 0 || NavMeshBuilder.Turn(c, a, o) < 0);
            if (free)
            {
                return i;
            }
        }

        return -1;
    }
}
