using RoUexport;
using RoUexport.Levels;
using Xunit;

namespace RoUexport.Tests;

public sealed class FixRound1Tests : IDisposable
{
    private readonly string _dir = Path.Combine(Path.GetTempPath(), "ro-uexport-fr1-" + Guid.NewGuid().ToString("N"));

    public FixRound1Tests() => Directory.CreateDirectory(_dir);

    public void Dispose() => Directory.Delete(_dir, recursive: true);

    [Fact]
    public void Scrub_removes_the_key_with_and_without_prefix_in_any_case()
    {
        var key = "0x" + new string('a', 30) + new string('B', 34);
        var message = $"Given aes key '{key}' is not working; raw {key[2..].ToUpperInvariant()} and {key.ToLowerInvariant()}";

        var scrubbed = Secrets.Scrub(message, key);

        Assert.DoesNotContain(key[2..], scrubbed, StringComparison.OrdinalIgnoreCase);
        Assert.Contains("<redacted>", scrubbed, StringComparison.Ordinal);
        Assert.Equal("nothing here", Secrets.Scrub("nothing here", key));
        Assert.Equal("no key known", Secrets.Scrub("no key known", null));
    }

    [Fact]
    public void Self_test_requires_exactly_the_expected_files()
    {
        var a = Directory.CreateDirectory(Path.Combine(_dir, "a")).FullName;
        var b = Directory.CreateDirectory(Path.Combine(_dir, "b")).FullName;
        File.WriteAllText(Path.Combine(a, "x.jsonl"), "1\n");
        File.WriteAllText(Path.Combine(b, "x.jsonl"), "1\n");

        Assert.True(SelfTest.Compare(a, b, new[] { "x.jsonl" }).Identical);

        var missing = SelfTest.Compare(a, b, new[] { "x.jsonl", "y.jsonl" });
        Assert.False(missing.Identical);
        Assert.Contains("y.jsonl", missing.Mismatches);

        File.WriteAllText(Path.Combine(a, "extra.json"), "{}");
        File.WriteAllText(Path.Combine(b, "extra.json"), "{}");
        var extra = SelfTest.Compare(a, b, new[] { "x.jsonl" });
        Assert.False(extra.Identical);
        Assert.Contains("extra.json", extra.Mismatches);
    }

    [Fact]
    public void The_expected_file_set_of_a_full_export_has_eleven_files()
    {
        Assert.Equal(11, Runner.AllFiles.Count);
        Assert.Contains(Runner.ReportFile, Runner.AllFiles);
        Assert.Contains(Runner.LevelActorsFile, Runner.AllFiles);
    }

    [Fact]
    public void Every_mapped_pattern_must_match_an_actor()
    {
        Assert.Equal("PlayerTown_C", LevelClasses.MatchingPattern(new[] { "PlayerTown_C", "/Script/RiseOnline.MMOPlayerStart" }));
        Assert.Equal("EventRoom*_C", LevelClasses.MatchingPattern(new[] { "EventRoom_DM_C" }));
        Assert.Equal(LevelClasses.GatheringNodePattern, LevelClasses.MatchingPattern(new[] { "CopperMine1_C", "NativeObjectBaseActor_C" }));
        Assert.Null(LevelClasses.MatchingPattern(new[] { "StaticMeshActor" }));

        var all = LevelClasses.AllPatterns.ToHashSet(StringComparer.Ordinal);
        Assert.Empty(LevelClasses.Unmatched(all));
        all.Remove("ObjectSpawner_C");
        Assert.Equal(new[] { "ObjectSpawner_C" }, LevelClasses.Unmatched(all));
    }

    [Fact]
    public void A_native_default_entry_needs_a_status()
    {
        var file = Path.Combine(_dir, "nd.json");
        File.WriteAllText(file, "{\"objects\":{\"/Script/Engine.Default__SceneComponent\":{\"source\":\"s\",\"properties\":{}}}}");
        var ex = Assert.Throws<ExportException>(() => NativeDefaults.Load(file));
        Assert.Contains("status", ex.Message, StringComparison.Ordinal);

        File.WriteAllText(file, "{\"objects\":{\"/Script/Engine.Default__SceneComponent\":{\"status\":\"guessed\",\"source\":\"s\",\"properties\":{}}}}");
        Assert.True(NativeDefaults.Load(file).TryGet("/Script/Engine.Default__SceneComponent", out var entry));
        Assert.Equal("guessed", entry.Status);
    }

    [Fact]
    public void The_shipped_native_defaults_are_all_verified()
    {
        var file = Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", "native-defaults.json");
        var defaults = NativeDefaults.Load(file);
        Assert.True(defaults.Count >= 26);
        Assert.Equal(0, defaults.CountWithStatus("guessed"));
    }

    [Fact]
    public void Config_string_shows_neither_key_nor_usmap_path()
    {
        var usmap = Path.Combine(_dir, "secret-place.usmap");
        File.WriteAllText(usmap, "x");
        var key = "0x" + new string('c', 64);
        var env = new Dictionary<string, string>
        {
            [ExportConfig.PaksDirVariable] = _dir,
            [ExportConfig.AesKeyVariable] = key,
            [ExportConfig.UsmapVariable] = usmap,
        };
        var text = ExportConfig.Load(n => env.GetValueOrDefault(n), _dir).ToString();
        Assert.DoesNotContain(key[2..], text, StringComparison.Ordinal);
        Assert.DoesNotContain("secret-place", text, StringComparison.Ordinal);
    }

    [Fact]
    public void Usage_errors_are_their_own_exception()
    {
        Assert.Throws<UsageException>(() => Cli.ParseOptions(new[] { "--bogus", "x" }));
        Assert.Throws<UsageException>(() => Cli.ParseOptions(new[] { "--build" }));
        Assert.Throws<UsageException>(() => Cli.CheckBuildName("../x"));
        Assert.Throws<UsageException>(() => Cli.Steps("nonsense"));
        Assert.Equal(new[] { "levels" }, Cli.Steps("levels"));
        Assert.Equal(Runner.Steps, Cli.Steps("all"));
    }
}
