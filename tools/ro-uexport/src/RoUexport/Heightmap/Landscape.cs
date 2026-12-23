namespace RoUexport.Heightmap;

/// <summary>
/// The vertex heights of one landscape component, in landscape-local units (one unit = one quad height,
/// before the actor's Z scale), row-major (y, then x), <c>(SizeQuads + 1)^2</c> values.
/// </summary>
internal sealed record LandscapeComponentHeights(int SectionBaseX, int SectionBaseY, int SizeQuads, float[] LocalZ);

/// <summary>Decoding of the cooked landscape heightmap texture (docs/phase-4/ground-height.md section 2b).</summary>
internal static class LandscapeTexture
{
    /// <summary>The 16-bit height of the mid level (local height 0).</summary>
    public const int MidValue = 32768;

    /// <summary>UE <c>LANDSCAPE_ZSCALE</c> = 1/128: local height units per 16-bit step.</summary>
    public const float ZScale = 1f / 128f;

    /// <summary>Bytes per texel of <c>PF_B8G8R8A8</c> (order B, G, R, A).</summary>
    public const int BytesPerTexel = 4;

    /// <summary>The local height of a texel: <c>(R &lt;&lt; 8 | G - 32768) / 128</c>.</summary>
    public static float LocalZ(byte r, byte g) => ((r << 8 | g) - MidValue) * ZScale;

    /// <summary>
    /// The component's vertex heights from mip 0 of its heightmap texture. <paramref name="offsetX"/> and
    /// <paramref name="offsetY"/> are the texel offset of the component (<c>HeightmapScaleBias.Z/W</c> times the
    /// texture size). With several subsections the texture holds <c>numSubsections^2</c> blocks of
    /// <c>subsectionSizeQuads + 1</c> texels; the vertex on a shared edge is read from the later block.
    /// </summary>
    public static float[] DecodeComponent(byte[] bgra, int texWidth, int texHeight, int offsetX, int offsetY, int componentSizeQuads, int subsectionSizeQuads, int numSubsections)
    {
        if (numSubsections < 1 || subsectionSizeQuads < 1 || componentSizeQuads != subsectionSizeQuads * numSubsections)
        {
            throw new ExportException($"landscape component layout {componentSizeQuads} = {subsectionSizeQuads} x {numSubsections} is inconsistent");
        }

        var block = subsectionSizeQuads + 1;
        var span = block * numSubsections;
        if (offsetX < 0 || offsetY < 0 || offsetX + span > texWidth || offsetY + span > texHeight)
        {
            throw new ExportException($"landscape component texels [{offsetX}, {offsetX + span}) x [{offsetY}, {offsetY + span}) exceed the {texWidth} x {texHeight} heightmap");
        }

        if (bgra.Length < (long)texWidth * texHeight * BytesPerTexel)
        {
            throw new ExportException($"landscape heightmap mip 0 holds {bgra.Length} bytes, {texWidth} x {texHeight} x {BytesPerTexel} expected");
        }

        var n = componentSizeQuads + 1;
        var result = new float[n * n];
        for (var y = 0; y < n; y++)
        {
            var ty = offsetY + Texel(y, subsectionSizeQuads, numSubsections);
            for (var x = 0; x < n; x++)
            {
                var tx = offsetX + Texel(x, subsectionSizeQuads, numSubsections);
                var i = ((ty * texWidth) + tx) * BytesPerTexel;
                result[(y * n) + x] = LocalZ(bgra[i + 2], bgra[i + 1]);
            }
        }

        return result;
    }

    /// <summary>The texel column (or row) of component vertex <paramref name="v"/>.</summary>
    private static int Texel(int v, int subsectionSizeQuads, int numSubsections)
    {
        var sub = Math.Min(v / subsectionSizeQuads, numSubsections - 1);
        return (sub * (subsectionSizeQuads + 1)) + (v - (sub * subsectionSizeQuads));
    }
}

/// <summary>
/// One landscape actor in world space: the transform of its root component (location, rotation, scale) and
/// its components, keyed by their quad offset. A landscape vertex (x, y) with local height h is at
/// <c>loc + R * (scale.X * x, scale.Y * y, scale.Z * h)</c>, R the UE rotation matrix of (pitch, yaw, roll).
/// </summary>
internal sealed class LandscapeSurface
{
    private readonly Dictionary<(int, int), LandscapeComponentHeights> _components = new();
    private readonly int _size;
    private readonly double[] _ax;
    private readonly double[] _ay;
    private readonly double[] _az;

    public LandscapeSurface(double locX, double locY, double locZ, double scaleX, double scaleY, double scaleZ, IReadOnlyCollection<LandscapeComponentHeights> components)
        : this(locX, locY, locZ, 0, 0, 0, scaleX, scaleY, scaleZ, components)
    {
    }

    public LandscapeSurface(double locX, double locY, double locZ, double pitch, double yaw, double roll, double scaleX, double scaleY, double scaleZ, IReadOnlyCollection<LandscapeComponentHeights> components)
    {
        if (components.Count == 0)
        {
            throw new ExportException("a landscape without components");
        }

        if (!(scaleX > 0 && scaleY > 0))
        {
            throw new ExportException($"landscape scale {scaleX} x {scaleY} is not positive");
        }

        LocX = locX;
        LocY = locY;
        LocZ = locZ;
        ScaleX = scaleX;
        ScaleY = scaleY;
        ScaleZ = scaleZ;
        IsRotated = pitch != 0 || yaw != 0 || roll != 0;
        (_ax, _ay, _az) = Axes(pitch, yaw, roll);
        _size = components.First().SizeQuads;
        foreach (var c in components)
        {
            if (c.SizeQuads != _size)
            {
                throw new ExportException($"landscape components of {c.SizeQuads} and {_size} quads in one actor");
            }

            if (c.SectionBaseX % _size != 0 || c.SectionBaseY % _size != 0)
            {
                throw new ExportException($"landscape component at ({c.SectionBaseX}, {c.SectionBaseY}) is off the {_size}-quad grid");
            }

            if (!_components.TryAdd((c.SectionBaseX / _size, c.SectionBaseY / _size), c))
            {
                throw new ExportException($"two landscape components at ({c.SectionBaseX}, {c.SectionBaseY})");
            }
        }

        double minX = double.MaxValue, minY = double.MaxValue, maxX = double.MinValue, maxY = double.MinValue;
        var n = _size + 1;
        foreach (var c in _components.Values.OrderBy(c => c.SectionBaseY).ThenBy(c => c.SectionBaseX))
        {
            for (var y = 0; y < n; y++)
            {
                for (var x = 0; x < n; x++)
                {
                    var (wx, wy, _) = World(c.SectionBaseX + x, c.SectionBaseY + y, c.LocalZ[(y * n) + x]);
                    (minX, minY, maxX, maxY) = (Math.Min(minX, wx), Math.Min(minY, wy), Math.Max(maxX, wx), Math.Max(maxY, wy));
                }
            }
        }

        (MinX, MinY, MaxX, MaxY) = (minX, minY, maxX, maxY);
    }

    public double LocX { get; }

    public double LocY { get; }

    public double LocZ { get; }

    public double ScaleX { get; }

    public double ScaleY { get; }

    public double ScaleZ { get; }

    public bool IsRotated { get; }

    /// <summary>World XY bounds of every vertex.</summary>
    public double MinX { get; }

    public double MinY { get; }

    public double MaxX { get; }

    public double MaxY { get; }

    public int ComponentCount => _components.Count;

    /// <summary>The axes of UE's <c>FRotationMatrix(FRotator(pitch, yaw, roll))</c>, degrees; rows X, Y, Z.</summary>
    public static (double[] X, double[] Y, double[] Z) Axes(double pitch, double yaw, double roll)
    {
        static (double S, double C) SinCos(double degrees)
        {
            var r = degrees * Math.PI / 180;
            return (Math.Sin(r), Math.Cos(r));
        }

        var (sp, cp) = SinCos(pitch);
        var (sy, cy) = SinCos(yaw);
        var (sr, cr) = SinCos(roll);
        if (pitch == 0 && yaw == 0 && roll == 0)
        {
            return (new[] { 1.0, 0, 0 }, new[] { 0, 1.0, 0 }, new[] { 0, 0, 1.0 });
        }

        return (
            new[] { cp * cy, cp * sy, sp },
            new[] { (sr * sp * cy) - (cr * sy), (sr * sp * sy) + (cr * cy), -sr * cp },
            new[] { -((cr * sp * cy) + (sr * sy)), (cy * sr) - (cr * sp * sy), cr * cp });
    }

    /// <summary>World position of landscape quad coordinates (qx, qy) with local height h.</summary>
    public (double X, double Y, double Z) World(double qx, double qy, double h)
    {
        var lx = qx * ScaleX;
        var ly = qy * ScaleY;
        var lz = h * ScaleZ;
        return (
            LocX + (lx * _ax[0]) + (ly * _ay[0]) + (lz * _az[0]),
            LocY + (lx * _ax[1]) + (ly * _ay[1]) + (lz * _az[1]),
            LocZ + (lx * _ax[2]) + (ly * _ay[2]) + (lz * _az[2]));
    }

    /// <summary>
    /// Every quad as its two triangles in world space, on UE's landscape triangulation: each quad is split
    /// along its (0, 0)-(1, 1) diagonal into (00, 11, 10) and (00, 01, 11). Components in (y, x) order.
    /// </summary>
    public IEnumerable<Triangle> Triangles()
    {
        var n = _size + 1;
        foreach (var c in _components.Values.OrderBy(c => c.SectionBaseY).ThenBy(c => c.SectionBaseX))
        {
            for (var y = 0; y < _size; y++)
            {
                for (var x = 0; x < _size; x++)
                {
                    var p00 = World(c.SectionBaseX + x, c.SectionBaseY + y, c.LocalZ[(y * n) + x]);
                    var p10 = World(c.SectionBaseX + x + 1, c.SectionBaseY + y, c.LocalZ[(y * n) + x + 1]);
                    var p01 = World(c.SectionBaseX + x, c.SectionBaseY + y + 1, c.LocalZ[((y + 1) * n) + x]);
                    var p11 = World(c.SectionBaseX + x + 1, c.SectionBaseY + y + 1, c.LocalZ[((y + 1) * n) + x + 1]);
                    yield return new Triangle(p00.X, p00.Y, p00.Z, p11.X, p11.Y, p11.Z, p10.X, p10.Y, p10.Z);
                    yield return new Triangle(p00.X, p00.Y, p00.Z, p01.X, p01.Y, p01.Z, p11.X, p11.Y, p11.Z);
                }
            }
        }
    }

    /// <summary>
    /// The world height at (x, y) of an unrotated landscape, on the triangulation of <see cref="Triangles"/>.
    /// False outside every component. (The reference of the triangle sampling; the export rasterises the triangles.)
    /// </summary>
    public bool TryHeight(double x, double y, out double z)
    {
        if (IsRotated)
        {
            throw new ExportException("TryHeight of a rotated landscape");
        }

        z = 0;
        var qx = (x - LocX) / ScaleX;
        var qy = (y - LocY) / ScaleY;
        var cx = (int)Math.Floor(qx / _size);
        var cy = (int)Math.Floor(qy / _size);
        if (!TryComponent(qx, qy, cx, cy, out var c))
        {
            return false;
        }

        var lx = qx - c.SectionBaseX;
        var ly = qy - c.SectionBaseY;
        var ix = Math.Clamp((int)Math.Floor(lx), 0, _size - 1);
        var iy = Math.Clamp((int)Math.Floor(ly), 0, _size - 1);
        var fx = lx - ix;
        var fy = ly - iy;
        var n = _size + 1;
        double h00 = c.LocalZ[(iy * n) + ix], h10 = c.LocalZ[(iy * n) + ix + 1];
        double h01 = c.LocalZ[((iy + 1) * n) + ix], h11 = c.LocalZ[((iy + 1) * n) + ix + 1];
        var local = fx >= fy
            ? h00 + (fx * (h10 - h00)) + (fy * (h11 - h10))
            : h00 + (fy * (h01 - h00)) + (fx * (h11 - h01));
        z = LocZ + (local * ScaleZ);
        return true;
    }
    /// <summary>
    /// The component holding quad position (qx, qy). A point exactly on a component's far edge (where
    /// <c>floor</c> names the next component) belongs to the component it closes when there is no next one.
    /// </summary>
    private bool TryComponent(double qx, double qy, int cx, int cy, out LandscapeComponentHeights c)
    {
        var onX = qx == (double)cx * _size;
        var onY = qy == (double)cy * _size;
        return _components.TryGetValue((cx, cy), out c!)
            || (onX && _components.TryGetValue((cx - 1, cy), out c!))
            || (onY && _components.TryGetValue((cx, cy - 1), out c!))
            || (onX && onY && _components.TryGetValue((cx - 1, cy - 1), out c!));
    }

    /// <summary>
    /// Vertices on an edge shared by two components must hold the same height in both (UE keeps the
    /// borders welded). Returns the number of shared edge vertices that differ: a check of the decode.
    /// </summary>
    public long SharedEdgeMismatches()
    {
        long mismatches = 0;
        var n = _size + 1;
        foreach (var ((cx, cy), c) in _components)
        {
            if (_components.TryGetValue((cx + 1, cy), out var right))
            {
                for (var y = 0; y < n; y++)
                {
                    if (c.LocalZ[(y * n) + _size] != right.LocalZ[y * n])
                    {
                        mismatches++;
                    }
                }
            }

            if (_components.TryGetValue((cx, cy + 1), out var down))
            {
                for (var x = 0; x < n; x++)
                {
                    if (c.LocalZ[(_size * n) + x] != down.LocalZ[x])
                    {
                        mismatches++;
                    }
                }
            }
        }

        return mismatches;
    }
}
