namespace RoUexport;

/// <summary>
/// Configuration of one export run. The pak AES key and the usmap path come only from the
/// environment or a local <c>.env</c> file (R-SEC-1); they are never taken from the command line,
/// never printed and never written to an output.
/// </summary>
internal sealed class ExportConfig
{
    public const string PaksDirVariable = "RO_CLIENT_PAKS_DIR";
    public const string AesKeyVariable = "RO_PAK_AES_KEY";
    public const string UsmapVariable = "RO_USMAP_PATH";

    private ExportConfig(string paksDir, string aesKey, string usmapPath, string paksDirSource, string usmapSource)
    {
        PaksDir = paksDir;
        AesKey = aesKey;
        UsmapPath = usmapPath;
        PaksDirSource = paksDirSource;
        UsmapSource = usmapSource;
    }

    public string PaksDir { get; }

    /// <summary>The variable the pak directory came from (a name, never a value).</summary>
    public string PaksDirSource { get; }

    /// <summary>The variable the usmap path came from (a name, never a value).</summary>
    public string UsmapSource { get; }

    /// <summary>The pak AES key. Secret: never log, print or write it.</summary>
    public string AesKey { get; }

    public string UsmapPath { get; }

    /// <summary>Redacted on purpose: a config must never reach a log with its key or usmap path.</summary>
    public override string ToString() => $"ExportConfig(paks={PaksDir}, usmap=<set>, key=<redacted>)";

    /// <summary>
    /// Reads the three variables of the installed client: the process environment first, then the first <c>.env</c> file
    /// found from <paramref name="startDirectory"/> upwards. Errors name the variable, never a value.
    /// </summary>
    public static ExportConfig Load(Func<string, string?> environment, string startDirectory) => Load(environment, startDirectory, null);

    /// <summary>
    /// As <c>Load</c>, for a check of one client build (K337): the pak
    /// directory is chosen by <see cref="ClientPaths.ChoosePaksDir"/> (<c>RO_CLIENT_PAKS_DIR_&lt;build&gt;</c>, else
    /// <c>RO_CLIENT_PAKS_DIR</c> when its program is of the build), the usmap is <c>RO_USMAP_PATH_&lt;build&gt;</c>,
    /// else <c>RO_USMAP_PATH</c>. The AES key is the same for every build (docs/tools/build-diff.md).
    /// </summary>
    public static ExportConfig LoadForBuild(Func<string, string?> environment, string startDirectory, string build) =>
        Load(environment, startDirectory, build);

    private static ExportConfig Load(Func<string, string?> environment, string startDirectory, string? build)
    {
        var dotEnv = DotEnv.FindAndParse(startDirectory);
        string? Find(string name)
        {
            var value = environment(name);
            if (string.IsNullOrWhiteSpace(value) && dotEnv.TryGetValue(name, out var fromFile))
            {
                value = fromFile;
            }

            return string.IsNullOrWhiteSpace(value) ? null : value.Trim();
        }

        string Get(string name) =>
            Find(name) ?? throw new ExportException($"configuration variable {name} is not set (environment or .env)");

        string paks;
        string paksSource;
        string usmap;
        string usmapSource;
        if (build is null)
        {
            (paks, paksSource) = (Get(PaksDirVariable), PaksDirVariable);
            (usmap, usmapSource) = (Get(UsmapVariable), UsmapVariable);
        }
        else
        {
            var general = Find(PaksDirVariable);
            var exe = general is null ? null : new FileInfo(ClientPaths.ShippingExe(general));
            (paks, paksSource) = ClientPaths.ChoosePaksDir(build, Find(ClientPaths.PerBuildVariable(PaksDirVariable, build)), general, exe is { Exists: true } ? exe.Length : null);
            var pinnedUsmap = ClientPaths.PerBuildVariable(UsmapVariable, build);
            (usmap, usmapSource) = Find(pinnedUsmap) is { } u ? (u, pinnedUsmap) : (Get(UsmapVariable), UsmapVariable);
        }

        var key = Get(AesKeyVariable);
        if (!IsAesKey(key))
        {
            throw new ExportException($"configuration variable {AesKeyVariable} is not a 0x-prefixed 64-digit hex key (value not shown)");
        }

        if (!Directory.Exists(paks))
        {
            throw new ExportException($"configuration variable {paksSource} does not name an existing directory");
        }

        if (!File.Exists(usmap))
        {
            throw new ExportException($"configuration variable {usmapSource} does not name an existing file");
        }

        return new ExportConfig(paks, key, usmap, paksSource, usmapSource);
    }

    internal static bool IsAesKey(string value)
    {
        if (value.Length != 66 || !value.StartsWith("0x", StringComparison.Ordinal))
        {
            return false;
        }

        for (var i = 2; i < value.Length; i++)
        {
            if (!Uri.IsHexDigit(value[i]))
            {
                return false;
            }
        }

        return true;
    }
}

/// <summary>Minimal <c>.env</c> reader: <c>NAME=value</c> lines, <c>#</c> comments, optional quotes.</summary>
internal static class DotEnv
{
    public static Dictionary<string, string> FindAndParse(string startDirectory)
    {
        var dir = new DirectoryInfo(startDirectory);
        while (dir is not null)
        {
            var candidate = Path.Combine(dir.FullName, ".env");
            if (File.Exists(candidate))
            {
                return Parse(File.ReadAllLines(candidate));
            }

            dir = dir.Parent;
        }

        return new Dictionary<string, string>(StringComparer.Ordinal);
    }

    public static Dictionary<string, string> Parse(IEnumerable<string> lines)
    {
        var result = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (var raw in lines)
        {
            var line = raw.Trim();
            if (line.Length == 0 || line[0] == '#')
            {
                continue;
            }

            if (line.StartsWith("export ", StringComparison.Ordinal))
            {
                line = line["export ".Length..].TrimStart();
            }

            var eq = line.IndexOf('=', StringComparison.Ordinal);
            if (eq <= 0)
            {
                continue;
            }

            var name = line[..eq].Trim();
            var value = line[(eq + 1)..].Trim();
            if (value.Length >= 2 && (value[0] == '"' || value[0] == '\'') && value[^1] == value[0])
            {
                value = value[1..^1];
            }

            result[name] = value;
        }

        return result;
    }
}

/// <summary>An export failure: the run stops with this message (exit code 1).</summary>
internal sealed class ExportException : Exception
{
    public ExportException(string message)
        : base(message)
    {
    }

    public ExportException(string message, Exception inner)
        : base(message, inner)
    {
    }
}
