using Newtonsoft.Json.Linq;
using RoUexport;
using RoUexport.Levels;
using Xunit;

namespace RoUexport.Tests;

public sealed class ResolveTests
{
    private static JObject O(string json) => (JObject)Json.Parse(json);

    [Fact]
    public void Instance_values_win_and_absent_values_come_from_the_template()
    {
        var r = new ResolvedProperties();
        r.AddLayer(O("{\"TownNation\":\"Nation::KARUS\",\"GateName\":\"A\"}"), "instance");
        r.AddLayer(O("{\"Nation\":\"Nation::KARUS\",\"LvlMin\":1,\"GateName\":\"B\"}"), "/Game/P.Default__P_C");

        Assert.Equal("{\"TownNation\":\"Nation::KARUS\",\"GateName\":\"A\",\"Nation\":\"Nation::KARUS\",\"LvlMin\":1}", Json.Compact(r.Properties));
        Assert.Equal(new[] { "instance" }, r.Origins["GateName"]);
        Assert.Equal(new[] { "/Game/P.Default__P_C" }, r.Origins["LvlMin"]);
    }

    [Fact]
    public void An_explicit_null_on_the_instance_is_kept()
    {
        var r = new ResolvedProperties();
        r.AddLayer(O("{\"GoodSprite\":null}"), "instance");
        r.AddLayer(O("{\"GoodSprite\":{\"ObjectName\":\"T'x'\",\"ObjectPath\":\"/Game/x.0\"}}"), "t");

        Assert.Equal(JTokenType.Null, r.Properties["GoodSprite"]!.Type);
        Assert.Equal(new[] { "instance" }, r.Origins["GoodSprite"]);
    }

    [Fact]
    public void Tagged_structs_are_merged_member_by_member()
    {
        var r = new ResolvedProperties();
        r.AddLayer(O("{\"BodyInstance\":{\"MaxAngularVelocity\":3599.9998}}"), "instance");
        r.AddLayer(O("{\"BodyInstance\":{\"CollisionProfileName\":\"Trigger\",\"MaxAngularVelocity\":1.0}}"), "tmpl");

        Assert.Equal("{\"MaxAngularVelocity\":3599.9998,\"CollisionProfileName\":\"Trigger\"}", Json.Compact(r.Properties["BodyInstance"]!));
        Assert.Equal(new[] { "instance", "tmpl" }, r.Origins["BodyInstance"]);
    }

    [Fact]
    public void Leaf_objects_are_never_merged()
    {
        var r = new ResolvedProperties();
        r.AddLayer(O("{\"PortalName\":{\"CultureInvariantString\":\"x\"},\"Ref\":{\"ObjectName\":\"A'a'\",\"ObjectPath\":\"/Game/a.1\"}}"), "instance");
        r.AddLayer(O("{\"PortalName\":{\"Namespace\":\"\",\"Key\":\"k\",\"SourceString\":\"y\",\"LocalizedString\":\"y\"},\"Ref\":{\"ObjectName\":\"B'b'\",\"ObjectPath\":\"/Game/b.2\",\"Extra\":1}}"), "t");

        Assert.Equal("{\"CultureInvariantString\":\"x\"}", Json.Compact(r.Properties["PortalName"]!));
        Assert.Equal("{\"ObjectName\":\"A'a'\",\"ObjectPath\":\"/Game/a.1\"}", Json.Compact(r.Properties["Ref"]!));
        Assert.Equal(new[] { "instance" }, r.Origins["Ref"]);
    }

    [Fact]
    public void Arrays_are_replaced_whole()
    {
        var r = new ResolvedProperties();
        r.AddLayer(O("{\"EquipItem\":[1]}"), "instance");
        r.AddLayer(O("{\"EquipItem\":[1,2,3,4]}"), "t");

        Assert.Equal("[1]", Json.Compact(r.Properties["EquipItem"]!));
    }

    [Fact]
    public void A_template_value_is_copied_not_shared()
    {
        var template = O("{\"S\":{\"A\":1}}");
        var r = new ResolvedProperties();
        r.AddLayer(new JObject(), "instance");
        r.AddLayer(template, "t");
        ((JObject)r.Properties["S"]!)["A"] = 2;

        Assert.Equal(1, template["S"]!["A"]!.Value<int>());
    }

    [Fact]
    public void Counts_per_step_follow_the_first_contributing_source()
    {
        var r = new ResolvedProperties();
        r.AddLayer(O("{\"A\":1}"), "instance");
        r.AddLayer(O("{\"B\":1}"), "/Game/x.Default__x_C");
        r.AddLayer(O("{\"C\":1}"), "native:/Script/RiseOnline.Default__MMOFishingArea");
        r.AddLayer(O("{\"D\":0}"), "type-default:/Script/RiseOnline.Default__MMOFishingArea");

        var steps = r.Origins.Values.Select(v => ResolvedProperties.Step(v[0])).ToArray();
        Assert.Equal(new[] { "instance", "blueprint", "native", "type-default" }, steps);
    }

    [Theory]
    [InlineData("BoolProperty", null, "false")]
    [InlineData("IntProperty", null, "0")]
    [InlineData("ByteProperty", null, "0")]
    [InlineData("FloatProperty", null, "0.0")]
    [InlineData("DoubleProperty", null, "0.0")]
    [InlineData("NameProperty", null, "\"None\"")]
    [InlineData("StrProperty", null, "\"\"")]
    [InlineData("ArrayProperty", null, "[]")]
    [InlineData("ObjectProperty", null, "null")]
    [InlineData("EnumProperty", "Nation::NONE", "\"Nation::NONE\"")]
    [InlineData("ByteProperty", "ECraftType::None", "\"ECraftType::None\"")]
    public void Type_defaults_follow_the_property_type(string type, string? enumZero, string expected)
    {
        var value = TypeDefaults.For(type, enumZero, isEnum: enumZero is not null);
        Assert.NotNull(value);
        Assert.Equal(expected, Json.Compact(value!));
    }

    [Theory]
    [InlineData("StructProperty")]
    [InlineData("TextProperty")]
    [InlineData("MapProperty")]
    public void Types_without_a_safe_default_are_left_out(string type)
    {
        Assert.Null(TypeDefaults.For(type, null, isEnum: false));
    }

    [Fact]
    public void An_enum_without_a_zero_member_has_no_default()
    {
        Assert.Null(TypeDefaults.For("EnumProperty", null, isEnum: true));
    }
}

public sealed class DecodeCheckTests
{
    [Theory]
    [InlineData("{\"BaseTurnRate\":1e284}", true)]
    [InlineData("{\"S\":{\"A\":[1.0,-8.6e9]}}", false)]
    [InlineData("{\"S\":{\"A\":[1.0,-2.4e17]}}", true)]
    [InlineData("{\"X\":100000.0,\"Id\":9223372036854775807}", false)]
    public void Huge_floats_mark_a_broken_decode(string json, bool broken)
    {
        Assert.Equal(broken, RoUexport.Levels.DecodeCheck.LooksBroken(RoUexport.Json.Parse(json)));
    }
}

public sealed class NativeTypeDefaultTests
{
    private static RoUexport.Levels.NativeMember M(string name, string type, string? enumName = null) => new(name, type, enumName);

    [Fact]
    public void Type_defaults_cover_only_the_members_the_class_declares()
    {
        // MMOFishingArea : Actor. AActor's constructor sets bCanBeDamaged true, NetUpdateFrequency 100 ...:
        // zero values for the engine parent would be wrong, so they must stay unresolved.
        var schema = new Dictionary<string, (string? Super, RoUexport.Levels.NativeMember[] Members)>
        {
            ["MMOFishingArea"] = ("Actor", new[] { M("UseItem", "IntProperty"), M("ForwardAxis", "EnumProperty", "ESplineMeshAxis"), M("Scale", "StructProperty") }),
            ["Actor"] = ("Object", new[] { M("bCanBeDamaged", "BoolProperty"), M("NetUpdateFrequency", "FloatProperty") }),
        };
        var skipped = new List<string>();

        var result = RoUexport.Levels.TypeDefaults.ForNativeClass(
            "MMOFishingArea",
            c => schema.TryGetValue(c, out var s) ? s.Members : null,
            e => e == "ESplineMeshAxis" ? "ESplineMeshAxis::X" : null,
            skipped);

        Assert.Equal("{\"UseItem\":0,\"ForwardAxis\":\"ESplineMeshAxis::X\"}", RoUexport.Json.Compact(result));
        Assert.Equal(new[] { "Scale" }, skipped);
    }

    [Fact]
    public void An_unknown_native_class_is_an_error()
    {
        Assert.Throws<RoUexport.ExportException>(() => RoUexport.Levels.TypeDefaults.ForNativeClass("Nope", _ => null, _ => null, new List<string>()));
    }
}
