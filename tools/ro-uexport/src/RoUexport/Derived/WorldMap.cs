using Newtonsoft.Json.Linq;

namespace RoUexport.Derived;

/// <summary>
/// Flattens the WorldMapSystem data assets (<c>WorldMapDefinition</c>, field <c>BakedPois</c>) into the
/// two snapshot files read by the <c>worldmap_pois</c> and <c>worldmap_maps</c> extractors
/// (docs/data/tables/map_poi.md, map.md). Re-implements the prototype generator
/// <c>riseonlinepoc/scripts/build_worldmap_pois.py</c>: same keys, values and row order.
/// </summary>
internal static class WorldMap
{
    public sealed record Result(IReadOnlyList<JObject> Rows, JObject Maps);

    /// <param name="records">The <c>{path, exports}</c> records of the data assets.</param>
    public static Result Build(IEnumerable<JToken> records)
    {
        // Last record per path wins (the exporter writes one record per path).
        var byPath = new Dictionary<string, JToken>(StringComparer.Ordinal);
        var order = new List<string>();
        foreach (var rec in records)
        {
            var path = (string?)rec["path"] ?? throw new ExportException("world map: record without path");
            if (rec["error"] is not null)
            {
                throw new ExportException($"world map: exporter error for {path}");
            }

            if (!byPath.ContainsKey(path))
            {
                order.Add(path);
            }

            byPath[path] = rec;
        }

        var rows = new List<JObject>();
        var maps = new SortedDictionary<string, JObject>(StringComparer.Ordinal);
        foreach (var path in order)
        {
            foreach (var exp in byPath[path]["exports"] ?? new JArray())
            {
                if ((string?)exp["Type"] != "WorldMapDefinition")
                {
                    continue;
                }

                var p = exp["Properties"] as JObject ?? new JObject();
                var mapId = Truthy(p["MapId"]) ? (string)p["MapId"]! : ((string?)exp["Name"] ?? string.Empty).Replace("DA_WorldMap_", string.Empty, StringComparison.Ordinal);
                var pkg = p.TryGetValue("MapPackageName", out var pkgName) ? pkgName.DeepClone() : new JValue(string.Empty);
                var counts = new SortedDictionary<string, long>(StringComparer.Ordinal);
                foreach (var group in Items(p["BakedPois"]))
                {
                    var layer = LayerName(group["Layer"]);
                    foreach (var e in Items(group["Entries"]))
                    {
                        var loc = e["WorldLocation"] as JObject ?? new JObject();
                        rows.Add(new JObject
                        {
                            ["identifier"] = Value(e["Identifier"]),
                            ["label"] = TextOf(e["Label"]),
                            ["layer"] = layer,
                            ["map"] = mapId,
                            ["mapPackage"] = pkg.DeepClone(),
                            ["sourceCount"] = Value(e["SourceCount"]),
                            ["sourceId"] = Value(e["SourceId"]),
                            ["subtype"] = Value(e["Subtype"]),
                            ["x"] = Value(loc["X"]),
                            ["y"] = Value(loc["Y"]),
                            ["z"] = Value(loc["Z"]),
                        });
                        counts[layer] = counts.GetValueOrDefault(layer) + 1;
                    }
                }

                var levels = p["Levels"] as JArray;
                var lv = levels is { Count: > 0 } && levels[0] is JObject first ? first : new JObject();
                var poiCounts = new JObject();
                foreach (var (k, v) in counts)
                {
                    poiCounts[k] = v;
                }

                maps[mapId] = (JObject)Json.SortKeys(new JObject
                {
                    ["asset"] = path,
                    ["mapPackage"] = pkg.DeepClone(),
                    ["displayName"] = TextOf(p["DisplayName"]),
                    ["worldBoundsMin"] = Value(p["WorldBoundsMin"]),
                    ["worldBoundsMax"] = Value(p["WorldBoundsMax"]),
                    ["northRotation"] = Value(p["NorthRotation"]),
                    ["tileWorldSize"] = Value(p["TileWorldSize"]),
                    ["tilePixelSize"] = Value(p["TilePixelSize"]),
                    ["tilesX"] = Value(lv["TilesX"]),
                    ["tilesY"] = Value(lv["TilesY"]),
                    ["poiCounts"] = poiCounts,
                });
            }
        }

        // Stable sort, as Python's sorted().
        var sortedRows = rows.Order(Comparer<JObject>.Create(CompareRows)).ToList();
        var doc = new JObject();
        foreach (var (k, v) in maps)
        {
            doc[k] = v;
        }

        return new Result(sortedRows, doc);
    }

    // Sort key of the prototype: (map, layer, identifier or 0, label, x or 0, y or 0).
    private static int CompareRows(JObject a, JObject b)
    {
        var c = string.CompareOrdinal((string?)a["map"], (string?)b["map"]);
        if (c == 0)
        {
            c = string.CompareOrdinal((string?)a["layer"], (string?)b["layer"]);
        }

        if (c == 0)
        {
            c = Num(a["identifier"]).CompareTo(Num(b["identifier"]));
        }

        if (c == 0)
        {
            c = string.CompareOrdinal((string?)a["label"], (string?)b["label"]);
        }

        if (c == 0)
        {
            c = Num(a["x"]).CompareTo(Num(b["x"]));
        }

        if (c == 0)
        {
            c = Num(a["y"]).CompareTo(Num(b["y"]));
        }

        return c;
    }

    private static double Num(JToken? t) => t is { Type: JTokenType.Integer or JTokenType.Float } ? (double)t : 0.0;

    private static IEnumerable<JToken> Items(JToken? t) => t as JArray ?? new JArray();

    private static JToken Value(JToken? t) => t?.DeepClone() ?? JValue.CreateNull();

    private static string LayerName(JToken? v)
    {
        var s = v?.Type == JTokenType.String ? (string)v! : v?.ToString() ?? "None";
        var i = s.LastIndexOf("::", StringComparison.Ordinal);
        return i >= 0 ? s[(i + 2)..] : s;
    }

    /// <summary>Python truthiness of a JSON value (null, "", 0, false, empty list/object are false).</summary>
    internal static bool Truthy(JToken? t) => t switch
    {
        null => false,
        JValue { Type: JTokenType.Null } => false,
        JValue { Type: JTokenType.String } v => ((string?)v)?.Length > 0,
        JValue { Type: JTokenType.Boolean } v => (bool)v,
        JValue { Type: JTokenType.Integer } v => (long)v != 0,
        JValue { Type: JTokenType.Float } v => (double)v != 0.0,
        JArray a => a.Count > 0,
        JObject o => o.Count > 0,
        _ => true,
    };

    /// <summary>Text of an FText: LocalizedString, else SourceString, else CultureInvariantString (K73), else ""; a plain string as is.</summary>
    internal static JToken TextOf(JToken? t)
    {
        if (t is JObject o)
        {
            if (Truthy(o["LocalizedString"]))
            {
                return o["LocalizedString"]!.DeepClone();
            }

            if (Truthy(o["SourceString"]))
            {
                return o["SourceString"]!.DeepClone();
            }

            // K73: a text without a source string (culture invariant) is exported; the prototype
            // wrote "" here (325 POI labels, all 49 map display names of build 2026-12-04).
            return Truthy(o["CultureInvariantString"]) ? o["CultureInvariantString"]!.DeepClone() : new JValue(string.Empty);
        }

        return Truthy(t) ? t!.DeepClone() : new JValue(string.Empty);
    }
}
