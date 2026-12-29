using RoUexport;
using Xunit;

namespace RoUexport.Tests;

/// <summary>Task 14E-3: enum member names keep their FName number (the usmap drops it).</summary>
public sealed class EnumNamesTests : IDisposable
{
    private readonly string _dir = Path.Combine(Path.GetTempPath(), "ro-uexport-en-" + Guid.NewGuid().ToString("N"));

    public EnumNamesTests() => Directory.CreateDirectory(_dir);

    public void Dispose() => Directory.Delete(_dir, recursive: true);

    private static Dictionary<string, Dictionary<long, string>> Usmap() => new()
    {
        ["PlayerResHpType"] = new Dictionary<long, string>
        {
            [5] = "Player_USER_IS_FISH", [6] = "Player_USER_IS_FARM", [7] = "Player_USER_IS_FARM", [8] = "Player_USER_IS_FARM",
            [9] = "Player_USER_IS_FARM", [10] = "Player_USER_IS_FARM", [11] = "Player_USER_MAX",
        },
        ["Nation"] = new Dictionary<long, string> { [0] = "ALL", [1] = "KARUS" },
    };

    [Theory]
    [InlineData("Player_USER_IS_FARM", 0u, "Player_USER_IS_FARM")]
    [InlineData("Player_USER_IS_FARM", 1u, "Player_USER_IS_FARM_0")]
    [InlineData("Player_USER_IS_FARM", 2u, "Player_USER_IS_FARM_1")]
    [InlineData("Level", 6u, "Level_5")]
    public void An_fname_number_n_displays_as_base_underscore_n_minus_one(string name, uint number, string expected)
    {
        Assert.Equal(expected, EnumNames.Display(name, number));
    }

    [Fact]
    public void Overrides_give_each_value_its_numbered_name()
    {
        var enums = Usmap();
        var overrides = new Dictionary<string, IReadOnlyDictionary<long, string>>
        {
            ["PlayerResHpType"] = new Dictionary<long, string>
            {
                [6] = "Player_USER_IS_FARM_1", [7] = "Player_USER_IS_FARM_2", [8] = "Player_USER_IS_FARM_3",
                [9] = "Player_USER_IS_FARM_4", [10] = "Player_USER_IS_FARM_5",
            },
        };

        var result = EnumNames.Apply(enums, overrides, NoAliases);

        Assert.Equal("Player_USER_IS_FARM_1", enums["PlayerResHpType"][6]);
        Assert.Equal("Player_USER_IS_FARM_5", enums["PlayerResHpType"][10]);
        Assert.Equal("Player_USER_IS_FISH", enums["PlayerResHpType"][5]);
        Assert.Equal(5, result.Applied);
        Assert.Empty(result.StillAmbiguous);
    }

    private static readonly Dictionary<string, IReadOnlyDictionary<long, string>> NoAliases = new();

    [Fact]
    public void An_enum_that_stays_ambiguous_stops_the_export()
    {
        // The C1 failure: one name for several values after the numbered names are applied.
        var enums = Usmap();
        var ex = Assert.Throws<ExportException>(() => EnumNames.Apply(enums, NoAliases, NoAliases));
        Assert.Contains("PlayerResHpType", ex.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void An_override_must_be_a_numbered_name()
    {
        var overrides = new Dictionary<string, IReadOnlyDictionary<long, string>>
        {
            ["Nation"] = new Dictionary<long, string> { [1] = "ELMORAD" },
        };
        var ex = Assert.Throws<ExportException>(() => EnumNames.Apply(Usmap(), overrides, NoAliases));
        Assert.Contains("Nation", ex.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void A_value_the_usmap_gives_to_another_member_is_kept_and_reported()
    {
        // EWaveTableResolution: Res_4096 (Res + number 10) and Res_Max share the value 12; the usmap keeps Res_Max.
        var enums = new Dictionary<string, Dictionary<long, string>>
        {
            ["EWaveTableResolution"] = new Dictionary<long, string> { [11] = "Res", [12] = "Res_Max" },
        };
        var overrides = new Dictionary<string, IReadOnlyDictionary<long, string>>
        {
            ["EWaveTableResolution"] = new Dictionary<long, string> { [11] = "Res_2048", [12] = "Res_4096" },
        };

        var aliases = new Dictionary<string, IReadOnlyDictionary<long, string>>
        {
            ["EWaveTableResolution"] = new Dictionary<long, string> { [12] = "Res_Max" },
        };
        var result = EnumNames.Apply(enums, overrides, aliases);

        Assert.Equal("Res_2048", enums["EWaveTableResolution"][11]);
        Assert.Equal("Res_Max", enums["EWaveTableResolution"][12]);
        Assert.Equal(1, result.Applied);
        Assert.Equal(new[] { "EWaveTableResolution 12: Res_4096 kept as Res_Max" }, result.AliasesKept);
    }

    [Fact]
    public void A_base_mismatch_that_is_not_a_declared_alias_stops_the_export()
    {
        var enums = new Dictionary<string, Dictionary<long, string>>
        {
            ["EWaveTableResolution"] = new Dictionary<long, string> { [12] = "Res_Max" },
        };
        var overrides = new Dictionary<string, IReadOnlyDictionary<long, string>>
        {
            ["EWaveTableResolution"] = new Dictionary<long, string> { [12] = "Res_4096" },
        };
        var ex = Assert.Throws<ExportException>(() => EnumNames.Apply(enums, overrides, NoAliases));
        Assert.Contains("EWaveTableResolution", ex.Message, StringComparison.Ordinal);
        Assert.Contains("stale", ex.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void An_override_for_an_unknown_enum_or_value_is_an_error()
    {
        Assert.Throws<ExportException>(() => EnumNames.Apply(Usmap(), new Dictionary<string, IReadOnlyDictionary<long, string>>
        {
            ["Nope"] = new Dictionary<long, string> { [0] = "X" },
        }, NoAliases));
        Assert.Throws<ExportException>(() => EnumNames.Apply(Usmap(), new Dictionary<string, IReadOnlyDictionary<long, string>>
        {
            ["Nation"] = new Dictionary<long, string> { [7] = "ALL_1" },
        }, NoAliases));
    }

    [Fact]
    public void The_file_needs_status_and_source()
    {
        var file = Path.Combine(_dir, "e.json");
        File.WriteAllText(file, "{\"enums\":{\"PlayerResHpType\":{\"names\":{\"6\":\"Player_USER_IS_FARM_1\"}}}}");
        Assert.Throws<ExportException>(() => EnumNames.Load(file));

        File.WriteAllText(file, "{\"enums\":{\"PlayerResHpType\":{\"status\":\"verified\",\"source\":\"dump\",\"names\":{\"6\":\"Player_USER_IS_FARM_1\"}}}}");
        var loaded = EnumNames.Load(file);
        Assert.Equal("Player_USER_IS_FARM_1", loaded.Overrides["PlayerResHpType"][6]);
    }

    [Fact]
    public void The_shipped_file_fixes_the_farm_animation_members()
    {
        var file = Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", "enum-names.json");
        var loaded = EnumNames.Load(file);
        var farm = loaded.Overrides["PlayerResHpType"];
        Assert.Equal(
            new[] { (6L, "Player_USER_IS_FARM_1"), (7L, "Player_USER_IS_FARM_2"), (8L, "Player_USER_IS_FARM_3"), (9L, "Player_USER_IS_FARM_4"), (10L, "Player_USER_IS_FARM_5") },
            farm.OrderBy(kv => kv.Key).Select(kv => (kv.Key, kv.Value)));
        Assert.Equal("Res_Max", loaded.Aliases["EWaveTableResolution"][12]);
        Assert.Single(loaded.Aliases);
    }
}

/// <summary>Task 14E-3 (K78): boss points and placed towers are level classes of the export.</summary>
public sealed class SpawnClassTests
{
    [Theory]
    [InlineData("bossPoint_C")]
    [InlineData("AICharacter_ChildKule_C")]
    public void Boss_points_and_towers_are_mapped(string cls)
    {
        Assert.Equal(cls, RoUexport.Levels.LevelClasses.MatchingPattern(new[] { cls, "/Script/Engine.Actor" }));
        Assert.Contains(cls, RoUexport.Levels.LevelClasses.AllPatterns);
    }

    [Fact]
    public void Other_ai_characters_stay_unmapped()
    {
        Assert.Null(RoUexport.Levels.LevelClasses.MatchingPattern(new[] { "AICharacter_C" }));
        Assert.Null(RoUexport.Levels.LevelClasses.MatchingPattern(new[] { "BossPoint_C" }));
    }
}

/// <summary>Phase 7 Task 2: the start gate and the finish of the mount race are level classes of the export.</summary>
public sealed class MountRaceClassTests
{
    [Theory]
    [InlineData("MountRace_StartPoint_C")]
    [InlineData("MountRace_EndPoint_C")]
    public void The_start_and_the_finish_are_mapped(string cls)
    {
        Assert.Equal(cls, RoUexport.Levels.LevelClasses.MatchingPattern(new[] { cls, "/Script/Engine.Actor" }));
        Assert.Contains(cls, RoUexport.Levels.LevelClasses.AllPatterns);
    }
}

/// <summary>Phase 4 Task 26 (K197): the upgrade anvils, Bp_Anvil_C and its Blueprint subclasses (DorionAnvil_C).</summary>
public sealed class AnvilClassTests
{
    [Fact]
    public void The_anvil_and_its_subclasses_are_mapped()
    {
        var pattern = RoUexport.Levels.LevelClasses.AnvilPattern;
        Assert.Equal(pattern, RoUexport.Levels.LevelClasses.MatchingPattern(new[] { "Bp_Anvil_C", "/Script/Engine.Actor" }));
        Assert.Equal(pattern, RoUexport.Levels.LevelClasses.MatchingPattern(new[] { "DorionAnvil_C", "Bp_Anvil_C", "/Script/Engine.Actor" }));
        Assert.Contains(pattern, RoUexport.Levels.LevelClasses.AllPatterns);
    }

    [Fact]
    public void Anvil_meshes_and_look_alikes_stay_unmapped()
    {
        Assert.Null(RoUexport.Levels.LevelClasses.MatchingPattern(new[] { "StaticMeshActor" }));
        Assert.Null(RoUexport.Levels.LevelClasses.MatchingPattern(new[] { "Bp_AnvilUI_C", "/Script/Engine.Actor" }));
    }
}

/// <summary>Phase 1 Task 22 (K106): the replicated placed actors the server opens at join are level classes of the export.</summary>
public sealed class ReplicatedActorClassTests
{
    [Fact]
    public void Placed_npcs_are_mapped()
    {
        var chain = new[] { "NPC_C", "BP_NPC_Base_C", "AICharacter_C", "MMOCharacter_C", "MyCharacter_C", "/Script/RiseOnline.MMO_Native_Player" };
        Assert.Equal("NPC_C", RoUexport.Levels.LevelClasses.MatchingPattern(chain));
        Assert.Contains("NPC_C", RoUexport.Levels.LevelClasses.AllPatterns);
    }

    [Fact]
    public void World_settings_are_mapped_by_their_native_class_path()
    {
        // A native actor class has a one-element chain: its /Script path (LevelExporter.ClassChain).
        Assert.Equal(
            RoUexport.Levels.LevelClasses.WorldSettingsClass,
            RoUexport.Levels.LevelClasses.MatchingPattern(new[] { "/Script/Engine.WorldSettings" }));
        Assert.Contains("/Script/Engine.WorldSettings", RoUexport.Levels.LevelClasses.AllPatterns);
    }

    [Fact]
    public void The_five_clan_crystals_are_mapped()
    {
        // K390 (3): PlayerTown_C.FiveClanCrystal of L_ClanBoss_5v5 names placed ATeam_Kristal_C actors, which v9 dropped.
        Assert.Equal("ATeam_Kristal_C", RoUexport.Levels.LevelClasses.MatchingPattern(new[] { "ATeam_Kristal_C", "AICharacter_C", "/Script/RiseOnline.MMO_Native_Player" }));
        Assert.Contains("ATeam_Kristal_C", RoUexport.Levels.LevelClasses.AllPatterns);
    }

    [Fact]
    public void The_mount_race_check_points_and_the_arena_classes_are_exported()
    {
        // K390 (3), export v11: GiftBox_C is placed in L_MountRace; Titan's Arena's classes are spawned at run time.
        Assert.Equal("GiftBox_C", RoUexport.Levels.LevelClasses.MatchingPattern(new[] { "GiftBox_C", "/Script/Engine.Actor" }));
        Assert.Contains("GiftBox_C", RoUexport.Levels.LevelClasses.AllPatterns);
        Assert.Equal("FiveClansTownArena_C", RoUexport.Levels.LevelClasses.MatchingPattern(new[] { "FiveClansTownArena_C", "/Script/Engine.Actor" }));
        Assert.Equal(new[] { "FiveClansTownArena", "BP_FiveClansGameMode" }, RoUexport.Levels.LevelClasses.RuntimeClassAssets);
    }

    [Fact]
    public void The_way_out_of_the_jail_is_mapped()
    {
        Assert.Equal("BP_JailEscape_C", RoUexport.Levels.LevelClasses.MatchingPattern(new[] { "BP_JailEscape_C", "/Script/Engine.Actor" }));
        Assert.Contains("BP_JailEscape_C", RoUexport.Levels.LevelClasses.AllPatterns);
    }

    [Fact]
    public void Other_npc_blueprints_and_settings_stay_unmapped()
    {
        Assert.Null(RoUexport.Levels.LevelClasses.MatchingPattern(new[] { "BP_NPC_Base_C", "AICharacter_C" }));
        Assert.Null(RoUexport.Levels.LevelClasses.MatchingPattern(new[] { "/Script/Engine.Info" }));
    }
}

/// <summary>Names read from packages keep their number: CUE4Parse's FName.Text follows FName::ToString.</summary>
public sealed class PackageFNameTests
{
    [Fact]
    public void Fname_text_shows_the_number_as_ue_does()
    {
        var plain = new CUE4Parse.UE4.Objects.UObject.FName("Player_USER_IS_FARM", 0, 0);
        var numbered = new CUE4Parse.UE4.Objects.UObject.FName("Player_USER_IS_FARM", 0, 2);
        Assert.Equal("Player_USER_IS_FARM", plain.Text);
        Assert.Equal("Player_USER_IS_FARM_1", numbered.Text);
        Assert.Equal(RoUexport.EnumNames.Display("Player_USER_IS_FARM", 2), numbered.Text);
        Assert.Equal("\"Player_USER_IS_FARM_1\"", Newtonsoft.Json.JsonConvert.SerializeObject(numbered, RoUexport.Json.ExportSettings));
    }
}
