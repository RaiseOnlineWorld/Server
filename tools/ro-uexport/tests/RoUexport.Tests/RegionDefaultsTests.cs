using Newtonsoft.Json.Linq;
using RoUexport.Levels;
using Xunit;

namespace RoUexport.Tests;

/// <summary>Task 14E-2: native defaults the 14f region tables need (special areas, spline curves).</summary>
public sealed class RegionDefaultsTests
{
    private static NativeDefaults Shipped() =>
        NativeDefaults.Load(Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", "native-defaults.json"));

    private static readonly string[] SplineOwners =
    {
        "/Script/Engine.Default__SplineComponent",
        "/Script/RiseOnline.Default__MMOFishingArea:Spline",
        "/Script/RiseOnline.Default__MMOSpecialReginon:Spline",
        "/Script/RiseOnline.Default__MMOQuestAreaRegion:Spline",
        "/Script/RiseOnline.Default__MMOSafetyAreaRegion:Spline",
        "/Script/RiseOnline.Default__SpecialRegionArea:Spline",
        "/Script/RiseOnline.Default__SpecialSkillArea:Spline",
        "/Script/RiseOnline.Default__AntiAllianceArea:Spline",
    };

    [Fact]
    public void Special_region_area_defaults_are_read_from_the_dump()
    {
        Assert.True(Shipped().TryGet("/Script/RiseOnline.Default__SpecialRegionArea", out var e));
        Assert.Equal("verified", e.Status);
        Assert.Equal(200.0, (double)e.Properties["ProteanBaseRadius"]!);
        Assert.Equal(200.0, (double)e.Properties["LunaskarBaseRadius"]!);
        Assert.Equal(0, (int)e.Properties["RoomNumber"]!);
    }

    [Fact]
    public void Special_skill_area_lists_default_to_four_empty_class_lists()
    {
        Assert.True(Shipped().TryGet("/Script/RiseOnline.Default__SpecialSkillArea", out var e));
        Assert.Equal("verified", e.Status);
        foreach (var list in new[] { "BlockedSkillList", "EnabledSkillList" })
        {
            var value = (JObject)e.Properties[list]!;
            Assert.Equal(new[] { "WarriorSkillList", "RogueSkillList", "MageSkillList", "PriestSkillList" }, value.Properties().Select(p => p.Name));
            Assert.All(value.Properties(), p => Assert.Empty((JArray)p.Value));
        }

        Assert.Empty((JArray)e.Properties["OverrideSkillInfoList"]!);
    }

    [Fact]
    public void Every_region_spline_default_has_two_points_per_curve()
    {
        var defaults = Shipped();
        foreach (var owner in SplineOwners)
        {
            Assert.True(defaults.TryGet(owner, out var e), owner);
            Assert.Equal("verified", e.Status);
            var curves = (JObject)e.Properties["SplineCurves"]!;
            Assert.Equal(new[] { "position", "Rotation", "Scale" }, curves.Properties().Select(p => p.Name));
            foreach (var c in curves.Properties())
            {
                var points = (JArray)c.Value["Points"]!;
                Assert.Equal(2, points.Count);
                Assert.Equal(new[] { 0.0, 1.0 }, points.Select(p => (double)p["InVal"]!));
            }

            Assert.Equal(100.0, (double)curves["position"]!["Points"]![1]!["OutVal"]!["X"]!);
            Assert.Equal(1.0, (double)curves["Rotation"]!["Points"]![0]!["OutVal"]!["W"]!);
        }
    }

    [Fact]
    public void A_spline_without_a_rotation_curve_gets_the_default_curve_and_keeps_its_own()
    {
        Assert.True(Shipped().TryGet("/Script/RiseOnline.Default__MMOSpecialReginon:Spline", out var e));
        var r = new ResolvedProperties();
        r.AddLayer((JObject)Json.Parse("{\"SplineCurves\":{\"position\":{\"Points\":[{\"InVal\":0.0}]},\"Scale\":{\"Points\":[]},\"ReparamTable\":{\"Points\":[]}}}"), "instance");
        r.AddLayer(e.Properties, ResolvedProperties.NativePrefix + e.ObjectPath);

        var curves = (JObject)r.Properties["SplineCurves"]!;
        Assert.Single((JArray)curves["position"]!["Points"]!);
        Assert.Empty((JArray)curves["Scale"]!["Points"]!);
        Assert.Equal(2, ((JArray)curves["Rotation"]!["Points"]!).Count);
        Assert.Equal(new[] { "instance", ResolvedProperties.NativePrefix + e.ObjectPath }, r.Origins["SplineCurves"]);
    }
}
