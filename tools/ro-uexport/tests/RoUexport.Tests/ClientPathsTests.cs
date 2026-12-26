using RoUexport;
using Xunit;

namespace RoUexport.Tests;

/// <summary>The choice of the client a check of one build reads (K337, docs/tools/ro-uexport.md section 2a).</summary>
public sealed class ClientPathsTests : IDisposable
{
    private const string B = "2026-12-17";
    private const string Pinned = "RO_CLIENT_PAKS_DIR_2026_12_17";
    private const string PinnedUsmap = "RO_USMAP_PATH_2026_12_17";

    private readonly string _dir = Path.Combine(Path.GetTempPath(), "ro-uexport-client-" + Guid.NewGuid().ToString("N"));

    public ClientPathsTests() => Directory.CreateDirectory(_dir);

    public void Dispose() => Directory.Delete(_dir, recursive: true);

    [Fact]
    public void The_per_build_name_upper_cases_and_replaces_separators()
    {
        Assert.Equal(Pinned, ClientPaths.PerBuildVariable(ExportConfig.PaksDirVariable, B));
        Assert.Equal("RO_USMAP_PATH_2026_12_23", ClientPaths.PerBuildVariable(ExportConfig.UsmapVariable, "2026-12-23"));
        Assert.Equal("X_17_0_1_TRIAL", ClientPaths.PerBuildVariable("X", "17.0.1-trial"));
    }

    [Theory]
    [InlineData(96_514_976L, "2026-12-04")]
    [InlineData(99_312_032L, "2026-12-17")]
    [InlineData(96_463_264L, "2026-12-23")]
    [InlineData(334_750_208L, null)]
    [InlineData(0L, null)]
    public void The_program_size_names_the_build(long size, string? build) => Assert.Equal(build, ClientPaths.BuildOfExeSize(size));

    [Fact]
    public void The_program_lies_two_levels_above_the_paks()
    {
        var exe = ClientPaths.ShippingExe(Path.Combine("G", "RiseOnline", "Content", "Paks"));
        Assert.Equal(Path.Combine("G", "RiseOnline", "Content", "Paks", "..", "..", "Binaries", "Win64", "RiseOnline-Win64-Shipping.exe"), exe);
    }

    [Fact]
    public void The_per_build_directory_wins_whatever_the_general_one_holds()
    {
        Assert.Equal(("old", Pinned), ClientPaths.ChoosePaksDir(B, "old", "new", 96_463_264));
        Assert.Equal(("old", Pinned), ClientPaths.ChoosePaksDir(B, " old ", null, null));
    }

    [Fact]
    public void The_general_directory_counts_only_when_its_program_is_of_the_build()
    {
        Assert.Equal(("inst", ExportConfig.PaksDirVariable), ClientPaths.ChoosePaksDir(B, null, "inst", 99_312_032));
        Assert.Equal(("inst", ExportConfig.PaksDirVariable), ClientPaths.ChoosePaksDir(B, "  ", "inst", 99_312_032));
    }

    [Fact]
    public void Another_build_in_the_general_directory_is_an_error_naming_both_variables()
    {
        var ex = Assert.Throws<ExportException>(() => ClientPaths.ChoosePaksDir(B, null, "inst", 96_463_264));
        Assert.Equal(
            "RO_CLIENT_PAKS_DIR_2026_12_17 is not set, and RO_CLIENT_PAKS_DIR holds client build 2026-12-23 "
            + "(../../Binaries/Win64/RiseOnline-Win64-Shipping.exe of 96463264 bytes), not 2026-12-17: set "
            + "RO_CLIENT_PAKS_DIR_2026_12_17 to a kept copy of the client of build 2026-12-17",
            ex.Message);
        Assert.DoesNotContain("inst", ex.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void An_unknown_or_missing_program_is_an_error()
    {
        var unknown = Assert.Throws<ExportException>(() => ClientPaths.ChoosePaksDir(B, null, "inst", 334_750_208)).Message;
        Assert.Contains("an unknown client", unknown, StringComparison.Ordinal);
        Assert.Contains("334750208 bytes", unknown, StringComparison.Ordinal);
        Assert.Contains(Pinned, unknown, StringComparison.Ordinal);
        var missing = Assert.Throws<ExportException>(() => ClientPaths.ChoosePaksDir(B, null, "inst", null)).Message;
        Assert.Contains("cannot be verified", missing, StringComparison.Ordinal);
        Assert.Contains(Pinned, missing, StringComparison.Ordinal);
    }

    [Fact]
    public void Nothing_set_is_an_error()
    {
        const string expected = "neither RO_CLIENT_PAKS_DIR_2026_12_17 nor RO_CLIENT_PAKS_DIR is set (environment or .env): "
            + "set RO_CLIENT_PAKS_DIR_2026_12_17 to a kept copy of the client of build 2026-12-17";
        Assert.Equal(expected, Assert.Throws<ExportException>(() => ClientPaths.ChoosePaksDir(B, null, null, null)).Message);
        Assert.Equal(expected, Assert.Throws<ExportException>(() => ClientPaths.ChoosePaksDir(B, "", " ", 99_312_032)).Message);
    }

    private static readonly string Key = "0x" + new string('a', 64);

    /// <summary>A client tree: Content/Paks and, with a size, Binaries/Win64/RiseOnline-Win64-Shipping.exe of that many bytes.</summary>
    private string Client(string name, long? exeSize)
    {
        var paks = Directory.CreateDirectory(Path.Combine(_dir, name, "RiseOnline", "Content", "Paks")).FullName;
        if (exeSize is { } size)
        {
            var exe = ClientPaths.ShippingExe(paks);
            Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(exe))!);
            using var f = File.Create(exe);
            f.SetLength(size);
        }

        return paks;
    }

    private string Usmap(string name)
    {
        var path = Path.Combine(_dir, name);
        File.WriteAllText(path, "x");
        return path;
    }

    [Fact]
    public void Load_for_build_takes_the_per_build_paks_and_usmap()
    {
        var env = new Dictionary<string, string>
        {
            [Pinned] = Client("kept", null),
            [ExportConfig.PaksDirVariable] = Client("installed", 3),
            [PinnedUsmap] = Usmap("kept.usmap"),
            [ExportConfig.UsmapVariable] = Usmap("installed.usmap"),
            [ExportConfig.AesKeyVariable] = Key,
        };

        var cfg = ExportConfig.LoadForBuild(n => env.GetValueOrDefault(n), _dir, B);

        Assert.Equal(env[Pinned], cfg.PaksDir);
        Assert.Equal(Pinned, cfg.PaksDirSource);
        Assert.Equal(env[PinnedUsmap], cfg.UsmapPath);
        Assert.Equal(PinnedUsmap, cfg.UsmapSource);
    }

    [Fact]
    public void Load_for_build_falls_back_to_the_general_usmap()
    {
        var env = new Dictionary<string, string>
        {
            [Pinned] = Client("kept", null),
            [ExportConfig.UsmapVariable] = Usmap("installed.usmap"),
            [ExportConfig.AesKeyVariable] = Key,
        };

        var cfg = ExportConfig.LoadForBuild(n => env.GetValueOrDefault(n), _dir, B);

        Assert.Equal(env[ExportConfig.UsmapVariable], cfg.UsmapPath);
        Assert.Equal(ExportConfig.UsmapVariable, cfg.UsmapSource);
    }

    [Fact]
    public void Load_for_build_refuses_a_general_client_it_cannot_verify()
    {
        var env = new Dictionary<string, string>
        {
            [ExportConfig.PaksDirVariable] = Client("installed", 3),
            [ExportConfig.UsmapVariable] = Usmap("installed.usmap"),
            [ExportConfig.AesKeyVariable] = Key,
        };

        var unknown = Assert.Throws<ExportException>(() => ExportConfig.LoadForBuild(n => env.GetValueOrDefault(n), _dir, B));
        Assert.Contains("an unknown client", unknown.Message, StringComparison.Ordinal);
        Assert.Contains("3 bytes", unknown.Message, StringComparison.Ordinal);
        Assert.DoesNotContain(_dir, unknown.Message, StringComparison.Ordinal);

        env[ExportConfig.PaksDirVariable] = Client("bare", null);
        var missing = Assert.Throws<ExportException>(() => ExportConfig.LoadForBuild(n => env.GetValueOrDefault(n), _dir, B));
        Assert.Contains("cannot be verified", missing.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void Load_for_build_names_the_chosen_variable_when_its_directory_is_missing()
    {
        var env = new Dictionary<string, string>
        {
            [Pinned] = Path.Combine(_dir, "gone"),
            [ExportConfig.UsmapVariable] = Usmap("installed.usmap"),
            [ExportConfig.AesKeyVariable] = Key,
        };

        var ex = Assert.Throws<ExportException>(() => ExportConfig.LoadForBuild(n => env.GetValueOrDefault(n), _dir, B));
        Assert.Equal($"configuration variable {Pinned} does not name an existing directory", ex.Message);
    }
}
