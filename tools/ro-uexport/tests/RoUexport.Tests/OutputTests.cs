using System.Globalization;
using System.Text;
using Newtonsoft.Json.Linq;
using RoUexport;
using Xunit;

namespace RoUexport.Tests;

public sealed class OutputTests : IDisposable
{
    private readonly string _dir = Path.Combine(Path.GetTempPath(), "ro-uexport-tests-" + Guid.NewGuid().ToString("N"));

    public OutputTests() => Directory.CreateDirectory(_dir);

    public void Dispose() => Directory.Delete(_dir, recursive: true);

    [Theory]
    [InlineData("MMO/RewindableConversion/NyraUpgrade.uasset", true)]
    [InlineData("MMO/Blueprints/UserInterface/Emre/ItemChangerModule/ItemChangeGroups/CloakExchange/CloakExchange.uasset", true)]
    [InlineData("MMO/Blueprints/UserInterface/Emre/ItemRecoverModule/SoulBoundRecoverySystem.uasset", true)]
    [InlineData("MMO/Blueprints/UserInterface/Emre/SpinBoard/SpinGroupInfo/FirstSpinGroup.uasset", true)]
    [InlineData("MMO/Blueprints/UserInterface/Emre/SpinBoard/SpinGroupInfo/SecondSpinGroup.uasset", true)]
    [InlineData("MMO/Blueprints/UserInterface/Emre/SpinBoard/SpinGroupInfo/ThirdSpinGroup.uasset", true)]
    [InlineData("MMO/Blueprints/UserInterface/Emre/SpinBoard/WBP_SpinBoard.uasset", false)]
    [InlineData("MMO/Blueprints/UserInterface/Emre/CollectionRace/CRAssets/Dorion_Kill_Basic.uasset", true)]
    [InlineData("MMO/Dismantle/SingleDismantle/Armor/RareArmor.uasset", true)]
    [InlineData("MMO/Blueprints/UserInterface/Emre/ItemChangerModule/WBP_ItemChangeModule.uasset", false)]
    [InlineData("MMO/Blueprints/UserInterface/Emre/ItemChangerModule/Img/empty-bg.uasset", false)]
    [InlineData("MMO/Blueprints/UserInterface/Emre/ItemProtection/WBP_ItemProtection.uasset", false)]
    public void Data_asset_selection_takes_the_upgrade_assets_and_not_their_widgets(string path, bool selected) =>
        Assert.Equal(selected, PackageExport.DataAssets().IsMatch("RiseOnline/Content/" + path));

    [Theory]
    [InlineData("Maps/Dorion/L_Dorion.umap", true)]
    [InlineData("Maps/L_SoloDungeon.umap", true)]
    [InlineData("Dungeons/Bdv/Bdv_MapV001.umap", true)]
    [InlineData("Bdv_MapV001.umap", true)]
    [InlineData("Dungeons/Bdv/Bdv_MapV002.umap", false)]
    [InlineData("MMO/Blueprints/Bdv_MapV001.uasset", false)]
    public void Level_selection_takes_the_maps_and_land_of_despair(string path, bool selected) =>
        Assert.Equal(selected, PackageExport.Levels().IsMatch("RiseOnline/Content/" + path));

    [Fact]
    public void Jsonl_lines_end_with_lf_and_have_no_bom()
    {
        var path = Path.Combine(_dir, "a.jsonl");
        using (var w = new JsonlWriter(path))
        {
            w.WriteLine("{\"a\":1}");
            w.WriteLine("{\"b\":2}");
        }

        var bytes = File.ReadAllBytes(path);
        Assert.Equal("{\"a\":1}\n{\"b\":2}\n", Encoding.UTF8.GetString(bytes));
        Assert.NotEqual(0xEF, bytes[0]);
    }

    [Fact]
    public void Jsonl_writer_counts_rows_and_hashes_the_bytes()
    {
        var path = Path.Combine(_dir, "b.jsonl");
        FileSummary summary;
        using (var w = new JsonlWriter(path))
        {
            w.WriteLine("{}");
            w.WriteLine("{}");
            w.WriteLine("{}");
            summary = w.Finish("data/b.jsonl");
        }

        Assert.Equal(3, summary.Rows);
        Assert.Equal(Hashing.Sha256Hex(File.ReadAllBytes(path)), summary.Sha256);
    }

    [Fact]
    public void Lone_surrogates_are_replaced_and_counted()
    {
        var path = Path.Combine(_dir, "c.jsonl");
        FileSummary summary;
        using (var w = new JsonlWriter(path))
        {
            w.WriteLine("{\"s\":\"x\uDB75y\"}");
            summary = w.Finish("c");
        }

        Assert.Equal(1, summary.ReplacedCharacters);
        Assert.Equal("{\"s\":\"x�y\"}\n", File.ReadAllText(path, Encoding.UTF8));
    }

    [Fact]
    public void Numbers_are_written_in_the_invariant_culture()
    {
        var before = CultureInfo.CurrentCulture;
        try
        {
            var comma = (CultureInfo)CultureInfo.InvariantCulture.Clone();
            comma.NumberFormat.NumberDecimalSeparator = ",";
            comma.NumberFormat.NumberGroupSeparator = ".";
            CultureInfo.CurrentCulture = comma;
            var token = Json.Parse("{\"x\": 1.5, \"y\": 2.0, \"z\": 5736.9683}");
            Assert.Equal("{\"x\":1.5,\"y\":2.0,\"z\":5736.9683}", Json.Compact(token));
        }
        finally
        {
            CultureInfo.CurrentCulture = before;
        }
    }

    [Fact]
    public void Parsing_keeps_date_like_strings_as_strings()
    {
        var token = Json.Parse("{\"d\":\"2026-12-07T10:00:00Z\"}");
        Assert.Equal(JTokenType.String, token["d"]!.Type);
        Assert.Equal("{\"d\":\"2026-12-07T10:00:00Z\"}", Json.Compact(token));
    }

    [Fact]
    public void Sorted_writes_object_keys_in_ordinal_order_recursively()
    {
        var token = Json.Parse("{\"b\":{\"z\":1,\"a\":2},\"a\":[{\"y\":1,\"x\":2}]}");
        Assert.Equal("{\"a\":[{\"x\":2,\"y\":1}],\"b\":{\"a\":2,\"z\":1}}", Json.Compact(Json.SortKeys(token)));
    }

    [Fact]
    public void Indented_document_uses_lf_and_one_space()
    {
        var path = Path.Combine(_dir, "d.json");
        var summary = Json.WriteIndentedDocument(path, "d.json", Json.Parse("{\"a\":{\"b\":1}}"));
        Assert.Equal("{\n \"a\": {\n  \"b\": 1\n }\n}\n", File.ReadAllText(path, Encoding.UTF8));
        Assert.Equal(1, summary.Rows);
    }

    [Fact]
    public void Dot_env_parsing_handles_comments_quotes_and_export()
    {
        var parsed = DotEnv.Parse(new[] { "# c", "", "A=1", "export B = \"two\"", "C='3'", "bad line" });
        Assert.Equal("1", parsed["A"]);
        Assert.Equal("two", parsed["B"]);
        Assert.Equal("3", parsed["C"]);
        Assert.Equal(3, parsed.Count);
    }

    [Fact]
    public void Config_errors_name_the_variable_but_never_the_key()
    {
        const string fakeKey = "0xZZZZ-not-a-key-value";
        var env = new Dictionary<string, string>
        {
            [ExportConfig.PaksDirVariable] = _dir,
            [ExportConfig.AesKeyVariable] = fakeKey,
            [ExportConfig.UsmapVariable] = Path.Combine(_dir, "x.usmap"),
        };

        var ex = Assert.Throws<ExportException>(() => ExportConfig.Load(n => env.GetValueOrDefault(n), _dir));

        Assert.Contains(ExportConfig.AesKeyVariable, ex.Message, StringComparison.Ordinal);
        Assert.DoesNotContain(fakeKey, ex.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void Config_reads_dot_env_when_the_environment_lacks_a_variable()
    {
        var usmap = Path.Combine(_dir, "m.usmap");
        File.WriteAllText(usmap, "x");
        var key = "0x" + new string('a', 64);
        File.WriteAllLines(Path.Combine(_dir, ".env"), new[] { $"{ExportConfig.AesKeyVariable}={key}", $"{ExportConfig.UsmapVariable}={usmap}" });
        var nested = Directory.CreateDirectory(Path.Combine(_dir, "x", "y")).FullName;

        var cfg = ExportConfig.Load(n => n == ExportConfig.PaksDirVariable ? _dir : null, nested);

        Assert.Equal(key, cfg.AesKey);
        Assert.Equal(usmap, cfg.UsmapPath);
        Assert.DoesNotContain(key, cfg.ToString(), StringComparison.Ordinal);
    }

    [Fact]
    public void Missing_variable_is_an_error()
    {
        var ex = Assert.Throws<ExportException>(() => ExportConfig.Load(_ => null, _dir));
        Assert.Contains(ExportConfig.PaksDirVariable, ex.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void Self_test_compare_reports_differing_and_missing_files()
    {
        var a = Directory.CreateDirectory(Path.Combine(_dir, "a")).FullName;
        var b = Directory.CreateDirectory(Path.Combine(_dir, "b")).FullName;
        Directory.CreateDirectory(Path.Combine(a, "s"));
        Directory.CreateDirectory(Path.Combine(b, "s"));
        File.WriteAllText(Path.Combine(a, "s", "same.jsonl"), "1\n");
        File.WriteAllText(Path.Combine(b, "s", "same.jsonl"), "1\n");
        File.WriteAllText(Path.Combine(a, "diff.jsonl"), "1\n");
        File.WriteAllText(Path.Combine(b, "diff.jsonl"), "2\n");
        File.WriteAllText(Path.Combine(a, "only-a.json"), "{}");

        var result = SelfTest.Compare(a, b);

        Assert.Equal(3, result.Files.Count);
        Assert.Equal(new[] { "diff.jsonl", "only-a.json" }, result.Mismatches);
        Assert.False(result.Identical);
    }

    [Fact]
    public void Self_test_compare_of_identical_trees_is_identical_and_not_vacuous()
    {
        var a = Directory.CreateDirectory(Path.Combine(_dir, "a")).FullName;
        var b = Directory.CreateDirectory(Path.Combine(_dir, "b")).FullName;
        File.WriteAllText(Path.Combine(a, "x.jsonl"), "1\n");
        File.WriteAllText(Path.Combine(b, "x.jsonl"), "1\n");

        var result = SelfTest.Compare(a, b);

        Assert.True(result.Identical);
        Assert.Single(result.Files);

        var empty1 = Directory.CreateDirectory(Path.Combine(_dir, "e1")).FullName;
        var empty2 = Directory.CreateDirectory(Path.Combine(_dir, "e2")).FullName;
        Assert.False(SelfTest.Compare(empty1, empty2).Identical);
    }
}
