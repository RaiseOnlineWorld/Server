using Newtonsoft.Json.Linq;
using RoUexport;
using RoUexport.Derived;
using RoUexport.Levels;
using Xunit;

namespace RoUexport.Tests;

public sealed class DerivedTests
{
    private const string WorldMapRecord = """
        {"path":"RiseOnline/Plugins/WorldMapSystem/Content/Generated/DA_WorldMap_Moradon.uasset","exports":[
         {"Type":"WorldMapDefinition","Name":"DA_WorldMap_Moradon","Properties":{
          "MapId":"Moradon","MapPackageName":"/Game/Maps/Moradon/L_Moradon",
          "DisplayName":{"CultureInvariantString":"Moradon"},
          "WorldBoundsMin":{"X":-1.5,"Y":-2.0,"Z":-3.0},"WorldBoundsMax":{"X":1.5,"Y":2.0,"Z":3.0},
          "NorthRotation":270,"TilePixelSize":256,
          "Levels":[{"TilesX":30,"TilesY":18}],
          "BakedPois":[
           {"Layer":"EWorldMapPoiLayer::Npc","Entries":[
             {"Label":{"CultureInvariantString":"Zed"},"WorldLocation":{"X":5.0,"Y":1.0,"Z":0.5},"Subtype":"Merchant","Identifier":12,"SourceId":"None","SourceCount":1},
             {"Label":{"CultureInvariantString":"Abe"},"WorldLocation":{"X":3.0,"Y":1.0,"Z":0.5},"Subtype":"Merchant","Identifier":12,"SourceId":"None","SourceCount":1}]},
           {"Layer":"EWorldMapPoiLayer::Gate","Entries":[
             {"Label":"G","WorldLocation":{"X":1.0,"Y":2.0,"Z":3.0},"Subtype":"Lunaskar","Identifier":0,"SourceId":"None","SourceCount":1}]}]}}]}
        """;

    [Fact]
    public void World_map_rows_have_the_eleven_keys_sorted_and_the_prototype_order()
    {
        var result = WorldMap.Build(new[] { Json.Parse(WorldMapRecord) });

        Assert.Equal(3, result.Rows.Count);
        Assert.Equal(
            "{\"identifier\":0,\"label\":\"G\",\"layer\":\"Gate\",\"map\":\"Moradon\",\"mapPackage\":\"/Game/Maps/Moradon/L_Moradon\",\"sourceCount\":1,\"sourceId\":\"None\",\"subtype\":\"Lunaskar\",\"x\":1.0,\"y\":2.0,\"z\":3.0}",
            Json.Compact(result.Rows[0]));
        // K73: a culture-invariant label is exported (the prototype wrote ""); rows sort by label.
        Assert.Equal("Abe", (string?)result.Rows[1]["label"]);
        Assert.Equal("Zed", (string?)result.Rows[2]["label"]);
    }

    [Fact]
    public void World_map_document_is_keyed_by_map_id_with_counts()
    {
        var result = WorldMap.Build(new[] { Json.Parse(WorldMapRecord) });

        var map = (JObject)result.Maps["Moradon"]!;
        Assert.Equal(
            "{\"asset\":\"RiseOnline/Plugins/WorldMapSystem/Content/Generated/DA_WorldMap_Moradon.uasset\",\"displayName\":\"Moradon\",\"mapPackage\":\"/Game/Maps/Moradon/L_Moradon\",\"northRotation\":270,\"poiCounts\":{\"Gate\":1,\"Npc\":2},\"tilePixelSize\":256,\"tileWorldSize\":null,\"tilesX\":30,\"tilesY\":18,\"worldBoundsMax\":{\"X\":1.5,\"Y\":2.0,\"Z\":3.0},\"worldBoundsMin\":{\"X\":-1.5,\"Y\":-2.0,\"Z\":-3.0}}",
            Json.Compact(map));
    }

    [Fact]
    public void World_map_error_record_stops_the_build()
    {
        var bad = Json.Parse("{\"path\":\"p\",\"error\":\"boom\"}");
        Assert.Throws<ExportException>(() => WorldMap.Build(new[] { bad }));
    }

    private const string MonsterRecord = """
        {"path":"RiseOnline/Content/MMO/Database/MonsterInfoDb.uasset","exports":[{"Type":"DataTable","Name":"MonsterInfoDb","Rows":{
         "8325_0":{"Name_2_0123456789ABCDEF0123456789ABCDEF":"Dup","SSID_5_0123456789ABCDEF0123456789ABCDEF":5010},
         "8325":{"Name_2_0123456789ABCDEF0123456789ABCDEF":"Wolf","SSID_5_0123456789ABCDEF0123456789ABCDEF":5010,
           "Nation":{"CultureInvariantString":"Karus"},
           "Class":{"AssetPathName":"/Game/NPC/Wolf.Wolf_C","SubPathString":""},
           "MeleSkillWaitDelayMin":1.0,"MeleSkillWaitDelayMax":2.0,
           "AISetting":{"Tag":"Mob","InitialBehavior":"Enum_BehaviorType::NewEnumerator1",
             "IdleSetting":{"IdleBehaviorConfig":{"MovementSpeed":200.0,"WithinDistanceTriggers":[{"Distance":900.0}]},"GroupType":"TagTrigerGroup::NOGroup"}}}}}]}
        """;

    [Fact]
    public void Monster_info_rows_follow_the_node_generator()
    {
        var pois = new[] { Json.Parse("{\"identifier\":8325,\"layer\":\"Mob\",\"map\":\"Moradon\",\"sourceCount\":3}") };

        var rows = MonsterInfo.Build(Json.Parse(MonsterRecord), pois);

        Assert.Equal(2, rows.Count);
        var first = rows[0];
        Assert.Equal("8325", (string?)first["rowKey"]);
        Assert.Equal(8325, (int)first["id"]!);
        Assert.Equal("Wolf", (string?)first["name"]);
        Assert.Equal("Karus", (string?)first["nation"]);
        Assert.Equal("/Game/NPC/Wolf.Wolf_C", (string?)first["class"]);
        Assert.Equal(5010, (int)first["ssidColumn"]!);
        Assert.Equal(3, (int)first["worldMapPlacements"]!);
        Assert.Equal("[\"Moradon\"]", Json.Compact(first["worldMaps"]!));
        Assert.Equal("[1.0,2.0]", Json.Compact(first["meleeSkillWaitDelay"]!));
        Assert.Equal("NewEnumerator1", (string?)first["aiSummary"]!["initialBehavior"]);
        Assert.Equal(900.0, (double)first["aiSummary"]!["aggroDistance"]!);
        Assert.False((bool)first["duplicateRow"]!);
        Assert.Equal(32, ((JObject)first).Count);

        var dup = rows[1];
        Assert.Equal("8325_0", (string?)dup["rowKey"]);
        Assert.True((bool)dup["duplicateRow"]!);
        Assert.Equal(0, (int)dup["worldMapPlacements"]!);
        Assert.Equal(JTokenType.Null, dup["ai"]!.Type);

        var keys = ((JObject)first).Properties().Select(p => p.Name).ToList();
        Assert.Equal(keys.OrderBy(k => k, StringComparer.Ordinal), keys);
    }

    [Theory]
    [InlineData("PlayerTown_C", true)]
    [InlineData("GateActor_Child2_C", true)]
    [InlineData("AbysActor_C", true)]
    [InlineData("ChatAreaMaradon_C", true)]
    [InlineData("EventRoomDeathMatch_C", true)]
    [InlineData("bossSpawner_C", true)]
    [InlineData("FishArea_C", true)]
    [InlineData("ObjetRandomPoint_C", true)]
    [InlineData("FishPoint_C", false)]
    [InlineData("NPC_C", true)]
    [InlineData("NPC_Base_C", false)]
    [InlineData("StaticMeshActor", false)]
    [InlineData("BossSpawner_C", false)]
    public void Mapped_classes_follow_the_level_export_list(string cls, bool mapped)
    {
        Assert.Equal(mapped, LevelClasses.IsMapped(new[] { cls, "Actor" }));
    }

    [Fact]
    public void Gathering_nodes_are_selected_through_their_parent_chain()
    {
        Assert.True(LevelClasses.IsMapped(new[] { "CopperMine1_C", "NativeObjectBaseActor_C", "/Script/RiseOnline.NativeObjeActor" }));
        Assert.False(LevelClasses.IsMapped(new[] { "NativeObjectBaseActor_C", "/Script/RiseOnline.NativeObjeActor" }));
    }
}
