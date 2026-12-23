using Newtonsoft.Json.Linq;

namespace RoUexport.Levels;

/// <summary>
/// Heuristic of docs/data/level-export.md section 5 ("instances whose decode looks broken"): a
/// property read against the wrong class layout gives absurd floats (BaseTurnRate 1e284 in the
/// unpinned 14f prototype). No game coordinate, time or rate comes near 1e15. An object reference read as a float
/// gives a value next to zero instead (NetCullDistanceSquared 4e-40, client 17.0.0 with the usmap of 2026-12-04);
/// build 2026-12-04 stores no such value in any mapped actor.
/// </summary>
internal static class DecodeCheck
{
    public const double Limit = 1e15;

    /// <summary>The smallest normal 32-bit float: no authored value is below it, small integers read as floats are.</summary>
    public const double Smallest = 1.17549435e-38;

    public static bool LooksBroken(JToken token) => token switch
    {
        JValue { Type: JTokenType.Float } v => LooksBroken((double)v),
        JContainer c => c.Children().Any(LooksBroken),
        _ => false,
    };

    /// <summary>
    /// Whether a placed actor lost its root component. Every placed actor has one, so it has no position without: the
    /// decode stopped early or read another property. The settings actor of a level is the only one without a place.
    /// </summary>
    public static bool LostRoot(string pattern, JObject properties) =>
        pattern != LevelClasses.WorldSettingsClass && properties["RootComponent"] is not JObject;

    private static bool LooksBroken(double v) => !double.IsFinite(v) || Math.Abs(v) > Limit || (v != 0 && Math.Abs(v) < Smallest);
}
