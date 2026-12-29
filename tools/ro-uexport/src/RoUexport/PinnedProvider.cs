using System.Collections.Concurrent;
using System.Reflection;
using CUE4Parse.Encryption.Aes;
using CUE4Parse.FileProvider;
using CUE4Parse.FileProvider.Objects;
using CUE4Parse.FileProvider.Vfs;
using CUE4Parse.MappingsProvider.Usmap;
using CUE4Parse.UE4.Assets;
using CUE4Parse.UE4.IO.Objects;
using CUE4Parse.UE4.Objects.Core.Misc;
using CUE4Parse.UE4.VirtualFileSystem;
using CUE4Parse.UE4.Versions;

namespace RoUexport;

/// <summary>Counts of the pinning step; written to the export report.</summary>
internal sealed record PinStats(
    int Paths,
    int PathsWithSeveralCopies,
    int PathsHashed,
    long CopiesHashed,
    int PackageIds,
    int PackageIdsRepointed,
    int ContainersMounted,
    int ContainersNotMounted);

/// <summary>
/// A CUE4Parse provider over the client paks whose path and package-id lookups are pinned to one
/// copy per path (<see cref="PinRules"/>). CUE4Parse fills its package-id index from parallel
/// container mounts without priority; this class re-points every id to the copy chosen for its path,
/// so imports (Blueprint parents, templates) always resolve to the same bytes.
/// </summary>
internal sealed class PinnedProvider : IDisposable
{
    private readonly Dictionary<string, GameFile> _pinned;

    private PinnedProvider(DefaultFileProvider provider, Dictionary<string, GameFile> pinned, IReadOnlyList<string> paths, PinStats stats)
    {
        Provider = provider;
        _pinned = pinned;
        Paths = paths;
        Stats = stats;
    }

    public DefaultFileProvider Provider { get; }

    /// <summary>Every distinct virtual path spelling, ordinal order.</summary>
    public IReadOnlyList<string> Paths { get; }

    public PinStats Stats { get; }

    /// <summary>The numbered enum names applied to the usmap (task 14E-3).</summary>
    public EnumNames.ApplyResult EnumResult { get; private init; } = new(0, Array.Empty<string>(), Array.Empty<string>());

    public string EnumNamesSha256 { get; private init; } = string.Empty;

    /// <summary>
    /// The usmap everything was decoded with. It goes into every report and manifest: a usmap of another
    /// build can decode wrong values without an error, so a file must say which one it was read with.
    /// </summary>
    public string UsmapSha256 { get; private init; } = string.Empty;

    public static PinnedProvider Open(ExportConfig config, EnumNames enumNames, Action<string> log)
    {
        ReaderMessages.Listen();
        var provider = new DefaultFileProvider(config.PaksDir, SearchOption.TopDirectoryOnly, new VersionContainer(EGame.GAME_UE5_8));
        provider.Initialize();
        var mountedWithKey = provider.SubmitKey(new FGuid(), new FAesKey(config.AesKey));
        if (mountedWithKey == 0)
        {
            throw new ExportException($"{ExportConfig.AesKeyVariable} does not decrypt any container of {config.PaksDirSource} (value not shown)");
        }

        var unmounted = provider.UnloadedVfs.Count;
        provider.MappingsContainer = new FileUsmapTypeMappingsProvider(config.UsmapPath);
        var mappings = provider.MappingsForGame ?? throw new ExportException("the usmap gives no type mappings");
        var enumResult = EnumNames.Apply(mappings.Enums, enumNames.Overrides, enumNames.Aliases);
        log($"enum names: {enumResult.Applied} numbered member names applied, {enumResult.StillAmbiguous.Count} enums still ambiguous");
        log($"mounted {provider.MountedVfs.Count} containers ({unmounted} not mounted), {provider.Files.Count} files");

        var paths = provider.Files.Keys.Distinct(StringComparer.Ordinal).OrderBy(p => p, StringComparer.Ordinal).ToList();
        var pinned = new Dictionary<string, GameFile>(provider.PathComparer);
        var toHash = new List<(string Path, List<GameFile> Copies)>();
        var several = 0;
        foreach (var path in paths)
        {
            if (pinned.ContainsKey(path))
            {
                continue; // already pinned (only possible with a case-insensitive provider comparer)
            }

            if (!provider.Files.TryGetValues(path, out var values) || values.Count == 0)
            {
                throw new ExportException($"pinning: {path} is listed but has no entry");
            }

            var copies = values.Select(v => new PinCopy(ContainerName(v), v.Size)).ToList();
            var choice = PinRules.Choose(path, copies);
            var chosen = values[choice.Chosen];
            pinned[path] = chosen;
            if (values.Count > 1)
            {
                several++;
            }

            // The path index of CUE4Parse must pick a copy of the same tier (it reads payload files through it).
            if (!provider.Files.TryGetValue(path, out var byPath) || PinRules.Tier(ContainerName(byPath)) != choice.Tier)
            {
                throw new ExportException($"pinning: the provider's path index resolves {path} outside the chosen tier");
            }

            if (choice.TierCopies.Count > 1)
            {
                toHash.Add((path, choice.TierCopies.Select(i => values[i]).ToList()));
            }
        }

        log($"pinning: {pinned.Count} paths, {several} with several copies, hashing {toHash.Count} paths");
        long copiesHashed = 0;
        var failures = new ConcurrentBag<string>();
        Parallel.ForEach(toHash, new ParallelOptions { MaxDegreeOfParallelism = Math.Max(1, Environment.ProcessorCount) }, item =>
        {
            try
            {
                var hashes = item.Copies.Select(c => Hashing.Sha256Hex(c.Read())).ToList();
                Interlocked.Add(ref copiesHashed, hashes.Count);
                PinRules.CheckHashes(item.Path, hashes);
            }
            catch (ExportException e)
            {
                failures.Add(e.Message);
            }
            catch (Exception e) when (e is IOException or InvalidOperationException or ArgumentException or NotSupportedException)
            {
                failures.Add($"pinning: cannot read a copy of {item.Path}: {e.GetType().Name}");
            }
        });
        if (!failures.IsEmpty)
        {
            throw new ExportException(string.Join("\n", failures.Order(StringComparer.Ordinal)));
        }

        var (ids, repointed) = RepointPackageIds(provider, pinned.Values);
        log($"pinning: {ids} package ids pinned, {repointed} re-pointed");
        var stats = new PinStats(pinned.Count, several, toHash.Count, copiesHashed, ids, repointed, provider.MountedVfs.Count, unmounted);
        return new PinnedProvider(provider, pinned, paths, stats) { EnumResult = enumResult, EnumNamesSha256 = enumNames.Sha256, UsmapSha256 = Hashing.Sha256Hex(System.IO.File.ReadAllBytes(config.UsmapPath)) };
    }

    /// <summary>The pinned copy of a path (any spelling).</summary>
    public GameFile File(string path) =>
        _pinned.TryGetValue(path, out var file) ? file : throw new ExportException($"no pinned entry for {path}");

    public bool TryFile(string path, out GameFile file) => _pinned.TryGetValue(path, out file!);

    /// <summary>Every pinned path.</summary>
    public IEnumerable<string> PinnedPaths => _pinned.Keys;

    public IPackage LoadPackage(string path) => Provider.LoadPackage(File(path));

    public byte[] ReadBytes(string path) => File(path).Read();

    public void Dispose() => Provider.Dispose();

    private static string ContainerName(GameFile file) => file is VfsEntry v ? v.Vfs.Name : string.Empty;

    private static (int Ids, int Repointed) RepointPackageIds(DefaultFileProvider provider, IEnumerable<GameFile> chosen)
    {
        var field = typeof(FileProviderDictionary).GetField("_byId", BindingFlags.Instance | BindingFlags.NonPublic)
            ?? throw new ExportException("pinning: CUE4Parse has no FileProviderDictionary._byId (package version changed?)");
        if (field.GetValue(provider.Files) is not ConcurrentDictionary<FPackageId, GameFile> byId)
        {
            throw new ExportException("pinning: FileProviderDictionary._byId has an unexpected type (package version changed?)");
        }

        var ids = new HashSet<FPackageId>();
        var repointed = 0;
        foreach (var file in chosen)
        {
            if (file is not FIoStoreEntry { IsPackageData: true } io)
            {
                continue;
            }

            var id = io.ChunkId.AsPackageId();
            ids.Add(id);
            if (!byId.TryGetValue(id, out var current) || !ReferenceEquals(current, file))
            {
                repointed++;
            }

            byId[id] = file;
        }

        return (ids.Count, repointed);
    }
}
