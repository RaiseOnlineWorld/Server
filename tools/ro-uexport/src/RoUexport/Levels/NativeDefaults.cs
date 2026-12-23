using Newtonsoft.Json.Linq;

namespace RoUexport.Levels;

/// <summary>
/// Native default values (step 4 of docs/data/level-export.md section 4): values of native class
/// default objects and their subobjects, which are not in the paks. Read from a JSON file
/// (<c>tools/ro-uexport/native-defaults.json</c>) whose every entry names its source (memory dump of
/// the build, or the UE 5.8 engine constructor).
/// </summary>
internal sealed class NativeDefaults
{
    public sealed record Entry(string ObjectPath, string Status, string Source, JObject Properties, bool TypeDefaults);

    private readonly Dictionary<string, Entry> _entries;

    private NativeDefaults(Dictionary<string, Entry> entries, string sha256)
    {
        _entries = entries;
        Sha256 = sha256;
    }

    public string Sha256 { get; }

    public static NativeDefaults Load(string file)
    {
        if (!File.Exists(file))
        {
            throw new ExportException($"native defaults file {file} not found");
        }

        var bytes = File.ReadAllBytes(file);
        var root = Json.Parse(System.Text.Encoding.UTF8.GetString(bytes)) as JObject
            ?? throw new ExportException("native defaults: the document is not an object");
        var objects = root["objects"] as JObject ?? throw new ExportException("native defaults: missing \"objects\"");
        var entries = new Dictionary<string, Entry>(StringComparer.Ordinal);
        foreach (var p in objects.Properties())
        {
            if (!p.Name.StartsWith("/Script/", StringComparison.Ordinal))
            {
                throw new ExportException($"native defaults: {p.Name} is not a /Script/ object path");
            }

            var source = (string?)p.Value["source"];
            if (string.IsNullOrWhiteSpace(source))
            {
                throw new ExportException($"native defaults: {p.Name} has no source");
            }

            var status = (string?)p.Value["status"];
            if (status is not ("verified" or "guessed"))
            {
                throw new ExportException($"native defaults: {p.Name} needs \"status\": \"verified\" or \"guessed\"");
            }

            var props = p.Value["properties"] as JObject ?? new JObject();
            var typeDefaults = p.Value["typeDefaults"]?.Type == JTokenType.Boolean && (bool)p.Value["typeDefaults"]!;
            var unknown = ((JObject)p.Value).Properties().Select(x => x.Name).Except(new[] { "status", "source", "properties", "typeDefaults" }, StringComparer.Ordinal).ToList();
            if (unknown.Count > 0)
            {
                throw new ExportException($"native defaults: {p.Name} has unknown keys {string.Join(", ", unknown)}");
            }

            entries[p.Name] = new Entry(p.Name, status, source, props, typeDefaults);
        }

        return new NativeDefaults(entries, Hashing.Sha256Hex(bytes));
    }

    public bool TryGet(string objectPath, out Entry entry) => _entries.TryGetValue(objectPath, out entry!);

    public int Count => _entries.Count;

    public int CountWithStatus(string status) => _entries.Values.Count(e => string.Equals(e.Status, status, StringComparison.Ordinal));
}
