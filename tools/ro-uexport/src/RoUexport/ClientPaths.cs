using System.Globalization;

namespace RoUexport;

/// <summary>
/// Which client a check of one client build reads (K337; the same rule as <c>ro_gamedb::client</c>). The installed
/// client follows the official patches, so a test that compares the client with the committed data of one build
/// reads a kept copy of that build: <c>RO_CLIENT_PAKS_DIR_&lt;build&gt;</c> (the build name upper-cased, every
/// character other than a letter or digit as <c>_</c>, e.g. <c>RO_CLIENT_PAKS_DIR_2026_12_17</c>). Without it the
/// general <c>RO_CLIENT_PAKS_DIR</c> is taken only when its client is verified to be that build: the size of the
/// program <c>RiseOnline-Win64-Shipping.exe</c> two levels above the pak directory names the build
/// (<see cref="ExeSizes"/>). Anything else is an error naming the variables, never their values.
/// docs/tools/ro-uexport.md section 2a.
/// </summary>
internal static class ClientPaths
{
    /// <summary>The client program, seen from the pak directory (<c>Content/Paks</c> to <c>Binaries/Win64</c>).</summary>
    public const string ShippingExeRelative = "../../Binaries/Win64/RiseOnline-Win64-Shipping.exe";

    /// <summary>
    /// The size in bytes of the official client program of each build, as the launcher installed it
    /// (docs/tools/build-diff.md, the file lists of the patches 17.0.0 and 17.0.1). The sizes differ, so the size
    /// alone names the build.
    /// </summary>
    public static readonly IReadOnlyList<(string Build, long Size)> ExeSizes =
    [
        ("2026-12-04", 96_514_976),
        ("2026-12-17", 99_312_032),
        ("2026-12-23", 96_463_264),
    ];

    /// <summary>The per-build form of a variable: <c>RO_CLIENT_PAKS_DIR</c> and <c>2026-12-17</c> give <c>RO_CLIENT_PAKS_DIR_2026_12_17</c>.</summary>
    public static string PerBuildVariable(string variable, string build) =>
        variable + "_" + new string(build.Select(c => char.IsAsciiLetterOrDigit(c) ? char.ToUpperInvariant(c) : '_').ToArray());

    /// <summary>The build whose official program has <paramref name="size"/> bytes, or null.</summary>
    public static string? BuildOfExeSize(long size) => ExeSizes.Where(e => e.Size == size).Select(e => e.Build).FirstOrDefault();

    /// <summary>The client program of the pak directory <paramref name="paksDir"/>.</summary>
    public static string ShippingExe(string paksDir) =>
        Path.Combine(paksDir, "..", "..", "Binaries", "Win64", "RiseOnline-Win64-Shipping.exe");

    /// <summary>
    /// Chooses the pak directory for a check of <paramref name="build"/>. <paramref name="perBuild"/> and
    /// <paramref name="general"/> are the values of the per-build and the general variable (blank counts as not
    /// set); <paramref name="generalExeSize"/> is the size of <see cref="ShippingExe"/> of the general directory,
    /// null when that file is missing. The per-build directory is taken as it is; the general one only when its
    /// program names the build. Returns the directory and the variable it came from; throws
    /// <see cref="ExportException"/> with a message that names variables and sizes only.
    /// </summary>
    public static (string PaksDir, string Variable) ChoosePaksDir(string build, string? perBuild, string? general, long? generalExeSize)
    {
        var generalVariable = ExportConfig.PaksDirVariable;
        var pinned = PerBuildVariable(generalVariable, build);
        if (!string.IsNullOrWhiteSpace(perBuild))
        {
            return (perBuild.Trim(), pinned);
        }

        var fix = $"set {pinned} to a kept copy of the client of build {build}";
        if (string.IsNullOrWhiteSpace(general))
        {
            throw new ExportException($"neither {pinned} nor {generalVariable} is set (environment or .env): {fix}");
        }

        if (generalExeSize is not { } size)
        {
            throw new ExportException($"{pinned} is not set, and the build of {generalVariable} cannot be verified: it has no {ShippingExeRelative}. {char.ToUpperInvariant(fix[0])}{fix[1..]}");
        }

        var bytes = size.ToString(CultureInfo.InvariantCulture);
        return BuildOfExeSize(size) switch
        {
            { } found when found == build => (general.Trim(), generalVariable),
            { } found => throw new ExportException($"{pinned} is not set, and {generalVariable} holds client build {found} ({ShippingExeRelative} of {bytes} bytes), not {build}: {fix}"),
            null => throw new ExportException($"{pinned} is not set, and {generalVariable} holds an unknown client ({ShippingExeRelative} of {bytes} bytes, no build of docs/tools/ro-uexport.md section 2a has it): {fix}"),
        };
    }
}
