namespace RoUexport;

/// <summary>Removes the pak AES key from any text before it is printed (R-SEC-1).</summary>
internal static class Secrets
{
    public const string Redacted = "<redacted>";

    /// <summary>The key of the running export, once the configuration is loaded.</summary>
    public static string? Key { get; set; }

    /// <summary>The text with every occurrence of the key (with or without <c>0x</c>, any case) replaced.</summary>
    public static string Scrub(string text, string? key)
    {
        if (string.IsNullOrEmpty(key))
        {
            return text;
        }

        var bare = key.StartsWith("0x", StringComparison.OrdinalIgnoreCase) ? key[2..] : key;
        if (bare.Length == 0)
        {
            return text;
        }

        return text.Replace(bare, Redacted, StringComparison.OrdinalIgnoreCase);
    }
}

/// <summary>A command-line usage error: the run stops with exit code 2.</summary>
internal sealed class UsageException : Exception
{
    public UsageException(string message)
        : base(message)
    {
    }
}
