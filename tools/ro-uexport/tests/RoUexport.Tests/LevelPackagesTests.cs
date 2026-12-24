using Newtonsoft.Json.Linq;
using RoUexport;
using RoUexport.Levels;
using Xunit;

namespace RoUexport.Tests;

public sealed class LevelPackagesTests
{
    private const string Level = "RiseOnline/Content/Maps/Dorion/L_Dorion.umap";
    private const string CellA = "RiseOnline/Content/Maps/Dorion/L_Dorion/_Generated_/0A.umap";
    private const string CellB = "RiseOnline/Content/Maps/Dorion/L_Dorion/_Generated_/9Z.umap";

    private static readonly string[] Paths =
    {
        CellB, Level, CellA,
        "RiseOnline/Content/Maps/Dorion/L_Dorion/_Generated_/0A.ubulk",
        "RiseOnline/Content/Maps/Dorion/L_DorionNewYear.umap",
        "RiseOnline/Content/Maps/Dorion/L_DorionNewYear/_Generated_/0C.umap",
    };

    [Fact]
    public void The_cells_of_a_level_are_its_own_umaps_in_ordinal_order()
    {
        Assert.Equal(new[] { CellA, CellB }, LevelPackages.Cells(Paths, Level));
        Assert.Single(LevelPackages.Cells(Paths, "RiseOnline/Content/Maps/Dorion/L_DorionNewYear.umap"));
        Assert.Empty(LevelPackages.Cells(Paths, "RiseOnline/Content/Maps/Svaland/L_Svaland.umap"));
        Assert.Equal(new[] { Level, "RiseOnline/Content/Maps/Dorion/L_DorionNewYear.umap" }, Paths.Where(p => p.EndsWith(".umap", StringComparison.Ordinal) && !LevelPackages.IsCell(p)));
        Assert.Throws<ExportException>(() => LevelPackages.Cells(Paths, "RiseOnline/Content/Maps/Dorion/L_Dorion.uasset"));
    }

    /// <summary>
    /// Export v7 (K297): every export carries <c>package</c>, the object path of the package it is stored in: the
    /// level's own, or the cell the cook put it into, as the client names that cell's objects on the network.
    /// </summary>
    [Fact]
    public void An_export_names_its_own_package_the_level_or_its_cell()
    {
        Assert.Equal("/Game/Maps/Dorion/L_Dorion", LevelPackages.GamePath(Level));
        Assert.Equal("/Game/Maps/Dorion/L_Dorion/_Generated_/0A", LevelPackages.GamePath(CellA));
        Assert.Equal("/Game/Maps/Dorion/L_Dorion/_Generated_/9Z", LevelPackages.GamePath(CellB));
        Assert.Throws<ExportException>(() => LevelPackages.GamePath("RiseOnline/Content/Maps/Dorion/L_Dorion/_Generated_/0A.ubulk"));
        Assert.Throws<ExportException>(() => LevelPackages.GamePath("Engine/Content/Maps/L_Entry.umap"));
    }

    [Fact]
    public void References_into_a_cell_become_references_into_the_joined_level()
    {
        var properties = (JObject)Json.Parse("""
            {"RootComponent":{"ObjectName":"S'x'","ObjectPath":"/Game/Maps/Dorion/L_Dorion/_Generated_/0A.12"},
             "List":[{"Point":{"ObjectPath":"/Game/Maps/Dorion/L_Dorion/_Generated_/9Z.0"}}],
             "Own":{"ObjectPath":"/Game/Maps/Dorion/L_Dorion.7"},
             "Asset":{"ObjectPath":"/Game/MMO/AI/NPC.48"},
             "None":{"ObjectPath":null}}
            """);
        var cells = new Dictionary<string, int>(StringComparer.Ordinal)
        {
            [LevelPackages.GamePath(CellA)] = 100,
            [LevelPackages.GamePath(CellB)] = 250,
        };

        LevelPackages.JoinReferences(properties, LevelPackages.GamePath(Level), cells);

        Assert.Equal("/Game/Maps/Dorion/L_Dorion.112", (string?)properties["RootComponent"]!["ObjectPath"]);
        Assert.Equal("/Game/Maps/Dorion/L_Dorion.250", (string?)properties["List"]![0]!["Point"]!["ObjectPath"]);
        Assert.Equal("/Game/Maps/Dorion/L_Dorion.7", (string?)properties["Own"]!["ObjectPath"]);
        Assert.Equal("/Game/MMO/AI/NPC.48", (string?)properties["Asset"]!["ObjectPath"]);
        Assert.Equal(JTokenType.Null, properties["None"]!["ObjectPath"]!.Type);
    }
}
