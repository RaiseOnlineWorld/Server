using CUE4Parse.MappingsProvider;
using CUE4Parse.UE4.Assets;
using CUE4Parse.UE4.Objects.UObject;
using Newtonsoft.Json.Linq;

namespace RoUexport.Levels;

/// <summary>
/// The level export of docs/data/level-export.md: for every level package, the exports of the mapped
/// actor classes and their components, with every property resolved through the archetype chain
/// (instance, component template / class default objects child to parent, native default).
/// </summary>
internal sealed class LevelExporter
{
    private readonly PinnedProvider _pp;
    private readonly NativeDefaults _native;
    private readonly TypeMappings? _mappings;
    private readonly Dictionary<string, List<string>> _classChains = new(StringComparer.Ordinal);
    private readonly Dictionary<string, JObject> _templateProps = new(StringComparer.Ordinal);
    private readonly SortedDictionary<string, TemplateRecord> _templatesUsed = new(StringComparer.Ordinal);
    private readonly SortedDictionary<string, JObject> _nativeUsed = new(StringComparer.Ordinal);
    private readonly Dictionary<string, JObject> _nativeTypeDefaults = new(StringComparer.Ordinal);
    private readonly Dictionary<string, UStruct> _blueprintClasses = new(StringComparer.Ordinal);
    private readonly Dictionary<string, List<string>> _blueprintChains = new(StringComparer.Ordinal);
    private readonly Dictionary<string, JObject> _blueprintDefaults = new(StringComparer.Ordinal);

    /// <summary>The level whose package or cells <see cref="ExportPackage"/> reads now.</summary>
    private string _currentLevel = string.Empty;

    public LevelExporter(PinnedProvider pp, NativeDefaults native)
    {
        _pp = pp;
        _native = native;
        _mappings = pp.Provider.MappingsForGame;
    }

    /// <summary>Counts written to the export report (all keys in ordinal order).</summary>
    public SortedDictionary<string, long> ClassCounts { get; } = new(StringComparer.Ordinal);

    public SortedDictionary<string, SortedDictionary<string, long>> ClassCountsPerLevel { get; } = new(StringComparer.Ordinal);

    /// <summary>Every placed actor class of each level (the level's package and its cells), mapped or not, with counts (export v11, K390 (3)).</summary>
    public SortedDictionary<string, SortedDictionary<string, long>> PlacedClassCountsPerLevel { get; } = new(StringComparer.Ordinal);

    public SortedDictionary<string, long> StepCounts { get; } = new(StringComparer.Ordinal);

    /// <summary>Resolved values taken from a native default entry, per entry status (verified / guessed).</summary>
    public SortedDictionary<string, long> NativeValuesByStatus { get; } = new(StringComparer.Ordinal);

    /// <summary>Native template objects reached without an entry in the native defaults file, with the number of exports.</summary>
    public SortedDictionary<string, long> MissingNativeDefaults { get; } = new(StringComparer.Ordinal);

    public long ExportsWritten { get; private set; }

    /// <summary>The mapped-class patterns that matched at least one actor.</summary>
    public HashSet<string> MatchedPatterns { get; } = new(StringComparer.Ordinal);

    /// <summary>Exports whose stored properties look like a broken decode (<see cref="DecodeCheck"/>), as level:export.</summary>
    public SortedSet<string> SuspiciousExports { get; } = new(StringComparer.Ordinal);

    /// <summary>Placed actors without a root component (<see cref="DecodeCheck.LostRoot"/>), as level:actor (class).</summary>
    public SortedSet<string> ActorsWithoutRoot { get; } = new(StringComparer.Ordinal);

    /// <summary>Members of a native class with <c>typeDefaults</c> that got no type default, as object:member.</summary>
    public SortedSet<string> NativeMembersWithoutDefault { get; } = new(StringComparer.Ordinal);

    /// <summary>Blueprint-declared members that got no type default (struct, text, map, set, or an enum without a value-0 member), as Class.Member.</summary>
    public SortedSet<string> BlueprintMembersWithoutDefault { get; } = new(StringComparer.Ordinal);

    private sealed record TemplateRecord(string Package, int Index, string Name, string Class, string? Template, JObject Properties);

    private abstract record TemplateRef;

    private sealed record ExportTemplate(IoPackage Package, int Index, string Label) : TemplateRef;

    private sealed record NativeTemplate(string ObjectPath) : TemplateRef;

    /// <summary>
    /// Exports one level: its own package and, for a World Partition level, its <paramref name="cells"/> joined to it
    /// (<see cref="LevelPackages"/>). The exports of a cell follow those of the packages before it, with their indices
    /// moved behind them; a level without cells gives the same line as before there were cells. Returns null when the
    /// level has no mapped actor.
    /// </summary>
    public JObject? ExportLevel(string path, IReadOnlyList<string> cells)
    {
        var exports = new JArray();
        var perClass = new SortedDictionary<string, long>(StringComparer.Ordinal);
        _currentLevel = path;
        var first = ExportPackage(path, 0, isCell: false, exports, perClass);
        var firstOfCell = new Dictionary<string, int>(StringComparer.Ordinal);
        foreach (var cell in cells)
        {
            firstOfCell.Add(LevelPackages.GamePath(cell), first);
            first += ExportPackage(cell, first, isCell: true, exports, perClass);
        }

        if (exports.Count == 0)
        {
            return null;
        }

        if (cells.Count > 0)
        {
            foreach (var export in exports)
            {
                LevelPackages.JoinReferences(export["properties"]!, LevelPackages.GamePath(path), firstOfCell);
            }
        }

        ClassCountsPerLevel[path] = perClass;
        ExportsWritten += exports.Count;
        return new JObject { ["path"] = path, ["exports"] = exports };
    }

    /// <summary>
    /// Adds the mapped actors of one package and their components to <paramref name="exports"/>, with
    /// <paramref name="first"/> added to every index; returns the number of exports the package has.
    /// </summary>
    private int ExportPackage(string path, int first, bool isCell, JArray exports, SortedDictionary<string, long> perClass)
    {
        if (_pp.LoadPackage(path) is not IoPackage pkg)
        {
            throw new ExportException($"level {path} is not an IoStore package");
        }

        var count = pkg.ExportMap.Length;
        var classNames = new string[count];
        var chains = new List<string>[count];
        var outers = new int[count];
        var classKeys = new string?[count];
        for (var i = 0; i < count; i++)
        {
            var cls = pkg.ResolveObjectIndex(pkg.ExportMap[i].ClassIndex);
            classNames[i] = cls?.Name.Text ?? "None";
            chains[i] = ClassChain(cls);
            classKeys[i] = cls?.GetPathName(true);
            var oi = pkg.ExportMap[i].OuterIndex;
            outers[i] = oi.IsExport ? (int)oi.AsExport : -1;
        }

        // Every placed actor (outer = the level), mapped or not: the report lists them per level (export v11).
        var level = isCell ? _currentLevel : path;
        if (!PlacedClassCountsPerLevel.TryGetValue(level, out var placed))
        {
            placed = new SortedDictionary<string, long>(StringComparer.Ordinal);
            PlacedClassCountsPerLevel[level] = placed;
        }

        for (var i = 0; i < count; i++)
        {
            if (outers[i] >= 0 && classNames[outers[i]] == "Level")
            {
                placed[classNames[i]] = placed.GetValueOrDefault(classNames[i]) + 1;
            }
        }

        var selected = new bool[count];
        var actorOf = new int[count];
        for (var i = 0; i < count; i++)
        {
            actorOf[i] = -1;
            var pattern = LevelClasses.MatchingPattern(chains[i]);
            // Every cell has WorldSettings of its own, which the engine ignores; the level's are in its package.
            if (pattern is not null && !(isCell && pattern == LevelClasses.WorldSettingsClass))
            {
                selected[i] = true;
                actorOf[i] = i;
                MatchedPatterns.Add(pattern);
            }
        }

        // Components and other subobjects of a mapped actor (outer chain reaches it).
        for (var i = 0; i < count; i++)
        {
            if (selected[i])
            {
                continue;
            }

            var guard = 0;
            for (var o = outers[i]; o >= 0 && guard < count; o = outers[o], guard++)
            {
                if (actorOf[o] == o)
                {
                    selected[i] = true;
                    actorOf[i] = o;
                    break;
                }
            }
        }

        for (var i = 0; i < count; i++)
        {
            if (!selected[i])
            {
                continue;
            }

            var line = ExportOne(path, pkg, i, first, classNames, chains, outers, classKeys[i]);
            exports.Add(line);
            if (actorOf[i] == i && DecodeCheck.LostRoot(LevelClasses.MatchingPattern(chains[i])!, (JObject)line["properties"]!))
            {
                ActorsWithoutRoot.Add($"{path}:{(string?)line["name"]} ({classNames[i]})");
            }

            if (actorOf[i] == i)
            {
                perClass[classNames[i]] = perClass.GetValueOrDefault(classNames[i]) + 1;
                ClassCounts[classNames[i]] = ClassCounts.GetValueOrDefault(classNames[i]) + 1;
            }
        }

        return count;
    }

    /// <summary>
    /// Records the class defaults and component templates (<c>Default__*</c>, <c>*_GEN_VARIABLE</c>) of the Blueprint
    /// packages named <paramref name="assetNames"/>: classes the server needs although no level places them, spawned at
    /// run time (export v11, K390 (3): Titan's Arena). They leave as class-default lines like the templates of placed actors.
    /// </summary>
    public void AddRuntimeClassDefaults(IEnumerable<string> assetNames)
    {
        foreach (var name in assetNames)
        {
            var suffix = "/" + name + ".uasset";
            var path = _pp.PinnedPaths.Where(p => p.EndsWith(suffix, StringComparison.OrdinalIgnoreCase)).Order(StringComparer.Ordinal).FirstOrDefault()
                ?? throw new ExportException($"no package {name}.uasset (a client patch removed or renamed it?)");
            if (_pp.LoadPackage(path) is not IoPackage pkg)
            {
                throw new ExportException($"{path} is not an IoStore package");
            }

            for (var i = 0; i < pkg.ExportMap.Length; i++)
            {
                var exportName = pkg.CreateFNameFromMappedName(pkg.ExportMap[i].ObjectName).Text;
                if (!exportName.StartsWith("Default__", StringComparison.Ordinal) && !exportName.EndsWith("_GEN_VARIABLE", StringComparison.Ordinal))
                {
                    continue;
                }

                var obj = pkg.ExportsLazy[i].Value;
                var raw = Json.Parse(PackageExport.Serialize(obj));
                var props = raw["Properties"] as JObject ?? new JObject();
                var next = TemplateOf(pkg, i);
                _templatesUsed[$"{pkg.Name}.{obj.Name}"] = new TemplateRecord(
                    pkg.Name,
                    i,
                    obj.Name,
                    obj.ExportType,
                    next switch { ExportTemplate e => e.Label, NativeTemplate n => n.ObjectPath, _ => null },
                    props);
            }
        }
    }

    /// <summary>The <c>{path, classDefaults}</c> lines of every template and native default used, path order.</summary>
    public IEnumerable<JObject> ClassDefaultLines()
    {
        foreach (var group in _templatesUsed.Values.GroupBy(t => t.Package).OrderBy(g => g.Key, StringComparer.Ordinal))
        {
            var list = new JArray();
            foreach (var t in group.OrderBy(t => t.Index))
            {
                list.Add(new JObject
                {
                    ["objectPath"] = $"{t.Package}.{t.Name}",
                    ["index"] = t.Index,
                    ["class"] = t.Class,
                    ["template"] = t.Template,
                    ["properties"] = t.Properties.DeepClone(),
                });
            }

            yield return new JObject { ["path"] = group.Key, ["classDefaults"] = list };
        }

        if (_nativeUsed.Count > 0)
        {
            var natives = new JArray();
            foreach (var (_, v) in _nativeUsed)
            {
                natives.Add(v.DeepClone());
            }

            yield return new JObject { ["path"] = "/Script", ["classDefaults"] = natives };
        }
    }

    private JObject ExportOne(string path, IoPackage pkg, int i, int firstIndex, string[] classNames, List<string>[] chains, int[] outers, string? classKey)
    {
        var obj = pkg.ExportsLazy[i].Value;
        var raw = Json.Parse(PackageExport.Serialize(obj));
        var resolved = new ResolvedProperties();
        var stored = raw["Properties"] as JObject ?? new JObject();
        if (DecodeCheck.LooksBroken(stored))
        {
            SuspiciousExports.Add($"{path}:{obj.Name}");
        }

        resolved.AddLayer(stored, ResolvedProperties.InstanceLabel);

        var first = TemplateOf(pkg, i);
        var current = first;
        var guard = 0;
        while (current is ExportTemplate t)
        {
            if (guard++ >= 64)
            {
                throw new ExportException($"{path}:{obj.Name}: archetype chain longer than 64 objects");
            }

            resolved.AddLayer(TemplateProperties(t), t.Label);
            current = TemplateOf(t.Package, t.Index);
        }

        // Step 3 of docs/tools/ro-uexport.md section 7: a property declared by a Blueprint class of the chain and stored nowhere in its
        // class default objects has the zero value of its type (nothing else can set it).
        var blueprintChain = classKey is not null && _blueprintChains.TryGetValue(classKey, out var bp) ? bp : new List<string>();
        foreach (var bpClassPath in blueprintChain)
        {
            resolved.AddLayer(BlueprintTypeDefaults(bpClassPath), ResolvedProperties.TypeDefaultPrefix + bpClassPath);
        }

        if (current is NativeTemplate n)
        {
            AddNative(resolved, n.ObjectPath, path, obj.Name);
        }

        foreach (var origin in resolved.Origins.Values)
        {
            var step = ResolvedProperties.Step(origin[0]);
            StepCounts[step] = StepCounts.GetValueOrDefault(step) + 1;
            var nativePath = origin[0].StartsWith(ResolvedProperties.NativePrefix, StringComparison.Ordinal) ? origin[0][ResolvedProperties.NativePrefix.Length..]
                : origin[0].StartsWith(ResolvedProperties.TypeDefaultPrefix + "/Script/", StringComparison.Ordinal) ? origin[0][ResolvedProperties.TypeDefaultPrefix.Length..]
                : null;
            if (nativePath is not null && _native.TryGet(nativePath, out var entry))
            {
                NativeValuesByStatus[entry.Status] = NativeValuesByStatus.GetValueOrDefault(entry.Status) + 1;
            }
        }

        var origins = new JObject();
        foreach (var (name, labels) in resolved.Origins)
        {
            origins[name] = new JArray(labels);
        }

        var outer = outers[i];
        return new JObject
        {
            ["index"] = firstIndex + i,
            ["class"] = classNames[i],
            ["classChain"] = new JArray(chains[i]),
            ["name"] = obj.Name,
            ["package"] = LevelPackages.GamePath(path),
            ["outer"] = outer >= 0 ? pkg.CreateFNameFromMappedName(pkg.ExportMap[outer].ObjectName).Text : (pkg.ResolveObjectIndex(pkg.ExportMap[i].OuterIndex)?.Name.Text),
            ["outerIndex"] = outer >= 0 ? firstIndex + outer : null,
            ["outerClass"] = outer >= 0 ? classNames[outer] : null,
            ["template"] = first switch
            {
                ExportTemplate e => e.Label,
                NativeTemplate nt => nt.ObjectPath,
                _ => null,
            },
            ["properties"] = resolved.Properties,
            ["origins"] = origins,
        };
    }

    private TemplateRef? TemplateOf(IoPackage pkg, int index)
    {
        var ti = pkg.ExportMap[index].TemplateIndex;
        if (ti.IsNull)
        {
            return null;
        }

        var r = pkg.ResolveObjectIndex(ti) ?? throw new ExportException($"{pkg.Name}: template of export {index} does not resolve");
        if (r.Package is IoPackage owner && r.ExportIndex >= 0 && !ti.IsScriptImport)
        {
            return new ExportTemplate(owner, r.ExportIndex, r.GetPathName(true));
        }

        var objectPath = r.GetPathName(true);
        if (!objectPath.StartsWith("/Script/", StringComparison.Ordinal))
        {
            throw new ExportException($"{pkg.Name}: template {objectPath} of export {index} is neither an export nor a /Script/ object");
        }

        return new NativeTemplate(objectPath);
    }

    private JObject TemplateProperties(ExportTemplate t)
    {
        if (_templateProps.TryGetValue(t.Label, out var cached))
        {
            return cached;
        }

        var obj = t.Package.ExportsLazy[t.Index].Value;
        var raw = Json.Parse(PackageExport.Serialize(obj));
        var props = raw["Properties"] as JObject ?? new JObject();
        _templateProps[t.Label] = props;
        var next = TemplateOf(t.Package, t.Index);
        _templatesUsed[t.Label] = new TemplateRecord(
            t.Package.Name,
            t.Index,
            obj.Name,
            obj.ExportType,
            next switch { ExportTemplate e => e.Label, NativeTemplate n => n.ObjectPath, _ => null },
            props);
        return props;
    }

    private void AddNative(ResolvedProperties resolved, string objectPath, string level, string exportName)
    {
        if (!_native.TryGet(objectPath, out var entry))
        {
            MissingNativeDefaults[objectPath] = MissingNativeDefaults.GetValueOrDefault(objectPath) + 1;
            return;
        }

        resolved.AddLayer(entry.Properties, ResolvedProperties.NativePrefix + objectPath);
        JObject? typeDefaults = null;
        if (entry.TypeDefaults)
        {
            typeDefaults = TypeDefaultsOf(objectPath, level, exportName);
            resolved.AddLayer(typeDefaults, ResolvedProperties.TypeDefaultPrefix + objectPath);
        }

        if (!_nativeUsed.ContainsKey(objectPath))
        {
            var record = new JObject
            {
                ["objectPath"] = objectPath,
                ["status"] = entry.Status,
                ["source"] = entry.Source,
                ["properties"] = entry.Properties.DeepClone(),
            };
            if (typeDefaults is not null)
            {
                record["typeDefaults"] = typeDefaults.DeepClone();
            }

            _nativeUsed[objectPath] = record;
        }
    }

    /// <summary>Type defaults of every member of a native class (and its native parents) from the usmap.</summary>
    private JObject TypeDefaultsOf(string objectPath, string level, string exportName)
    {
        const string cdoPrefix = "Default__";
        var dot = objectPath.LastIndexOf('.');
        var objectName = dot >= 0 ? objectPath[(dot + 1)..] : objectPath;
        if (!objectName.StartsWith(cdoPrefix, StringComparison.Ordinal) || objectName.Contains(':', StringComparison.Ordinal))
        {
            throw new ExportException($"native defaults: typeDefaults is only allowed on a class default object ({objectPath}, {level}:{exportName})");
        }

        var className = objectName[cdoPrefix.Length..];
        if (_nativeTypeDefaults.TryGetValue(className, out var cached))
        {
            return cached;
        }

        var skipped = new List<string>();
        var result = TypeDefaults.ForNativeClass(className, DeclaredMembers, EnumZero, skipped);
        foreach (var name in skipped)
        {
            NativeMembersWithoutDefault.Add($"{objectPath}:{name}");
        }

        _nativeTypeDefaults[className] = result;
        return result;
    }

    /// <summary>The members a native class declares itself (usmap), in property index order.</summary>
    private IReadOnlyList<NativeMember>? DeclaredMembers(string className)
    {
        if (_mappings is null || !_mappings.Types.TryGetValue(className, out var st))
        {
            return null;
        }

        return st.Properties.OrderBy(p => p.Key)
            .Select(p => new NativeMember(p.Value.Name, p.Value.MappingType.Type, p.Value.MappingType.EnumName))
            .ToList();
    }

    /// <summary>
    /// Type defaults of the members a Blueprint class declares itself, read from the class
    /// (<c>ChildProperties</c> of the BlueprintGeneratedClass export, the same layout CUE4Parse decodes with).
    /// </summary>
    private JObject BlueprintTypeDefaults(string classPath)
    {
        if (_blueprintDefaults.TryGetValue(classPath, out var cached))
        {
            return cached;
        }

        if (!_blueprintClasses.TryGetValue(classPath, out var st))
        {
            throw new ExportException($"Blueprint class {classPath} was not loaded");
        }

        var result = new JObject();
        foreach (var field in st.ChildProperties ?? Array.Empty<FField>())
        {
            var name = field.Name.Text;
            if (result.ContainsKey(name))
            {
                continue;
            }

            var type = field.GetType().Name;
            type = type.StartsWith('F') ? type[1..] : type;
            var enumIndex = field switch
            {
                FEnumProperty e => e.Enum,
                FByteProperty b => b.Enum,
                _ => null,
            };
            var isEnum = enumIndex is { IsNull: false };
            var value = TypeDefaults.For(type, isEnum ? EnumZeroOf(enumIndex!) : null, isEnum);
            if (value is null)
            {
                BlueprintMembersWithoutDefault.Add($"{classPath}:{name}");
                continue;
            }

            result[name] = value;
        }

        _blueprintDefaults[classPath] = result;
        return result;
    }

    /// <summary><c>Enum::Member</c> of the value-0 member of an enum referenced by a property (Blueprint or native enum).</summary>
    private string? EnumZeroOf(FPackageIndex enumIndex)
    {
        var resolvedEnum = enumIndex.ResolvedObject;
        if (resolvedEnum is null)
        {
            return null;
        }

        var enumName = resolvedEnum.Name.Text;
        if (resolvedEnum.TryLoad(out var loaded) && loaded is UEnum ue)
        {
            foreach (var (member, value) in ue.Names)
            {
                if (value == 0)
                {
                    var text = member.Text;
                    return text.Contains("::", StringComparison.Ordinal) ? text : $"{enumName}::{text}";
                }
            }

            return null;
        }

        return EnumZero(enumName);
    }

    private string? EnumZero(string enumName)
    {
        if (_mappings is null || !_mappings.Enums.TryGetValue(enumName, out var members) || !members.TryGetValue(0, out var member))
        {
            return null;
        }

        return member.Contains("::", StringComparison.Ordinal) ? member : $"{enumName}::{member}";
    }

    /// <summary>Class name, then parent Blueprint class names, then the first native class as its /Script/ path.</summary>
    private List<string> ClassChain(ResolvedObject? cls)
    {
        if (cls is null)
        {
            return new List<string>();
        }

        var key = cls.GetPathName(true);
        if (_classChains.TryGetValue(key, out var cached))
        {
            return cached;
        }

        var chain = new List<string>();
        var structs = new List<string>();
        var current = cls;
        var guard = 0;
        while (current is not null && guard++ < 64)
        {
            var pathName = current.GetPathName(true);
            if (pathName.StartsWith("/Script/", StringComparison.Ordinal))
            {
                chain.Add(pathName);
                break;
            }

            chain.Add(current.Name.Text);
            if (!current.TryLoad(out var loaded) || loaded is not UStruct st)
            {
                throw new ExportException($"class {pathName} cannot be loaded to read its parent");
            }

            _blueprintClasses[pathName] = st;
            structs.Add(pathName);

            current = st.SuperStruct.IsNull ? null : st.SuperStruct.ResolvedObject;
        }

        _classChains[key] = chain;
        _blueprintChains[key] = structs;
        return chain;
    }
}
