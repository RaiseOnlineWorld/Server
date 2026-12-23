namespace RoUexport.Heightmap;

/// <summary>
/// The cell grid of one level: cell (gx, gy) covers [OriginX + gx * CellSize, + CellSize) x
/// [OriginY + gy * CellSize, + CellSize) in UE world cm; its ground is sampled at the cell centre.
/// </summary>
internal sealed record GridSpec(double OriginX, double OriginY, double CellSize, int Width, int Height)
{
    /// <summary>The grid of <paramref name="cellSize"/> covering the bounds; the origin is a multiple of the cell size.</summary>
    public static GridSpec Covering(double minX, double minY, double maxX, double maxY, double cellSize)
    {
        if (!(cellSize > 0) || !(maxX > minX) || !(maxY > minY))
        {
            throw new ExportException($"grid bounds [{minX}, {maxX}] x [{minY}, {maxY}] with cell {cellSize} are empty");
        }

        var ox = Math.Floor(minX / cellSize) * cellSize;
        var oy = Math.Floor(minY / cellSize) * cellSize;
        var w = Math.Ceiling((maxX - ox) / cellSize);
        var h = Math.Ceiling((maxY - oy) / cellSize);
        if (w * h > int.MaxValue)
        {
            throw new ExportException($"grid of {w} x {h} cells is too large");
        }

        return new GridSpec(ox, oy, cellSize, (int)w, (int)h);
    }

    public int Cells => checked(Width * Height);

    public double CenterX(int gx) => OriginX + ((gx + 0.5) * CellSize);

    public double CenterY(int gy) => OriginY + ((gy + 0.5) * CellSize);

    public double MaxX => OriginX + (Width * CellSize);

    public double MaxY => OriginY + (Height * CellSize);
}

/// <summary>The ground layers of one level (heights in whole cm, ascending per cell).</summary>
internal sealed record LayeredGrid(GridSpec Spec, byte[] Counts, int[] HeightsCm)
{
    private int[]? _start;

    public int MaxLayers => Counts.Length == 0 ? 0 : Counts.Max();

    public long CellsWithGround => Counts.LongCount(c => c > 0);

    /// <summary>The cell holding (x, y), or -1 outside the grid or for a non-finite coordinate.</summary>
    public int CellOf(double x, double y)
    {
        if (!double.IsFinite(x) || !double.IsFinite(y))
        {
            return -1;
        }

        var gx = Math.Floor((x - Spec.OriginX) / Spec.CellSize);
        var gy = Math.Floor((y - Spec.OriginY) / Spec.CellSize);
        return gx < 0 || gy < 0 || gx >= Spec.Width || gy >= Spec.Height ? -1 : (int)((gy * Spec.Width) + gx);
    }

    /// <summary>The layers of a cell, ascending (empty for -1).</summary>
    public ReadOnlySpan<int> Layers(int cell)
    {
        if (cell < 0 || cell >= Counts.Length)
        {
            return ReadOnlySpan<int>.Empty;
        }

        _start ??= Starts(Counts);
        return HeightsCm.AsSpan(_start[cell], Counts[cell]);
    }

    /// <summary>
    /// The ground rule of docs/phase-4/ground-height.md section 7c: the highest layer at or below
    /// <c>z + step</c> (<c>step</c> = the manifest's <c>mergeDistance</c>); when there is none, the layer nearest
    /// to <c>z</c>, a tie going to the lower layer. False when the cell has no layer.
    /// </summary>
    public static bool TryPick(ReadOnlySpan<int> layers, double z, double step, out int ground)
    {
        ground = 0;
        if (layers.Length == 0)
        {
            return false;
        }

        var found = false;
        foreach (var l in layers)
        {
            if (l <= z + step)
            {
                ground = l;
                found = true;
            }
        }

        if (found)
        {
            return true;
        }

        ground = layers[0];
        foreach (var l in layers)
        {
            if (Math.Abs(l - z) < Math.Abs(ground - z))
            {
                ground = l;
            }
        }

        return true;
    }

    /// <summary>The ground under (x, y) for a position at height z (<see cref="TryPick"/>).</summary>
    public bool TryGround(double x, double y, double z, double step, out int ground) => TryPick(Layers(CellOf(x, y)), z, step, out ground);

    private static int[] Starts(byte[] counts)
    {
        var start = new int[counts.Length];
        var at = 0;
        for (var i = 0; i < counts.Length; i++)
        {
            start[i] = at;
            at = checked(at + counts[i]);
        }

        return start;
    }
}

/// <summary>Counts of one grid build, written to the manifest.</summary>
internal sealed class GridStats
{
    /// <summary>Histogram of navmesh height minus landscape height (cm, 10 cm buckets) in layers that hold both.</summary>
    public SortedDictionary<int, long> NavMinusLandscape { get; } = new();

    public long LandscapeSamples { get; set; }

    public long NavmeshSamples { get; set; }

    public long NavmeshTriangles { get; set; }

    public long LayersWithLandscape { get; set; }

    public long LayersNavmeshOnly { get; set; }

    public long LayersLandscapeOnly { get; set; }
}

/// <summary>
/// Collects the ground samples of a level at the cell centres and merges them into layers
/// (docs/phase-4/ground-height.md section 4).
/// </summary>
internal sealed class GridSampler
{
    /// <summary>Bucket width of the navmesh-minus-landscape histogram, cm.</summary>
    public const int HistogramBucketCm = 10;

    /// <summary>
    /// Floating-point slack of the inside test, in barycentric units: a cell centre on an edge shared by two
    /// triangles (exactly on a landscape diagonal, or a vertex) must not fall between them through rounding.
    /// A centre taken by both gives the same height twice (one landscape sample per cell is kept; navmesh
    /// duplicates fall in one layer).
    /// </summary>
    public const double BarycentricSlack = 1e-9;

    private readonly float[] _landscape;
    private readonly int[] _stamp;
    private int _landscapeId;
    private readonly List<(int Cell, float Z)> _extraLandscape = new();
    private int[] _navCells = new int[1024];
    private float[] _navZ = new float[1024];
    private int _navCount;

    public GridSampler(GridSpec spec)
    {
        Spec = spec;
        _landscape = new float[spec.Cells];
        _stamp = new int[spec.Cells];
        Array.Fill(_landscape, float.NaN);
    }

    public GridSpec Spec { get; }

    public GridStats Stats { get; } = new();

    /// <summary>
    /// Samples a landscape at every cell centre inside the XY projection of one of its triangles (edges
    /// included); a cell takes one sample per landscape (the first triangle that covers its centre).
    /// </summary>
    public void AddLandscape(LandscapeSurface surface)
    {
        _landscapeId++;
        foreach (var t in surface.Triangles())
        {
            Rasterize(t, landscape: true);
        }
    }

    /// <summary>Samples a navmesh triangle at every cell centre inside its XY projection (edges included).</summary>
    public void AddTriangle(Triangle t)
    {
        Stats.NavmeshTriangles++;
        Rasterize(t, landscape: false);
    }

    private void Rasterize(Triangle t, bool landscape)
    {
        var d = ((t.By - t.Cy) * (t.Ax - t.Cx)) + ((t.Cx - t.Bx) * (t.Ay - t.Cy));
        if (d == 0)
        {
            return; // no XY area (a vertical triangle): no ground sample
        }

        var (gx0, gx1) = CellRange(Math.Min(t.Ax, Math.Min(t.Bx, t.Cx)), Math.Max(t.Ax, Math.Max(t.Bx, t.Cx)), Spec.OriginX, Spec.Width);
        var (gy0, gy1) = CellRange(Math.Min(t.Ay, Math.Min(t.By, t.Cy)), Math.Max(t.Ay, Math.Max(t.By, t.Cy)), Spec.OriginY, Spec.Height);
        for (var gy = gy0; gy <= gy1; gy++)
        {
            var py = Spec.CenterY(gy);
            for (var gx = gx0; gx <= gx1; gx++)
            {
                var px = Spec.CenterX(gx);
                var l1 = (((t.By - t.Cy) * (px - t.Cx)) + ((t.Cx - t.Bx) * (py - t.Cy))) / d;
                var l2 = (((t.Cy - t.Ay) * (px - t.Cx)) + ((t.Ax - t.Cx) * (py - t.Cy))) / d;
                var l3 = 1 - l1 - l2;
                if (l1 < -BarycentricSlack || l2 < -BarycentricSlack || l3 < -BarycentricSlack)
                {
                    continue;
                }

                var cell = (gy * Spec.Width) + gx;
                var z = (float)((l1 * t.Az) + (l2 * t.Bz) + (l3 * t.Cz));
                if (!landscape)
                {
                    AddNav(cell, z);
                }
                else if (_stamp[cell] != _landscapeId)
                {
                    _stamp[cell] = _landscapeId;
                    if (float.IsNaN(_landscape[cell]))
                    {
                        _landscape[cell] = z;
                    }
                    else
                    {
                        _extraLandscape.Add((cell, z));
                    }

                    Stats.LandscapeSamples++;
                }
            }
        }
    }
    /// <summary>
    /// Merges the samples of every cell into layers: sorted ascending, a sample more than
    /// <paramref name="mergeDistance"/> above the previous one starts a new layer. A layer's height is its
    /// landscape sample when it has one (the exact terrain), else its highest navmesh sample.
    /// The merge chains: each sample is compared with the one below it, not with the layer's lowest, so a layer can
    /// span more than <paramref name="mergeDistance"/> (a slope or a stair under one cell, where every step is
    /// climbable). That is intended: a surface an agent can walk up step by step is one ground; only a gap the agent
    /// cannot step over separates two layers (docs/phase-4/ground-height.md section 4).
    /// </summary>
    public LayeredGrid Build(double mergeDistance)
    {
        Array.Sort(_navCells, _navZ, 0, _navCount);
        _extraLandscape.Sort((a, b) => a.Cell != b.Cell ? a.Cell.CompareTo(b.Cell) : a.Z.CompareTo(b.Z));
        var counts = new byte[Spec.Cells];
        var heights = new List<int>();
        var samples = new List<(float Z, bool Land)>();
        var nav = 0;
        var extra = 0;
        for (var cell = 0; cell < Spec.Cells; cell++)
        {
            samples.Clear();
            if (!float.IsNaN(_landscape[cell]))
            {
                samples.Add((_landscape[cell], true));
            }

            while (extra < _extraLandscape.Count && _extraLandscape[extra].Cell == cell)
            {
                samples.Add((_extraLandscape[extra].Z, true));
                extra++;
            }

            while (nav < _navCount && _navCells[nav] == cell)
            {
                samples.Add((_navZ[nav], false));
                nav++;
            }

            if (samples.Count == 0)
            {
                continue;
            }

            samples.Sort((a, b) => a.Z != b.Z ? a.Z.CompareTo(b.Z) : a.Land.CompareTo(b.Land));
            var layers = 0;
            var start = 0;
            for (var i = 1; i <= samples.Count; i++)
            {
                if (i < samples.Count && samples[i].Z - samples[i - 1].Z <= mergeDistance)
                {
                    continue;
                }

                heights.Add(LayerHeight(samples, start, i));
                layers++;
                start = i;
            }

            if (layers > byte.MaxValue)
            {
                throw new ExportException($"cell {cell} has {layers} ground layers (at most {byte.MaxValue})");
            }

            counts[cell] = (byte)layers;
        }

        return new LayeredGrid(Spec, counts, heights.ToArray());
    }

    /// <summary>Whole cm, midpoint away from zero.</summary>
    public static int ToCm(double z) => checked((int)Math.Round(z, MidpointRounding.AwayFromZero));

    /// <summary>The cells whose centres lie in [min, max] along one axis, clamped to the grid; empty when none.</summary>
    private (int First, int Last) CellRange(double min, double max, double origin, int count)
    {
        var first = Math.Max(0.0, Math.Ceiling(((min - origin) / Spec.CellSize) - 0.5));
        var last = Math.Min(count - 1.0, Math.Floor(((max - origin) / Spec.CellSize) - 0.5));
        return last < first ? (0, -1) : ((int)first, (int)last);
    }

    private int LayerHeight(List<(float Z, bool Land)> samples, int start, int end)
    {
        float? land = null;
        float? navTop = null;
        for (var i = start; i < end; i++)
        {
            if (samples[i].Land)
            {
                land ??= samples[i].Z;
            }
            else
            {
                navTop = samples[i].Z;
            }
        }

        if (land is { } l && navTop is { } n)
        {
            Stats.LayersWithLandscape++;
            var bucket = (int)Math.Floor((n - l) / HistogramBucketCm) * HistogramBucketCm;
            Stats.NavMinusLandscape[bucket] = Stats.NavMinusLandscape.GetValueOrDefault(bucket) + 1;
        }
        else if (land is not null)
        {
            Stats.LayersLandscapeOnly++;
        }
        else
        {
            Stats.LayersNavmeshOnly++;
        }

        return ToCm(land ?? navTop ?? throw new ExportException("an empty ground layer"));
    }

    private void AddNav(int cell, float z)
    {
        if (_navCount == _navCells.Length)
        {
            Array.Resize(ref _navCells, _navCells.Length * 2);
            Array.Resize(ref _navZ, _navZ.Length * 2);
        }

        _navCells[_navCount] = cell;
        _navZ[_navCount] = z;
        _navCount++;
        Stats.NavmeshSamples++;
    }
}
