using CUE4Parse.UE4.Kismet;
using Newtonsoft.Json.Linq;
using RoUexport.Kismet;
using Xunit;

namespace RoUexport.Tests;

/// <summary>The <c>kismet</c> command parts that need no client (docs/tools/ro-uexport.md section 12).</summary>
public sealed class KismetTests
{
    [Fact]
    public void Selection_takes_matching_packages_only_in_the_given_order()
    {
        var paths = new[]
        {
            "RiseOnline/Content/MMO/Blueprints/Clan/ClanSubSystem.uasset",
            "RiseOnline/Content/MMO/Blueprints/Clan/ClanSubSystem.uexp",
            "RiseOnline/Content/MMO/Blueprints/Clan/clanRankings.uasset",
            "RiseOnline/Content/Maps/Clan/L_ClanHall.umap",
            "RiseOnline/Config/Clan.ini",
            "RiseOnline/Content/MMO/Blueprints/Chat/ChatWidget.uasset",
        };

        var selected = KismetExporter.Select(paths, KismetExporter.Pattern("clan"));

        Assert.Equal(
            new[]
            {
                "RiseOnline/Content/MMO/Blueprints/Clan/ClanSubSystem.uasset",
                "RiseOnline/Content/MMO/Blueprints/Clan/clanRankings.uasset",
                "RiseOnline/Content/Maps/Clan/L_ClanHall.umap",
            },
            selected);
    }

    [Fact]
    public void Selection_of_a_pattern_that_matches_nothing_is_empty()
    {
        var selected = KismetExporter.Select(new[] { "RiseOnline/Content/A.uasset" }, KismetExporter.Pattern("^nothing$"));
        Assert.Empty(selected);
    }

    [Theory]
    [InlineData("")]
    [InlineData("(unclosed")]
    [InlineData("[z-a]")]
    public void An_empty_or_invalid_pattern_is_a_usage_error(string pattern) =>
        Assert.Throws<UsageException>(() => KismetExporter.Pattern(pattern));

    [Theory]
    [InlineData(null, false)]
    [InlineData("stop", false)]
    [InlineData("record", true)]
    public void On_error_values(string? value, bool record) => Assert.Equal(record, KismetExporter.RecordErrors(value));

    [Theory]
    [InlineData("skip")]
    [InlineData("Record")]
    [InlineData("")]
    public void An_unknown_on_error_value_is_a_usage_error(string value) =>
        Assert.Throws<UsageException>(() => KismetExporter.RecordErrors(value));

    [Fact]
    public void List_takes_every_matching_file_type_and_writes_one_line_each()
    {
        var paths = new[] { "RiseOnline/Content/A/X.uasset", "RiseOnline/Content/A/X.uexp", "RiseOnline/Config/B.ini" };
        var selected = MatchedExport.SelectAll(paths, KismetExporter.Pattern("/a/"));
        Assert.Equal(new[] { "RiseOnline/Content/A/X.uasset", "RiseOnline/Content/A/X.uexp" }, selected);
        Assert.Equal("RiseOnline/Content/A/X.uasset\nRiseOnline/Content/A/X.uexp\n", MatchedExport.ListText(selected));
    }

    [Fact]
    public void A_line_has_the_prototype_keys_in_order_and_drops_a_missing_outer()
    {
        var line = KismetExporter.Line("RiseOnline/Content/A.uasset", "ExecuteUbergraph_A", null, Array.Empty<KismetExpression>());
        Assert.Equal("{\"path\":\"RiseOnline/Content/A.uasset\",\"func\":\"ExecuteUbergraph_A\",\"offsets\":[],\"bytecode\":[]}", line);

        var withOuter = JObject.Parse(KismetExporter.Line("p.uasset", "F", "A_C", Array.Empty<KismetExpression>()));
        Assert.Equal(new[] { "path", "func", "outer", "offsets", "bytecode" }, withOuter.Properties().Select(p => p.Name));
        Assert.Equal("A_C", (string?)withOuter["outer"]);
    }

    [Fact]
    public void The_report_lists_counts_file_and_failures_without_time_or_machine_data()
    {
        var file = new FileSummary(KismetExporter.BytecodeFile, 3, 120, "ab", 0);
        var report = KismetExporter.Report(
            "2026-12-17",
            "1.2.2",
            "cd",
            "ClanSubSystem",
            2,
            1,
            3,
            file,
            new[] { ("RiseOnline/Content/B.uasset", (string?)null, "IOException: x"), ("RiseOnline/Content/C.uasset", (string?)"F", "ParserException: y") });

        Assert.Equal(
            new[] { "tool", "command", "build", "cue4parse", "usmapSha256", "match", "packagesMatched", "packagesWithBytecode", "functions", "file", "failures" },
            report.Properties().Select(p => p.Name));
        Assert.Equal("kismet", (string?)report["command"]);
        Assert.Equal(3, (long)report["functions"]!);
        Assert.Equal("kismet.jsonl", (string?)report["file"]!["path"]);
        var failures = (JArray)report["failures"]!;
        Assert.Equal(2, failures.Count);
        Assert.Null(failures[0]["func"]);
        Assert.Equal("F", (string?)failures[1]["func"]);
    }
}
