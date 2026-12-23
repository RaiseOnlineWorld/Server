using System.Globalization;
using System.Security.Cryptography;
using System.Text;
using Newtonsoft.Json;
using Newtonsoft.Json.Linq;

namespace RoUexport;

/// <summary>JSON helpers with one fixed, culture-free format.</summary>
internal static class Json
{
    /// <summary>The serializer settings of the CUE4Parse package exports (same as the prototype tools).</summary>
    public static readonly JsonSerializerSettings ExportSettings = new()
    {
        ReferenceLoopHandling = ReferenceLoopHandling.Ignore,
        Formatting = Formatting.None,
        Culture = CultureInfo.InvariantCulture,
    };

    /// <summary>
    /// Parses JSON text. Dates stay strings and floating point numbers are doubles, so a value
    /// written back gives the same text (shortest round-trip form).
    /// </summary>
    public static JToken Parse(string text)
    {
        using var reader = new JsonTextReader(new StringReader(text))
        {
            DateParseHandling = DateParseHandling.None,
            FloatParseHandling = FloatParseHandling.Double,
            Culture = CultureInfo.InvariantCulture,
        };
        var token = JToken.ReadFrom(reader, new JsonLoadSettings { DuplicatePropertyNameHandling = DuplicatePropertyNameHandling.Error });
        if (reader.Read())
        {
            throw new ExportException("trailing content after a JSON value");
        }

        return token;
    }

    public static string Compact(JToken token)
    {
        var sb = new StringBuilder();
        using (var sw = new StringWriter(sb, CultureInfo.InvariantCulture))
        using (var writer = new JsonTextWriter(sw) { Formatting = Formatting.None, Culture = CultureInfo.InvariantCulture })
        {
            token.WriteTo(writer);
        }

        return sb.ToString();
    }

    /// <summary>A copy of the token whose object keys are in ordinal order at every depth.</summary>
    public static JToken SortKeys(JToken token)
    {
        switch (token)
        {
            case JObject obj:
                var sorted = new JObject();
                foreach (var p in obj.Properties().OrderBy(p => p.Name, StringComparer.Ordinal))
                {
                    sorted.Add(p.Name, SortKeys(p.Value));
                }

                return sorted;
            case JArray arr:
                return new JArray(arr.Select(SortKeys));
            default:
                return token.DeepClone();
        }
    }

    /// <summary>Writes one indented JSON document (indent 1, LF) and returns its summary.</summary>
    public static FileSummary WriteIndentedDocument(string path, string relativePath, JToken document)
    {
        var sb = new StringBuilder();
        using (var sw = new StringWriter(sb, CultureInfo.InvariantCulture) { NewLine = "\n" })
        using (var writer = new JsonTextWriter(sw) { Formatting = Formatting.Indented, Indentation = 1, IndentChar = ' ', Culture = CultureInfo.InvariantCulture })
        {
            document.WriteTo(writer);
        }

        sb.Append('\n');
        using var w = new JsonlWriter(path);
        w.WriteRaw(sb.ToString());
        return w.Finish(relativePath, rows: 1);
    }
}

/// <summary>Row count, size and SHA-256 of one written output file.</summary>
internal sealed record FileSummary(string Path, long Rows, long Bytes, string Sha256, long ReplacedCharacters);

internal static class Hashing
{
    public static string Sha256Hex(ReadOnlySpan<byte> bytes) => Convert.ToHexStringLower(SHA256.HashData(bytes));

    public static string Sha256File(string path)
    {
        using var stream = File.OpenRead(path);
        return Convert.ToHexStringLower(SHA256.HashData(stream));
    }
}

/// <summary>
/// UTF-8 (no BOM) line writer with LF line ends. A lone UTF-16 surrogate (invalid in UTF-8 and in
/// strict JSON readers) is replaced with U+FFFD and counted. The SHA-256 is computed over the bytes written.
/// </summary>
internal sealed class JsonlWriter : IDisposable
{
    private static readonly UTF8Encoding Utf8 = new(encoderShouldEmitUTF8Identifier: false, throwOnInvalidBytes: true);
    private readonly FileStream _stream;
    private readonly IncrementalHash _hash = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
    private long _rows;
    private long _bytes;
    private long _replaced;
    private bool _finished;

    public JsonlWriter(string path)
    {
        var dir = System.IO.Path.GetDirectoryName(System.IO.Path.GetFullPath(path));
        if (dir is not null)
        {
            Directory.CreateDirectory(dir);
        }

        _stream = new FileStream(path, FileMode.Create, FileAccess.Write, FileShare.None);
    }

    public void WriteLine(string line)
    {
        WriteRaw(line);
        WriteRaw("\n");
        _rows++;
    }

    public void WriteRaw(string text)
    {
        var clean = ReplaceLoneSurrogates(text, ref _replaced);
        var bytes = Utf8.GetBytes(clean);
        _stream.Write(bytes);
        _hash.AppendData(bytes);
        _bytes += bytes.Length;
    }

    /// <summary>Writes bytes unchanged (a file copied byte for byte).</summary>
    public void WriteBytes(byte[] bytes)
    {
        _stream.Write(bytes);
        _hash.AppendData(bytes);
        _bytes += bytes.Length;
    }

    public FileSummary Finish(string relativePath, long? rows = null)
    {
        _stream.Flush();
        _finished = true;
        return new FileSummary(relativePath, rows ?? _rows, _bytes, Convert.ToHexStringLower(_hash.GetHashAndReset()), _replaced);
    }

    public void Dispose()
    {
        if (!_finished)
        {
            _stream.Flush();
        }

        _stream.Dispose();
        _hash.Dispose();
    }

    internal static string ReplaceLoneSurrogates(string text, ref long replaced)
    {
        StringBuilder? sb = null;
        for (var i = 0; i < text.Length; i++)
        {
            var c = text[i];
            var lone = false;
            if (char.IsHighSurrogate(c))
            {
                if (i + 1 < text.Length && char.IsLowSurrogate(text[i + 1]))
                {
                    sb?.Append(c).Append(text[i + 1]);
                    i++;
                    continue;
                }

                lone = true;
            }
            else if (char.IsLowSurrogate(c))
            {
                lone = true;
            }

            if (lone)
            {
                sb ??= new StringBuilder(text, 0, i, text.Length);
                sb.Append('�');
                replaced++;
            }
            else
            {
                sb?.Append(c);
            }
        }

        return sb?.ToString() ?? text;
    }
}
