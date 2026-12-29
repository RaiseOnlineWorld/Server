using Newtonsoft.Json.Linq;

namespace RoUexport.Levels;

/// <summary>
/// The properties of one level export after the resolution order of docs/data/level-export.md
/// section 4: layers are added from the highest priority (the instance) to the lowest (native
/// defaults). A property already present is kept; a tagged struct present in both is completed
/// member by member (UE serializes a struct property as a delta against its archetype); arrays and
/// leaf values (references, texts, soft paths, tags) are never merged.
/// </summary>
internal sealed class ResolvedProperties
{
    public const string InstanceLabel = "instance";
    public const string NativePrefix = "native:";
    public const string TypeDefaultPrefix = "type-default:";

    private static readonly HashSet<string> LeafKeys = new(StringComparer.Ordinal)
    {
        "ObjectName", "ObjectPath", "AssetPathName", "SubPathString", "Namespace", "Key", "SourceString",
        "LocalizedString", "CultureInvariantString", "TableId", "HistoryType", "TagName", "GameplayTags",
    };

    public JObject Properties { get; } = new();

    /// <summary>Per top-level property: the labels of the layers that contributed, highest priority first.</summary>
    public SortedDictionary<string, List<string>> Origins { get; } = new(StringComparer.Ordinal);

    /// <summary>The resolution step of a layer label: instance, blueprint, native or type-default.</summary>
    public static string Step(string label) =>
        label == InstanceLabel ? "instance"
        : label.StartsWith(NativePrefix, StringComparison.Ordinal) ? "native"
        : label.StartsWith(TypeDefaultPrefix, StringComparison.Ordinal) ? "type-default"
        : "blueprint";

    public void AddLayer(JObject layer, string label)
    {
        foreach (var prop in layer.Properties())
        {
            if (!Properties.TryGetValue(prop.Name, out var existing))
            {
                Properties.Add(prop.Name, prop.Value.DeepClone());
                Origins[prop.Name] = new List<string> { label };
                continue;
            }

            if (existing is JObject target && prop.Value is JObject source && IsStruct(target) && IsStruct(source) && FillMissing(target, source))
            {
                Origins[prop.Name].Add(label);
            }
        }
    }

    private static bool IsStruct(JObject obj) => !obj.Properties().Any(p => LeafKeys.Contains(p.Name));

    private static bool FillMissing(JObject target, JObject source)
    {
        var changed = false;
        foreach (var prop in source.Properties())
        {
            if (!target.TryGetValue(prop.Name, out var existing))
            {
                target.Add(prop.Name, prop.Value.DeepClone());
                changed = true;
            }
            else if (existing is JObject t && prop.Value is JObject s && IsStruct(t) && IsStruct(s))
            {
                changed |= FillMissing(t, s);
            }
        }

        return changed;
    }
}

/// <summary>
/// The type default of a property (the value of a zero-initialized member): used for native classes
/// whose documented defaults say "every other member is 0 / false / none"
/// (docs/data/profession-sources.md section 3a).
/// </summary>
internal static class TypeDefaults
{
    /// <summary>
    /// Type defaults of the members <paramref name="className"/> declares itself. Parent classes are
    /// never included: an engine parent (Actor, StaticMeshActor ...) has non-zero constructor defaults
    /// (bCanBeDamaged true, NetUpdateFrequency 100 ...), so its members need their own native entry.
    /// </summary>
    /// <param name="declared">the members a class declares (null: class unknown).</param>
    /// <param name="enumZero">the <c>Enum::Member</c> with value 0 of an enum, or null.</param>
    /// <param name="skipped">receives the members without a safe default.</param>
    public static JObject ForNativeClass(string className, Func<string, IReadOnlyList<NativeMember>?> declared, Func<string, string?> enumZero, ICollection<string> skipped)
    {
        var members = declared(className) ?? throw new ExportException($"native defaults: class {className} is not in the usmap");
        var result = new JObject();
        foreach (var m in members)
        {
            if (result.ContainsKey(m.Name))
            {
                continue;
            }

            var isEnum = m.EnumName is not null;
            var value = For(m.Type, isEnum ? enumZero(m.EnumName!) : null, isEnum);
            if (value is null)
            {
                skipped.Add(m.Name);
                continue;
            }

            result[m.Name] = value;
        }

        return result;
    }

    /// <param name="type">usmap property type (<c>IntProperty</c> ...).</param>
    /// <param name="enumZeroMember">for an enum: <c>Enum::Member</c> of the member with value 0, else null.</param>
    /// <param name="isEnum">whether the property holds an enum.</param>
    /// <returns>The default, or null when the type has no safe scalar default (structs, texts, maps, sets).</returns>
    public static JToken? For(string type, string? enumZeroMember, bool isEnum)
    {
        if (isEnum)
        {
            return enumZeroMember is null ? null : new JValue(enumZeroMember);
        }

        return type switch
        {
            "BoolProperty" => new JValue(false),
            "ByteProperty" or "Int8Property" or "Int16Property" or "IntProperty" or "Int64Property"
                or "UInt16Property" or "UInt32Property" or "UInt64Property" => new JValue(0),
            "FloatProperty" or "DoubleProperty" => new JValue(0.0),
            "NameProperty" => new JValue("None"),
            "StrProperty" => new JValue(string.Empty),
            "ArrayProperty" => new JArray(),
            "ObjectProperty" or "ClassProperty" or "WeakObjectProperty" or "LazyObjectProperty" or "InterfaceProperty" => JValue.CreateNull(),
            _ => null,
        };
    }
}

/// <summary>A member of a native class as the usmap describes it.</summary>
internal sealed record NativeMember(string Name, string Type, string? EnumName);

/// <summary>The actor classes the level export writes (docs/data/level-export.md section 3).</summary>
internal static class LevelClasses
{
    /// <summary>The native class path of a level's WorldSettings actor (group 14j).</summary>
    public const string WorldSettingsClass = "/Script/Engine.WorldSettings";

    /// <summary>The upgrade anvil Blueprint (Phase 4 Task 26, K197); placed as itself or a subclass (DorionAnvil_C).</summary>
    public const string AnvilClass = "Bp_Anvil_C";

    /// <summary>The pattern name of the anvils (<see cref="AnvilClass"/> and its Blueprint subclasses).</summary>
    public const string AnvilPattern = "<Bp_Anvil_C or a subclass>";

    /// <summary>The parent Blueprint of every gathering node class (group 14i).</summary>
    public const string GatheringNodeBase = "NativeObjectBaseActor_C";

    private static readonly string[] Patterns =
    {
        // 14f
        "ChatArea*_C", "PlayerTown_C", "GateActor_*", "Region_C", "RegionAreaEvent_C", "SafeTown_Base_C",
        "SafetyAreaRegion_C", "BP_SpecialRegionArea_C", "BP_SpecialSkillArea_C", "QuestAreaRegion_C",
        "BP_AntiAllianceArea_C", "LocationPoint_C",

        // Phase 5 Task 5c: the floor gates of L_NarunTower (content.map_floor_gate)
        "AbysActor_C",

        // 14i (the gathering nodes are selected through their parent chain)
        "ObjetRandomPoint_C", "ObjectSpawner_C", "FishArea_C",

        // 14h
        "BP_SpawnerSlot_C", "BP_DeadSpawnerSlot_C", "bossSpawner_C", "bossTimeSpawner_C", "dungeonSpawner_C",
        "monomentSpawner_C", "PortalTimeSpawner_C", "EvennRoomActorSpawner_C", "EgyptionEventSpawner_C",
        "EventRoom*_C", "RoomSpamer_C", "MonsterArea_C", "GroupDungeon_DynamicTownLocation_C",

        // Phase 7 Task 2: the start gate and the finish of the mount race (one of each in L_MountRace)
        "MountRace_StartPoint_C", "MountRace_EndPoint_C",

        // 14h seeds (K78): boss spawn points (pointList targets) and placed towers
        "bossPoint_C", "AICharacter_ChildKule_C",

        // 14j (Phase 1 Task 22, K106): replicated placed actors the server opens at join
        // (docs/data/tables/map_replicated_actor.md): placed NPCs and the level's WorldSettings
        // (a native class: its chain is its /Script path).
        "NPC_C", WorldSettingsClass,

        // the way out of the jail island (K245 (2)): a replicated actor like the placed NPCs
        "BP_JailEscape_C",

        // K390 (3), RE G5E-Q1: the attackable pawns of the castle war (the crystal and its doors) and of Sevenfold (the
        // monument), placed in their levels and spawned by the server as units with health
        "BP_CastleDefenseWarCrystal_C", "BP_CastleDefenseWarInteractableDoor_C", "BP_SevenfoldMonument_C",

        // K390 (3), Five Clan: the crystals of L_ClanBoss_5v5's five bases (PlayerTown_C.FiveClanCrystal names them)
        "ATeam_Kristal_C",

        // K390 (3), export v11: the 12 check points (gift boxes) of the mount race in L_MountRace
        "GiftBox_C",

        // K390 (3), export v11: the five base areas of Titan's Arena, placed in L_ClanBoss_5v5 (the box of each base)
        "FiveClansTownArena_C",
    };

    /// <summary>The pattern name of the gathering nodes (Blueprint subclasses of <see cref="GatheringNodeBase"/>).</summary>
    public const string GatheringNodePattern = "<subclass of NativeObjectBaseActor_C>";

    /// <summary>
    /// The Blueprint packages whose class defaults the levels export writes although no level places them (export v11,
    /// K390 (3)): Titan's game mode; the base area is placed as well (five in L_ClanBoss_5v5), its package is kept here
    /// for its class defaults.
    /// </summary>
    public static IReadOnlyList<string> RuntimeClassAssets { get; } = new[] { "FiveClansTownArena", "BP_FiveClansGameMode" };

    /// <summary>Every pattern; each must match at least one placed actor of a build, else the export stops.</summary>
    public static IReadOnlyList<string> AllPatterns { get; } = Patterns.Append(GatheringNodePattern).Append(AnvilPattern).ToArray();

    /// <param name="classChain">The export's class name first, then its parent classes up to the native class.</param>
    public static bool IsMapped(IReadOnlyList<string> classChain) => MatchingPattern(classChain) is not null;

    /// <summary>The pattern that maps this class chain, or null.</summary>
    public static string? MatchingPattern(IReadOnlyList<string> classChain)
    {
        if (classChain.Count == 0)
        {
            return null;
        }

        var cls = classChain[0];
        var pattern = Patterns.FirstOrDefault(p => Matches(p, cls));
        if (pattern is not null)
        {
            return pattern;
        }

        if (classChain.Contains(AnvilClass, StringComparer.Ordinal))
        {
            return AnvilPattern;
        }

        return classChain.Skip(1).Contains(GatheringNodeBase, StringComparer.Ordinal) ? GatheringNodePattern : null;
    }

    /// <summary>The patterns (in list order) that no actor matched.</summary>
    public static IReadOnlyList<string> Unmatched(IReadOnlySet<string> matched) => AllPatterns.Where(p => !matched.Contains(p)).ToList();

    private static bool Matches(string pattern, string value)
    {
        var star = pattern.IndexOf('*', StringComparison.Ordinal);
        if (star < 0)
        {
            return string.Equals(pattern, value, StringComparison.Ordinal);
        }

        var prefix = pattern[..star];
        var suffix = pattern[(star + 1)..];
        return value.Length >= prefix.Length + suffix.Length
            && value.StartsWith(prefix, StringComparison.Ordinal)
            && value.EndsWith(suffix, StringComparison.Ordinal);
    }
}
