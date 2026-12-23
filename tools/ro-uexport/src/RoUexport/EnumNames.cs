using System.Globalization;
using Newtonsoft.Json.Linq;

namespace RoUexport;

/// <summary>
/// Enum member names with their FName number (task 14E-3). UE shows an FName with number N &gt; 0 as
/// <c>Base_{N-1}</c> (FName::ToString). The usmap stores enum member names as plain strings and drops the
/// number, so CUE4Parse writes e.g. <c>PlayerResHpType::Player_USER_IS_FARM</c> for the values 6 .. 10, whose
/// real names are <c>Player_USER_IS_FARM_1</c> .. <c>_5</c>. <c>tools/ro-uexport/enum-names.json</c> holds, for
/// every native enum member whose FName number is not 0, the displayed name read from the memory dump of the build;
/// it is applied to the usmap enums before anything is decoded, so every enum value written (EnumProperty, enum
/// ByteProperty, type defaults) carries its number. Names read from the packages (NameProperty, object names, map
/// keys, Blueprint enums) already come with their number (CUE4Parse <c>FName.Text</c>).
/// </summary>
internal sealed class EnumNames
{
    private EnumNames(
        IReadOnlyDictionary<string, IReadOnlyDictionary<long, string>> overrides,
        IReadOnlyDictionary<string, IReadOnlyDictionary<long, string>> aliases,
        string sha256)
    {
        Overrides = overrides;
        Aliases = aliases;
        Sha256 = sha256;
    }

    /// <summary>Enum name (as the usmap keys it) -> value -> displayed member name.</summary>
    public IReadOnlyDictionary<string, IReadOnlyDictionary<long, string>> Overrides { get; }

    /// <summary>
    /// Enum name -> value -> the usmap name expected for a value two members share (the usmap keeps one of them).
    /// Only these values may keep the usmap name; any other mismatch means the file is stale.
    /// </summary>
    public IReadOnlyDictionary<string, IReadOnlyDictionary<long, string>> Aliases { get; }

    public string Sha256 { get; }

    public sealed record ApplyResult(int Applied, IReadOnlyList<string> StillAmbiguous, IReadOnlyList<string> AliasesKept);

    /// <summary>A JSON object <c>{"&lt;value&gt;": "&lt;name&gt;"}</c> as a value map.</summary>
    private static SortedDictionary<long, string> ValueMap(string enumName, JObject obj)
    {
        var map = new SortedDictionary<long, string>();
        foreach (var n in obj.Properties())
        {
            if (!long.TryParse(n.Name, NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out var value) || n.Value.Type != JTokenType.String)
            {
                throw new ExportException($"enum names: {enumName}.{n.Name} is not \"<value>\": \"<name>\"");
            }

            map[value] = (string)n.Value!;
        }

        return map;
    }

    /// <summary>FName::ToString: number 0 = the base name, number N &gt; 0 = <c>Base_{N-1}</c>.</summary>
    public static string Display(string name, uint number) =>
        number == 0 ? name : string.Create(CultureInfo.InvariantCulture, $"{name}_{number - 1}");

    public static EnumNames Load(string file)
    {
        if (!File.Exists(file))
        {
            throw new ExportException($"enum names file {file} not found");
        }

        var bytes = File.ReadAllBytes(file);
        var root = Json.Parse(System.Text.Encoding.UTF8.GetString(bytes)) as JObject
            ?? throw new ExportException("enum names: the document is not an object");
        var enums = root["enums"] as JObject ?? throw new ExportException("enum names: missing \"enums\"");
        var result = new SortedDictionary<string, IReadOnlyDictionary<long, string>>(StringComparer.Ordinal);
        var aliases = new SortedDictionary<string, IReadOnlyDictionary<long, string>>(StringComparer.Ordinal);
        foreach (var e in enums.Properties())
        {
            var status = (string?)e.Value["status"];
            if (status is not "verified")
            {
                throw new ExportException($"enum names: {e.Name} needs \"status\": \"verified\" (names are read from the dump, never guessed)");
            }

            if (string.IsNullOrWhiteSpace((string?)e.Value["source"]))
            {
                throw new ExportException($"enum names: {e.Name} has no source");
            }

            var names = e.Value["names"] as JObject ?? throw new ExportException($"enum names: {e.Name} has no names");
            var map = new SortedDictionary<long, string>();
            foreach (var n in names.Properties())
            {
                if (!long.TryParse(n.Name, NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out var value) || n.Value.Type != JTokenType.String)
                {
                    throw new ExportException($"enum names: {e.Name}.{n.Name} is not \"<value>\": \"<name>\"");
                }

                map[value] = (string)n.Value!;
            }

            result[e.Name] = map;
            if (e.Value["aliases"] is JObject aliasObject)
            {
                aliases[e.Name] = ValueMap(e.Name, aliasObject);
            }
        }

        return new EnumNames(result, aliases, Hashing.Sha256Hex(bytes));
    }

    /// <summary>
    /// Writes the numbered names into the usmap enums. Each override must be a name with an FName number
    /// (<c>Base_&lt;digits&gt;</c>) whose base is the usmap name of that value; when the usmap holds another member for
    /// the value (two members share it), the usmap name is kept and listed. An unknown enum or value is an error.
    /// </summary>
    /// <returns>The number of names replaced, and the enums that still hold one name for several values.</returns>
    public static ApplyResult Apply(
        Dictionary<string, Dictionary<long, string>> enums,
        IReadOnlyDictionary<string, IReadOnlyDictionary<long, string>> overrides,
        IReadOnlyDictionary<string, IReadOnlyDictionary<long, string>> aliases)
    {
        var applied = 0;
        var kept = new List<string>();
        foreach (var (enumName, names) in overrides)
        {
            if (!enums.TryGetValue(enumName, out var members))
            {
                throw new ExportException($"enum names: enum {enumName} is not in the usmap");
            }

            foreach (var (value, name) in names)
            {
                if (!members.TryGetValue(value, out var plain))
                {
                    throw new ExportException($"enum names: {enumName} has no value {value} in the usmap");
                }

                var cut = name.LastIndexOf('_');
                if (cut <= 0 || cut == name.Length - 1 || !name[(cut + 1)..].All(char.IsAsciiDigit))
                {
                    throw new ExportException($"enum names: {enumName} value {value}: {name} is not a name with an FName number");
                }

                if (!string.Equals(name[..cut], plain, StringComparison.Ordinal))
                {
                    // Two members share this value and the usmap keeps the other one (Res_4096 and Res_Max = 12):
                    // allowed only where the file declares it; anything else means the file no longer fits the build.
                    if (aliases.TryGetValue(enumName, out var declared) && declared.TryGetValue(value, out var expected)
                        && string.Equals(expected, plain, StringComparison.Ordinal))
                    {
                        kept.Add($"{enumName} {value}: {name} kept as {plain}");
                        continue;
                    }

                    throw new ExportException(
                        $"enum names: {enumName} value {value}: the usmap name {plain} is neither the base of {name} nor a declared alias (enum-names.json is stale for this build)");
                }

                members[value] = name;
                applied++;
            }
        }

        var ambiguous = enums
            .Where(e => e.Value.Values.GroupBy(v => v, StringComparer.Ordinal).Any(g => g.Count() > 1))
            .Select(e => e.Key)
            .Order(StringComparer.Ordinal)
            .ToList();
        if (ambiguous.Count > 0)
        {
            // The C1 failure signal: values that would be written with one name (FName numbers missing from the file).
            throw new ExportException(
                $"enum names: {string.Join(", ", ambiguous)} still give one name to several values; re-read the numbered names from the dump (enum-names.json)");
        }

        return new ApplyResult(applied, ambiguous, kept);
    }
}
