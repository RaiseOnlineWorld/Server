using System.Globalization;
using System.Text.RegularExpressions;
using Newtonsoft.Json.Linq;

namespace RoUexport.Derived;

/// <summary>
/// Flattens the MonsterInfoDb DataTable into <c>data/database/monster-info.jsonl</c>, the input of the
/// <c>monster_info</c> extractor (docs/data/tables/npc_template.md section 7: 32 keys per line, sorted by
/// id and row key). Re-implements the prototype generator <c>riseonlinepoc/scripts/build_monster_info.py</c>.
/// </summary>
internal static partial class MonsterInfo
{
    public const string PackageSuffix = "/MonsterInfoDb.uasset";

    [GeneratedRegex("_\\d+_[0-9A-F]{32}$", RegexOptions.CultureInvariant)]
    private static partial Regex GuidSuffix();

    [GeneratedRegex("^\\d+(_\\d+)?$", RegexOptions.CultureInvariant)]
    private static partial Regex RowKey();

    /// <param name="record">The <c>{path, exports}</c> record of the MonsterInfoDb package.</param>
    /// <param name="pois">The rows of <c>worldmap-pois.jsonl</c> (placements of each id).</param>
    public static List<JObject> Build(JToken record, IEnumerable<JToken> pois)
    {
        if (record["error"] is not null)
        {
            throw new ExportException("monster info: exporter error for MonsterInfoDb");
        }

        var dt = (record["exports"] as JArray ?? new JArray()).FirstOrDefault(e => (string?)e["Type"] == "DataTable")
            ?? throw new ExportException("monster info: MonsterInfoDb has no DataTable export");
        var placed = new Dictionary<long, long>();
        var maps = new Dictionary<long, SortedSet<string>>();
        foreach (var p in pois)
        {
            var layer = (string?)p["layer"];
            if (layer is not ("Npc" or "Mob" or "Boss") || p["identifier"] is not { Type: JTokenType.Integer } idToken)
            {
                continue;
            }

            var id = (long)idToken;
            var count = WorldMap.Truthy(p["sourceCount"]) ? (long)p["sourceCount"]! : 1;
            placed[id] = placed.GetValueOrDefault(id) + count;
            if (!maps.TryGetValue(id, out var set))
            {
                set = new SortedSet<string>(StringComparer.Ordinal);
                maps[id] = set;
            }

            set.Add((string?)p["map"] ?? string.Empty);
        }

        var rows = new List<JObject>();
        foreach (var prop in (dt["Rows"] as JObject ?? new JObject()).Properties())
        {
            var key = prop.Name;
            if (!RowKey().IsMatch(key))
            {
                throw new ExportException($"monster info: row key {key} is not <id> or <id>_<n>");
            }

            var r = (JObject)Clean(prop.Value);
            var rid = long.Parse(key.Split('_')[0], NumberStyles.None, CultureInfo.InvariantCulture);
            var duplicate = key.Contains('_', StringComparison.Ordinal);
            var row = new JObject
            {
                ["id"] = rid,
                ["rowKey"] = key,
                ["duplicateRow"] = duplicate,
                ["ssidColumn"] = Get(r, "SSID"),
                ["name"] = Get(r, "Name"),
                ["nation"] = Text(r["Nation"]),
                ["class"] = Asset(r["Class"]),
                ["skeletalMesh"] = Asset(r["SkeletonMesh"]),
                ["meshMaterial"] = Asset(r["MeshMateryal"]),
                ["animInstance"] = Asset(r["AnimInstance"]),
                ["capsuleHeight"] = Get(r, "CapsuleHeight"),
                ["capsuleRadius"] = Get(r, "CapsuleRadius"),
                ["pawnCapsuleHeight"] = Get(r, "PawnCapsuleHeight"),
                ["pawnCapsuleRadius"] = Get(r, "PawnCapsuleRadius"),
                ["decalSize"] = Get(r, "DecalSize"),
                ["meshLocation"] = Get(r, "MeshLocation"),
                ["meshRotation"] = Get(r, "MeshRotation"),
                ["scale3D"] = Get(r, "Scale3D"),
                ["sItem"] = Get(r, "SITEM"),
                ["boxLife"] = Get(r, "BoxLife"),
                ["familyType"] = Get(r, "FamilyType"),
                ["npcRank"] = Get(r, "NpcRank"),
                ["npcTitle"] = Get(r, "NpcTitle"),
                ["isTargetSelectDisabled"] = Get(r, "IsTargetSlectDisabled"),
                ["meleeSkillWaitDelay"] = new JArray(Get(r, "MeleSkillWaitDelayMin"), Get(r, "MeleSkillWaitDelayMax")),
                ["rangeSkillDelay"] = new JArray(Get(r, "RangeSkillDelayMin"), Get(r, "RangeSkillDelayMax")),
                ["agreeHpTurns"] = Get(r, "AgreeHpTurns"),
                ["monsterFx"] = Get(r, "MonsterFx"),
                ["aiSummary"] = AiSummary(r["AISetting"]),
                ["worldMapPlacements"] = duplicate ? 0 : placed.GetValueOrDefault(rid),
                ["worldMaps"] = duplicate || !maps.TryGetValue(rid, out var mapSet) ? new JArray() : new JArray(mapSet),
                ["ai"] = Get(r, "AISetting"),
            };
            rows.Add((JObject)Json.SortKeys(row));
        }

        return rows
            .OrderBy(r => (long)r["id"]!)
            .ThenBy(r => (string?)r["rowKey"], StringComparer.Ordinal)
            .ToList();
    }

    /// <summary>Strips Blueprint user-struct GUID suffixes (<c>Name_2_0123...</c>) from every key, recursively.</summary>
    private static JToken Clean(JToken v)
    {
        switch (v)
        {
            case JObject o:
                var result = new JObject();
                foreach (var p in o.Properties())
                {
                    result[GuidSuffix().Replace(p.Name, string.Empty)] = Clean(p.Value);
                }

                return result;
            case JArray a:
                return new JArray(a.Select(Clean));
            default:
                return v.DeepClone();
        }
    }

    private static JToken Get(JToken? o, string key) => o is JObject obj && obj.TryGetValue(key, out var v) ? v.DeepClone() : JValue.CreateNull();

    private static JToken Or(params JToken[] values)
    {
        foreach (var v in values.SkipLast(1))
        {
            if (WorldMap.Truthy(v))
            {
                return v;
            }
        }

        return values[^1];
    }

    private static JToken Text(JToken? v) =>
        v is JObject o ? Or(Get(o, "CultureInvariantString"), Get(o, "LocalizedString"), Get(o, "SourceString")) : v?.DeepClone() ?? JValue.CreateNull();

    private static JToken Asset(JToken? v) =>
        v is JObject o ? Or(Get(o, "AssetPathName"), Get(o, "ObjectPath")) : v?.DeepClone() ?? JValue.CreateNull();

    private static JToken EnumTail(JToken v)
    {
        if (v.Type != JTokenType.String)
        {
            return v;
        }

        var s = (string)v!;
        var i = s.LastIndexOf("::", StringComparison.Ordinal);
        return i >= 0 ? s[(i + 2)..] : s;
    }

    private static JObject OrEmpty(JToken? v) => WorldMap.Truthy(v) && v is JObject o ? o : new JObject();

    private static JToken AiSummary(JToken? aiToken)
    {
        if (aiToken is not JObject ai)
        {
            return JValue.CreateNull();
        }

        JToken Speed(string setting, string cfg) => Get(OrEmpty(OrEmpty(ai[setting])[cfg]), "MovementSpeed");
        var idle = OrEmpty(ai["IdleSetting"]);
        var atk = OrEmpty(ai["AttackSetting"]);
        var melee = OrEmpty(atk["Melee"]);
        var ranged = OrEmpty(atk["Ranged"]);
        var triggers = OrEmpty(idle["IdleBehaviorConfig"])["WithinDistanceTriggers"];
        var aggro = WorldMap.Truthy(triggers) && triggers is JArray list ? Get(list[0], "Distance") : JValue.CreateNull();
        return new JObject
        {
            ["tag"] = Get(ai, "Tag"),
            ["behaviorTree"] = Asset(ai["BehaviorTree"]),
            ["initialBehavior"] = EnumTail(Get(ai, "InitialBehavior")),
            ["idleType"] = EnumTail(Get(idle, "IdleType")),
            ["idleSpeed"] = Speed("IdleSetting", "IdleBehaviorConfig"),
            ["followSpeed"] = Speed("FollowSetting", "FollowBehaviorConfig"),
            ["meleeSpeed"] = Get(OrEmpty(melee["AttackMeleeBehaviorConfig"]), "MovementSpeed"),
            ["aggroDistance"] = aggro,
            ["maxRandLocationDistance"] = Get(idle, "MaxRandLocationDistance"),
            ["maxSlotDistance"] = Get(idle, "MaxSlotDistance"),
            ["targetsConsiderationRadius"] = Get(atk, "TargetsConsiderationRadius"),
            ["attackMeleeDistance"] = Get(melee, "AttackMeleeDistance"),
            ["attackRangedDistance"] = Get(ranged, "AttackRangedDistance"),
            ["groupType"] = EnumTail(Get(idle, "GroupType")),
            ["groupRadius"] = Get(idle, "GroupRadius"),
            ["agrryMode"] = Get(ai, "AgrryMode"),
        };
    }
}
