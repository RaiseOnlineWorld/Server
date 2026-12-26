using System.Globalization;
using System.Text.RegularExpressions;
using CUE4Parse.UE4.Kismet;
using CUE4Parse.UE4.Objects.UObject;
using Newtonsoft.Json;
using Newtonsoft.Json.Linq;

namespace RoUexport.Kismet;

/// <summary>
/// The <c>kismet</c> command (docs/tools/ro-uexport.md section 12): the Blueprint (Kismet) bytecode of every
/// function of the selected packages as CUE4Parse's expression tree, one JSON line per function. Port of the
/// prototype's <c>cue4parse-export kismet</c> mode, read through the pinned provider (one copy per path).
/// </summary>
internal static class KismetExporter
{
    public const string BytecodeFile = "kismet.jsonl";
    public const string ReportFile = "kismet-report.json";

    /// <summary>The <c>--on-error</c> values: stop at the first failing package, or record it in the report and go on.</summary>
    public const string OnErrorStop = "stop";
    public const string OnErrorRecord = "record";

    /// <summary>Bound of one regular expression match over one path (the pattern comes from the command line).</summary>
    public static readonly TimeSpan MatchTimeout = TimeSpan.FromSeconds(2);

    /// <summary>
    /// The serializer settings of a bytecode line. The expressions are written by CUE4Parse's own
    /// <c>KismetExpressionConverter</c> (<c>Token</c> = the <c>EX_*</c> name, then the members of the expression).
    /// Unlike the prototype, no <c>$type</c> names: they carry assembly versions and the token names the expression already.
    /// </summary>
    public static readonly JsonSerializerSettings Settings = new()
    {
        ReferenceLoopHandling = ReferenceLoopHandling.Ignore,
        Formatting = Formatting.None,
        NullValueHandling = NullValueHandling.Ignore,
        Culture = CultureInfo.InvariantCulture,
    };

    /// <summary>The <c>--match</c> pattern: case-insensitive like the prototype's; an invalid one is a usage error.</summary>
    public static Regex Pattern(string text)
    {
        if (text.Length == 0)
        {
            throw new UsageException("--match must not be empty");
        }

        try
        {
            return new Regex(text, RegexOptions.IgnoreCase | RegexOptions.CultureInvariant, MatchTimeout);
        }
        catch (ArgumentException e)
        {
            throw new UsageException($"--match is not a valid regular expression: {e.Message}");
        }
    }

    /// <summary>The <c>--on-error</c> value; default <see cref="OnErrorStop"/>.</summary>
    public static bool RecordErrors(string? value) => value switch
    {
        null or OnErrorStop => false,
        OnErrorRecord => true,
        _ => throw new UsageException($"--on-error must be {OnErrorStop} or {OnErrorRecord}"),
    };

    /// <summary>Package paths (<c>.uasset</c>, <c>.umap</c>) the pattern matches, in the given (ordinal) order.</summary>
    public static List<string> Select(IEnumerable<string> paths, Regex pattern) =>
        paths.Where(p => (p.EndsWith(".uasset", StringComparison.OrdinalIgnoreCase) || p.EndsWith(".umap", StringComparison.OrdinalIgnoreCase))
            && pattern.IsMatch(p)).ToList();

    /// <summary>
    /// One bytecode line: <c>{path, func, outer, offsets, bytecode}</c>. <c>offsets</c> holds the
    /// <c>StatementIndex</c> of every top-level statement (its byte offset in the function's script), parallel to
    /// <c>bytecode</c>, so the <c>CodeOffset</c> of a jump can be mapped to a statement. <c>outer</c> is left out when
    /// the function has none.
    /// </summary>
    public static string Line(string path, string func, string? outer, KismetExpression[] bytecode)
    {
        var offsets = bytecode.Select(e => e.StatementIndex).ToArray();
        return JsonConvert.SerializeObject(new { path, func, outer, offsets, bytecode }, Settings);
    }

    /// <summary>The report document (deterministic: no time and no machine data).</summary>
    public static JObject Report(
        string build,
        string? cue4parse,
        string usmapSha256,
        string match,
        int packagesMatched,
        int packagesWithBytecode,
        long functions,
        FileSummary file,
        IReadOnlyList<(string Path, string? Func, string Error)> failures) =>
        new()
        {
            ["tool"] = "ro-uexport",
            ["command"] = "kismet",
            ["build"] = build,
            ["cue4parse"] = cue4parse,
            ["usmapSha256"] = usmapSha256,
            ["match"] = match,
            ["packagesMatched"] = packagesMatched,
            ["packagesWithBytecode"] = packagesWithBytecode,
            ["functions"] = functions,
            ["file"] = new JObject
            {
                ["path"] = file.Path,
                ["rows"] = file.Rows,
                ["bytes"] = file.Bytes,
                ["sha256"] = file.Sha256,
                ["replacedCharacters"] = file.ReplacedCharacters,
            },
            ["failures"] = new JArray(failures.Select(f =>
            {
                var o = new JObject { ["path"] = f.Path };
                if (f.Func is not null)
                {
                    o["func"] = f.Func;
                }

                o["error"] = f.Error;
                return o;
            })),
        };

    /// <summary>
    /// Writes <see cref="BytecodeFile"/> and then <see cref="ReportFile"/> into <paramref name="outDir"/>. An old report is
    /// deleted first, so a report exists only for a finished run. A package (or a function) that fails stops the run,
    /// unless <paramref name="recordErrors"/>: then it is listed in the report and the run goes on. Returns the number of
    /// failures.
    /// </summary>
    public static int Run(PinnedProvider pp, Regex pattern, string patternText, string outDir, string build, bool recordErrors, Action<string> log)
    {
        Directory.CreateDirectory(outDir);
        var reportPath = Path.Combine(outDir, ReportFile);
        if (File.Exists(reportPath))
        {
            File.Delete(reportPath);
        }

        var paths = Select(pp.Paths, pattern);
        if (paths.Count == 0)
        {
            throw new ExportException("kismet: no .uasset or .umap path matches --match");
        }

        // Off by default in CUE4Parse: only with it does UStruct deserialization read ScriptBytecode.
        pp.Provider.ReadScriptData = true;
        log($"kismet: {paths.Count} packages match");

        var failures = new List<(string Path, string? Func, string Error)>();
        var withBytecode = 0;
        long functions = 0;
        FileSummary summary;
        using (var w = new JsonlWriter(Path.Combine(outDir, BytecodeFile)))
        {
            foreach (var path in paths)
            {
                List<UStruct> structs;
                try
                {
                    structs = pp.LoadPackage(path).GetExports().OfType<UStruct>().Where(s => s.ScriptBytecode is { Length: > 0 }).ToList();
                }
                catch (Exception e) when (e is not ExportException || recordErrors)
                {
                    Fail(path, null, e);
                    continue;
                }

                if (structs.Count > 0)
                {
                    withBytecode++;
                }

                foreach (var s in structs)
                {
                    string line;
                    try
                    {
                        line = Line(path, s.Name, s.Outer?.Name.Text, s.ScriptBytecode);
                    }
                    catch (Exception e) when (e is not ExportException || recordErrors)
                    {
                        Fail(path, s.Name, e);
                        continue;
                    }

                    w.WriteLine(line);
                    functions++;
                }
            }

            summary = w.Finish(BytecodeFile);
        }

        log($"kismet: {functions} functions from {withBytecode} packages, {failures.Count} failures");
        var report = Report(build, Runner.CueVersion(), pp.UsmapSha256, patternText, paths.Count, withBytecode, functions, summary, failures);
        var temp = reportPath + ".tmp";
        Json.WriteIndentedDocument(temp, ReportFile, report);
        File.Move(temp, reportPath, overwrite: true);
        return failures.Count;

        void Fail(string path, string? func, Exception e)
        {
            // CUE4Parse messages may quote the key (R-SEC-1).
            var message = Secrets.Scrub($"{e.GetType().Name}: {e.Message}", Secrets.Key);
            if (!recordErrors)
            {
                throw new ExportException($"kismet: cannot export {path}{(func is null ? string.Empty : ":" + func)}: {message}", e);
            }

            failures.Add((path, func, message));
            log($"kismet: failed {path}{(func is null ? string.Empty : ":" + func)}: {message}");
        }
    }
}
