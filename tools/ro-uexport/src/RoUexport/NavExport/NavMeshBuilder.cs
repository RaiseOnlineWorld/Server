using RoUexport.Heightmap;

namespace RoUexport.NavExport;

/// <summary>
/// Builds the server's navmesh from the cooked Detour tiles: the ground polygons in UE space, their links inside a
/// tile, and across tile borders the links Detour makes when it loads a tile (<c>dtNavMesh::connectExtLinks</c>, UE
/// 5.8 <c>DetourNavMesh.cpp</c>); the cooked tiles hold no border links.
/// </summary>
internal sealed class NavMeshBuilder
{
    /// <summary>Detour <c>DT_VERTS_PER_POLYGON</c>.</summary>
    private const int MaxCorners = 6;

    /// <summary>Detour's slack for two border edges on one line and for the shortest overlap, cm.</summary>
    private const double BorderSlack = 0.01;

    /// <summary>How far a corner may lie outside its cell after rounding, cm; the server's reader allows the same.</summary>
    private const double CellSlack = 1;

    private readonly NavLayout _layout;
    private readonly int? _nullArea;
    private readonly NavSourceTile[] _tiles;

    /// <summary>The number of every source polygon in the export, by tile and polygon index; -1 for one left out.</summary>
    private readonly int[][] _numbers;
    private readonly Dictionary<(int X, int Y), List<int>> _tilesAt = new();
    private readonly NavBuildStats _stats = new();
    private readonly List<NavVertex> _vertices = new();

    private NavMeshBuilder(NavLayout layout, IEnumerable<NavSourceTile> tiles, int? nullArea)
    {
        _layout = layout;
        _nullArea = nullArea;

        // OrderBy is stable: tiles of one place and layer keep the order of the package.
        _tiles = tiles.OrderBy(CellY).ThenBy(CellX).ThenBy(t => t.Layer).ToArray();
        _numbers = new int[_tiles.Length][];
    }

    public static NavMeshData Build(NavLayout layout, IEnumerable<NavSourceTile> tiles, int? nullArea) =>
        new NavMeshBuilder(layout, tiles, nullArea).Run();

    /// <summary>Tile X covers [X, X + 1) tile sizes along -UE X, so it is column -(X + 1).</summary>
    private static int CellX(NavSourceTile tile) => -(tile.X + 1);

    private static int CellY(NavSourceTile tile) => -(tile.Y + 1);

    private NavMeshData Run()
    {
        var cells = NumberPolygons();
        var polygons = new List<NavPolygon>();
        for (var t = 0; t < _tiles.Length; t++)
        {
            var vertexNumbers = new Dictionary<ushort, int>();
            for (var p = 0; p < _tiles[t].Polys.Length; p++)
            {
                if (_numbers[t][p] >= 0)
                {
                    polygons.Add(Polygon(t, p, vertexNumbers));
                }
            }
        }

        return ConvexParts.Split(new NavMeshData(_layout, cells, _vertices.ToArray(), WithWaysBack(polygons), _stats));
    }

    private NavCell[] NumberPolygons()
    {
        var cells = new List<NavCell>();
        var total = 0;
        for (var t = 0; t < _tiles.Length; t++)
        {
            var tile = _tiles[t];
            var before = total;
            _numbers[t] = new int[tile.Polys.Length];
            for (var p = 0; p < tile.Polys.Length; p++)
            {
                _numbers[t][p] = IsKept(tile, tile.Polys[p]) ? total++ : -1;
            }

            if (!_tilesAt.TryGetValue((tile.X, tile.Y), out var here))
            {
                here = new List<int>();
                _tilesAt.Add((tile.X, tile.Y), here);
            }

            here.Add(t);
            if (total == before)
            {
                continue;
            }

            var last = cells.Count - 1;
            if (last >= 0 && cells[last].Gx == CellX(tile) && cells[last].Gy == CellY(tile))
            {
                cells[last] = cells[last] with { Polygons = cells[last].Polygons + total - before };
            }
            else
            {
                cells.Add(new NavCell(CellX(tile), CellY(tile), total - before));
            }
        }

        return cells.ToArray();
    }

    /// <summary>A ground polygon of an area one may enter; the others are counted.</summary>
    private bool IsKept(NavSourceTile tile, NavSourcePoly poly)
    {
        if (Navmesh.PolyType(poly.AreaAndType) != Navmesh.GroundPolyType)
        {
            _stats.OffMeshPolygons++;
            return false;
        }

        if (Navmesh.Area(poly.AreaAndType) == _nullArea)
        {
            _stats.NullAreaPolygons++;
            return false;
        }

        if (poly.VertCount is < 3 or > MaxCorners)
        {
            throw new ExportException($"navmesh {tile.Name}: a ground polygon has {poly.VertCount} vertices");
        }

        if (Area2(Enumerable.Range(0, poly.VertCount).Select(c => Rounded(tile.Vertex(poly.Verts[c]))).ToArray()) == 0)
        {
            _stats.PolygonsWithoutArea++;
            return false;
        }

        return true;
    }

    private NavPolygon Polygon(int t, int p, Dictionary<ushort, int> vertexNumbers)
    {
        var tile = _tiles[t];
        var poly = tile.Polys[p];
        var corners = new int[poly.VertCount];
        var links = new List<NavLink>();
        for (var c = 0; c < corners.Length; c++)
        {
            corners[c] = VertexNumber(tile, poly.Verts[c], vertexNumbers);
            var neighbour = poly.Neighbours[c];
            if ((neighbour & NavSourcePoly.ExternalLink) != 0)
            {
                AddBorderLinks(links, t, p, c, neighbour & NavSourcePoly.SideMask);
            }
            else if (neighbour != 0)
            {
                if (neighbour > tile.Polys.Length)
                {
                    throw new ExportException($"navmesh {tile.Name}: polygon {p} has the neighbour {neighbour - 1} of {tile.Polys.Length}");
                }

                var target = _numbers[t][neighbour - 1];
                if (target >= 0)
                {
                    links.Add(new NavLink(target, (byte)c, 0, ushort.MaxValue));
                }
            }
        }

        var points = corners.Select(c => _vertices[c]).ToArray();
        if (Area2(points) < 0)
        {
            Array.Reverse(corners);
            Array.Reverse(points);
            links = links.Select(l => Reversed(l, corners.Length)).ToList();
        }

        CheckPlace(tile, p, points);
        if (links.Count > byte.MaxValue)
        {
            throw new ExportException($"navmesh {tile.Name}: polygon {p} has {links.Count} links, more than the {byte.MaxValue} the file holds");
        }

        return new NavPolygon(corners, (byte)Navmesh.Area(poly.AreaAndType), links.OrderBy(l => l.Edge).ThenBy(l => l.Lo).ThenBy(l => l.Target).ToArray());
    }

    private int VertexNumber(NavSourceTile tile, ushort index, Dictionary<ushort, int> numbers)
    {
        if (numbers.TryGetValue(index, out var number))
        {
            return number;
        }

        var exact = Navmesh.ToUnreal(tile.Vertex(index));
        var vertex = Rounded(tile.Vertex(index));
        _stats.MaxRoundingCm = Math.Max(
            _stats.MaxRoundingCm,
            Math.Max(Math.Abs(exact.X - vertex.X), Math.Max(Math.Abs(exact.Y - vertex.Y), Math.Abs(exact.Z - vertex.Z))));
        number = _vertices.Count;
        _vertices.Add(vertex);
        numbers.Add(index, number);
        return number;
    }

    /// <summary>
    /// The links over border edge <paramref name="edge"/> on <paramref name="side"/> (0 is Recast +X, 2 +Z, 4 -X, 6 -Z)
    /// into every layer of the tile behind it (<c>findConnectingPolys</c>).
    /// </summary>
    private void AddBorderLinks(List<NavLink> links, int t, int p, int edge, int side)
    {
        var tile = _tiles[t];
        var (dx, dy) = side switch
        {
            0 => (1, 0),
            2 => (0, 1),
            4 => (-1, 0),
            6 => (0, -1),
            _ => throw new ExportException($"navmesh {tile.Name}: polygon {p} has a border edge on side {side}"),
        };
        if (!_tilesAt.TryGetValue((tile.X + dx, tile.Y + dy), out var behind))
        {
            return;
        }

        var own = BorderEdge.Of(tile, tile.Polys[p], edge, side);
        var opposite = NavSourcePoly.ExternalLink | ((side + 4) & 7);
        foreach (var other in behind)
        {
            var target = _tiles[other];
            for (var q = 0; q < target.Polys.Length; q++)
            {
                if (_numbers[other][q] < 0)
                {
                    continue;
                }

                var poly = target.Polys[q];
                for (var e = 0; e < poly.VertCount; e++)
                {
                    if (poly.Neighbours[e] != opposite)
                    {
                        continue;
                    }

                    var theirs = BorderEdge.Of(target, poly, e, side);
                    if (!Connects(own, tile, p, theirs, target, q, side))
                    {
                        continue;
                    }

                    var (lo, hi) = own.Shares(Math.Max(own.Low, theirs.Low), Math.Min(own.High, theirs.High));
                    if (lo < hi)
                    {
                        links.Add(new NavLink(_numbers[other][q], (byte)edge, lo, hi));
                    }

                    // Detour takes one edge of each polygon.
                    break;
                }
            }
        }
    }

    /// <summary>Detour's <c>findConnectingPolys</c> test with <c>overlapSlabs</c>.</summary>
    private bool Connects(BorderEdge a, NavSourceTile tileA, int polyA, BorderEdge b, NavSourceTile tileB, int polyB, int side)
    {
        if (Math.Abs(a.Line - b.Line) > BorderSlack)
        {
            return false;
        }

        var low = Math.Max(a.Low, b.Low);
        var high = Math.Min(a.High, b.High);
        if (high - low < BorderSlack)
        {
            return false;
        }

        var climb = (double)_layout.AgentClimb;
        var atLow = b.HeightAt(low) - a.HeightAt(low);
        var atHigh = b.HeightAt(high) - a.HeightAt(high);
        if (atLow * atHigh < 0)
        {
            return true;
        }

        var nearLow = Math.Abs(atLow) <= climb * 2;
        var nearHigh = Math.Abs(atHigh) <= climb * 2;
        if (nearLow == nearHigh)
        {
            return nearLow;
        }

        // Near at one end only: the detailed heights decide there.
        var at = nearLow ? low : high;
        var alongZ = side is 0 or 4;
        double Detail(NavSourceTile tile, int poly, double line) =>
            alongZ ? tile.DetailHeight(poly, line, at) : tile.DetailHeight(poly, at, line);
        return Math.Abs(Detail(tileA, polyA, a.Line) - Detail(tileB, polyB, b.Line)) <= climb;
    }

    /// <summary>Leaves out the links whose target has none back: the server refuses a mesh with one-way links.</summary>
    private NavPolygon[] WithWaysBack(List<NavPolygon> polygons)
    {
        var ways = new HashSet<(int From, int To)>();
        for (var i = 0; i < polygons.Count; i++)
        {
            foreach (var link in polygons[i].Links)
            {
                ways.Add((i, link.Target));
            }
        }

        var result = new NavPolygon[polygons.Count];
        for (var i = 0; i < result.Length; i++)
        {
            var links = polygons[i].Links.Where(l => ways.Contains((l.Target, i))).ToArray();
            _stats.OneWayLinks += polygons[i].Links.Length - links.Length;
            result[i] = polygons[i] with { Links = links };
        }

        return result;
    }

    /// <summary>The link of a polygon whose corner order was turned round.</summary>
    private static NavLink Reversed(NavLink link, int corners) => link with
    {
        Edge = (byte)((corners + corners - 2 - link.Edge) % corners),
        Lo = (ushort)(ushort.MaxValue - link.Hi),
        Hi = (ushort)(ushort.MaxValue - link.Lo),
    };

    private void CheckPlace(NavSourceTile tile, int p, NavVertex[] points)
    {
        var left = (CellX(tile) * _layout.TileSize) - _layout.OriginX;
        var low = (CellY(tile) * _layout.TileSize) - _layout.OriginZ;
        if (points.Any(c => c.X < left - CellSlack || c.X > left + _layout.TileSize + CellSlack || c.Y < low - CellSlack || c.Y > low + _layout.TileSize + CellSlack))
        {
            throw new ExportException($"navmesh {tile.Name}: polygon {p} leaves the cell at ({left}, {low}): {string.Join(" ", points)}");
        }
    }

    private static NavVertex Rounded(RecastPoint point)
    {
        var (x, y, z) = Navmesh.ToUnreal(point);
        return new NavVertex(Whole(x), Whole(y), Whole(z));
    }

    private static int Whole(double value) => checked((int)Math.Round(value, MidpointRounding.AwayFromZero));

    /// <summary>Twice the signed area of the triangle: positive when <paramref name="c"/> is left of a to b.</summary>
    internal static long Turn(NavVertex a, NavVertex b, NavVertex c) =>
        (((long)b.X - a.X) * ((long)c.Y - a.Y)) - (((long)b.Y - a.Y) * ((long)c.X - a.X));

    private static long Area2(NavVertex[] points)
    {
        long sum = 0;
        for (var i = 2; i < points.Length; i++)
        {
            sum += Turn(points[0], points[i - 1], points[i]);
        }

        return sum;
    }

    /// <summary>
    /// An edge on a tile border (Detour's "slab"): the coordinate of the border line, the edge's ends along it, low to
    /// high, with their heights, and where the polygon's own first and second corner lie.
    /// </summary>
    private readonly record struct BorderEdge(double Line, double First, double Second, double FirstY, double SecondY)
    {
        public double Low => Math.Min(First, Second);

        public double High => Math.Max(First, Second);

        public static BorderEdge Of(NavSourceTile tile, NavSourcePoly poly, int edge, int side)
        {
            var a = tile.Vertex(poly.Verts[edge]);
            var b = tile.Vertex(poly.Verts[(edge + 1) % poly.VertCount]);
            return side is 0 or 4
                ? new BorderEdge(a.X, a.Z, b.Z, a.Y, b.Y)
                : new BorderEdge(a.Z, a.X, b.X, a.Y, b.Y);
        }

        public double HeightAt(double along) => FirstY + ((SecondY - FirstY) * (along - First) / (Second - First));

        /// <summary>The part between two places along the line as shares from the first to the second corner.</summary>
        public (ushort Lo, ushort Hi) Shares(double from, double to)
        {
            var (a, b) = (Share(from), Share(to));
            return a <= b ? (a, b) : (b, a);
        }

        private ushort Share(double along) =>
            (ushort)Math.Round(Math.Clamp((along - First) / (Second - First), 0, 1) * ushort.MaxValue, MidpointRounding.AwayFromZero);
    }
}
