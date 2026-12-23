using System.Buffers.Binary;
using System.IO.Compression;

namespace RoUexport.Heightmap;

/// <summary>
/// The <c>.rozh</c> ground-height file (docs/tools/ro-uexport.md section 10b): a fixed 52-byte header,
/// then the payload compressed with raw DEFLATE (RFC 1951). Little-endian throughout.
/// </summary>
internal static class ZoneHeightFile
{
    public const string Extension = ".rozh";

    public const ushort Version = 1;

    /// <summary>Header flag: the payload is raw DEFLATE.</summary>
    public const ushort FlagDeflate = 1;

    public const int HeaderSize = 52;

    /// <summary>The largest height above the base a layer can hold (u16 offset, whole cm).</summary>
    public const int MaxSpanCm = ushort.MaxValue;

    public static ReadOnlySpan<byte> Magic => "ROZH"u8;

    /// <summary>The payload: the layer count of every cell (u8, row-major), then each height as the
    /// difference to the previous height (i16, wrapping; the first to 0), heights being u16 offsets from the base.</summary>
    public static byte[] Payload(LayeredGrid grid, out int baseCm)
    {
        baseCm = grid.HeightsCm.Length == 0 ? 0 : grid.HeightsCm.Min();
        var payload = new byte[grid.Counts.Length + (grid.HeightsCm.Length * sizeof(ushort))];
        grid.Counts.CopyTo(payload, 0);
        ushort previous = 0;
        var at = grid.Counts.Length;
        foreach (var h in grid.HeightsCm)
        {
            var offset = h - baseCm;
            if (offset > MaxSpanCm)
            {
                throw new ExportException($"ground heights span {offset} cm, more than the {MaxSpanCm} cm a file holds");
            }

            var value = (ushort)offset;
            BinaryPrimitives.WriteUInt16LittleEndian(payload.AsSpan(at), unchecked((ushort)(value - previous)));
            previous = value;
            at += sizeof(ushort);
        }

        return payload;
    }

    /// <summary>The complete file bytes.</summary>
    public static byte[] Encode(LayeredGrid grid, out byte[] payload)
    {
        payload = Payload(grid, out var baseCm);
        byte[] compressed;
        using (var ms = new MemoryStream())
        {
            using (var deflate = new DeflateStream(ms, CompressionLevel.SmallestSize, leaveOpen: true))
            {
                deflate.Write(payload);
            }

            compressed = ms.ToArray();
        }

        var file = new byte[HeaderSize + compressed.Length];
        var s = file.AsSpan();
        Magic.CopyTo(s);
        BinaryPrimitives.WriteUInt16LittleEndian(s[4..], Version);
        BinaryPrimitives.WriteUInt16LittleEndian(s[6..], FlagDeflate);
        BinaryPrimitives.WriteDoubleLittleEndian(s[8..], grid.Spec.OriginX);
        BinaryPrimitives.WriteDoubleLittleEndian(s[16..], grid.Spec.OriginY);
        BinaryPrimitives.WriteSingleLittleEndian(s[24..], checked((float)grid.Spec.CellSize));
        BinaryPrimitives.WriteUInt32LittleEndian(s[28..], (uint)grid.Spec.Width);
        BinaryPrimitives.WriteUInt32LittleEndian(s[32..], (uint)grid.Spec.Height);
        BinaryPrimitives.WriteInt32LittleEndian(s[36..], baseCm);
        BinaryPrimitives.WriteUInt32LittleEndian(s[40..], (uint)grid.HeightsCm.Length);
        BinaryPrimitives.WriteUInt32LittleEndian(s[44..], (uint)payload.Length);
        BinaryPrimitives.WriteUInt32LittleEndian(s[48..], (uint)compressed.Length);
        compressed.CopyTo(s[HeaderSize..]);
        return file;
    }

    /// <summary>
    /// The largest DEFLATE expansion: one compressed byte inflates to at most 1032 bytes (RFC 1951: a 258-byte
    /// match costs at least 2 bits). A header whose payload is larger than this many times its compressed bytes
    /// cannot be true and is refused before anything is allocated.
    /// </summary>
    public const long MaxInflateRatio = 1032;

    /// <summary>
    /// Reads a file back: the reference reader of the format (docs/phase-4/ground-height.md section 7b); the
    /// server's reader is Task 4b's. Every check of section 7b; any failure is an <see cref="ExportException"/>.
    /// </summary>
    public static LayeredGrid Decode(byte[] file)
    {
        try
        {
            return DecodeChecked(file);
        }
        catch (Exception e) when (e is OverflowException or InvalidDataException or EndOfStreamException)
        {
            throw new ExportException($"damaged .rozh file: {e.GetType().Name}: {e.Message}", e);
        }
    }

    private static LayeredGrid DecodeChecked(byte[] file)
    {
        if (file.Length < HeaderSize || !file.AsSpan(0, 4).SequenceEqual(Magic))
        {
            throw new ExportException("not a .rozh file");
        }

        var s = file.AsSpan();
        var version = BinaryPrimitives.ReadUInt16LittleEndian(s[4..]);
        var flags = BinaryPrimitives.ReadUInt16LittleEndian(s[6..]);
        if (version != Version || flags != FlagDeflate)
        {
            throw new ExportException($".rozh version {version} flags {flags} unknown");
        }

        var originX = BinaryPrimitives.ReadDoubleLittleEndian(s[8..]);
        var originY = BinaryPrimitives.ReadDoubleLittleEndian(s[16..]);
        var cellSize = BinaryPrimitives.ReadSingleLittleEndian(s[24..]);
        var width = BinaryPrimitives.ReadUInt32LittleEndian(s[28..]);
        var height = BinaryPrimitives.ReadUInt32LittleEndian(s[32..]);
        var baseCm = BinaryPrimitives.ReadInt32LittleEndian(s[36..]);
        var layers = BinaryPrimitives.ReadUInt32LittleEndian(s[40..]);
        var payloadLength = BinaryPrimitives.ReadUInt32LittleEndian(s[44..]);
        var compressedLength = BinaryPrimitives.ReadUInt32LittleEndian(s[48..]);
        if (!double.IsFinite(originX) || !double.IsFinite(originY) || !float.IsFinite(cellSize) || !(cellSize > 0))
        {
            throw new ExportException(".rozh origin or cell size is not a finite positive grid");
        }

        if (width < 1 || height < 1)
        {
            throw new ExportException(".rozh grid has no cell");
        }

        var cells = checked((ulong)width * height);
        var expected = checked(cells + ((ulong)layers * sizeof(ushort)));
        if (HeaderSize + (long)compressedLength != file.Length || payloadLength != expected)
        {
            throw new ExportException(".rozh lengths do not match the header");
        }

        if (payloadLength > (ulong)Array.MaxLength || payloadLength > (ulong)compressedLength * (ulong)MaxInflateRatio)
        {
            throw new ExportException($".rozh payload of {payloadLength} bytes cannot come from {compressedLength} compressed bytes");
        }

        if ((long)baseCm + MaxSpanCm > int.MaxValue)
        {
            throw new ExportException(".rozh base height leaves no room for the u16 offsets");
        }

        var spec = new GridSpec(originX, originY, cellSize, (int)width, (int)height);
        var payload = new byte[payloadLength];
        using (var deflate = new DeflateStream(new MemoryStream(file, HeaderSize, (int)compressedLength), CompressionMode.Decompress))
        {
            deflate.ReadExactly(payload);
            if (deflate.ReadByte() != -1)
            {
                throw new ExportException(".rozh payload is longer than the header says");
            }
        }

        var cellCount = (int)cells;
        var counts = payload.AsSpan(0, cellCount).ToArray();
        if (counts.Sum(c => (long)c) != layers)
        {
            throw new ExportException(".rozh layer counts do not add up to the header's total");
        }

        var heights = new int[layers];
        ushort previous = 0;
        for (var i = 0; i < heights.Length; i++)
        {
            previous = unchecked((ushort)(previous + BinaryPrimitives.ReadUInt16LittleEndian(payload.AsSpan(cellCount + (i * sizeof(ushort))))));
            heights[i] = baseCm + previous;
        }

        return new LayeredGrid(spec, counts, heights);
    }
}