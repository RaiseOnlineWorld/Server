using System.Buffers.Binary;
using System.IO.Compression;

namespace RoUexport.NavExport;

/// <summary>
/// The <c>.ronm</c> navmesh file (docs/tools/ro-uexport.md section 11b): a 72-byte header with a CRC-32, then the
/// payload compressed with raw DEFLATE (RFC 1951). Little-endian throughout. The reader is the server's
/// (<c>crates/ro-content/src/navmesh/file.rs</c>).
/// </summary>
internal static class NavMeshFile
{
    public const string Extension = ".ronm";

    public const ushort Version = 1;

    /// <summary>Header flag: the payload is raw DEFLATE.</summary>
    public const ushort FlagDeflate = 1;

    public const int HeaderSize = 72;

    /// <summary>The first byte the checksum covers: everything after the checksum itself.</summary>
    public const int CheckedFrom = 12;

    private const int ChecksumAt = 8;

    private static readonly uint[] CrcTable = MakeCrcTable();

    public static ReadOnlySpan<byte> Magic => "RONM"u8;

    /// <summary>
    /// The payload: the cells (column, row, polygons); the vertices, each as the difference to the one before it (the
    /// first to 0); the corner counts, areas and link counts of the polygons, a byte each; the corners, each as the
    /// difference to the one before it; the link targets, each as the difference to its own polygon; the edges; the
    /// starts and the ends of the open parts. Differences wrap in 32 bits.
    /// </summary>
    public static byte[] Payload(NavMeshData mesh)
    {
        using var ms = new MemoryStream();
        foreach (var c in mesh.Cells)
        {
            Write(ms, c.Gx);
            Write(ms, c.Gy);
            Write(ms, c.Polygons);
        }

        var last = default(NavVertex);
        foreach (var v in mesh.Vertices)
        {
            Write(ms, unchecked(v.X - last.X));
            Write(ms, unchecked(v.Y - last.Y));
            Write(ms, unchecked(v.Z - last.Z));
            last = v;
        }

        foreach (var p in mesh.Polygons)
        {
            ms.WriteByte(checked((byte)p.Corners.Length));
        }

        foreach (var p in mesh.Polygons)
        {
            ms.WriteByte(p.Area);
        }

        foreach (var p in mesh.Polygons)
        {
            ms.WriteByte(checked((byte)p.Links.Length));
        }

        var previous = 0;
        foreach (var corner in mesh.Polygons.SelectMany(p => p.Corners))
        {
            Write(ms, unchecked(corner - previous));
            previous = corner;
        }

        for (var i = 0; i < mesh.Polygons.Length; i++)
        {
            foreach (var link in mesh.Polygons[i].Links)
            {
                Write(ms, unchecked(link.Target - i));
            }
        }

        var links = mesh.Polygons.SelectMany(p => p.Links).ToArray();
        foreach (var link in links)
        {
            ms.WriteByte(link.Edge);
        }

        foreach (var link in links)
        {
            Write(ms, link.Lo);
        }

        foreach (var link in links)
        {
            Write(ms, link.Hi);
        }

        return ms.ToArray();
    }

    /// <summary>The complete file bytes.</summary>
    public static byte[] Encode(NavMeshData mesh, out byte[] payload)
    {
        payload = Payload(mesh);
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
        BinaryPrimitives.WriteSingleLittleEndian(s[12..], checked((float)mesh.Layout.TileSize));
        BinaryPrimitives.WriteDoubleLittleEndian(s[16..], mesh.OriginX);
        BinaryPrimitives.WriteDoubleLittleEndian(s[24..], mesh.OriginY);
        BinaryPrimitives.WriteSingleLittleEndian(s[32..], mesh.Layout.AgentRadius);
        BinaryPrimitives.WriteSingleLittleEndian(s[36..], mesh.Layout.AgentHeight);
        BinaryPrimitives.WriteSingleLittleEndian(s[40..], mesh.Layout.AgentClimb);
        BinaryPrimitives.WriteInt32LittleEndian(s[44..], mesh.Cells.Length);
        BinaryPrimitives.WriteInt32LittleEndian(s[48..], mesh.Vertices.Length);
        BinaryPrimitives.WriteInt32LittleEndian(s[52..], mesh.Polygons.Length);
        BinaryPrimitives.WriteInt32LittleEndian(s[56..], mesh.Polygons.Sum(p => p.Corners.Length));
        BinaryPrimitives.WriteInt32LittleEndian(s[60..], mesh.Polygons.Sum(p => p.Links.Length));
        BinaryPrimitives.WriteInt32LittleEndian(s[64..], payload.Length);
        BinaryPrimitives.WriteInt32LittleEndian(s[68..], compressed.Length);
        compressed.CopyTo(s[HeaderSize..]);
        BinaryPrimitives.WriteUInt32LittleEndian(s[ChecksumAt..], Crc32(s[CheckedFrom..]));
        return file;
    }

    /// <summary>CRC-32 (ISO-HDLC, as in zlib and PNG).</summary>
    public static uint Crc32(ReadOnlySpan<byte> bytes)
    {
        var crc = uint.MaxValue;
        foreach (var b in bytes)
        {
            crc = (crc >> 8) ^ CrcTable[(crc ^ b) & 0xFF];
        }

        return ~crc;
    }

    private static uint[] MakeCrcTable()
    {
        const uint Polynomial = 0xEDB88320;
        var table = new uint[256];
        for (var i = 0u; i < table.Length; i++)
        {
            var value = i;
            for (var bit = 0; bit < 8; bit++)
            {
                value = (value & 1) == 1 ? (value >> 1) ^ Polynomial : value >> 1;
            }

            table[i] = value;
        }

        return table;
    }

    private static void Write(MemoryStream ms, int value)
    {
        Span<byte> bytes = stackalloc byte[sizeof(int)];
        BinaryPrimitives.WriteInt32LittleEndian(bytes, value);
        ms.Write(bytes);
    }

    private static void Write(MemoryStream ms, ushort value)
    {
        Span<byte> bytes = stackalloc byte[sizeof(ushort)];
        BinaryPrimitives.WriteUInt16LittleEndian(bytes, value);
        ms.Write(bytes);
    }
}
