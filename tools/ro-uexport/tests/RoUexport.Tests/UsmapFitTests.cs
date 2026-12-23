using Newtonsoft.Json.Linq;
using RoUexport;
using RoUexport.Levels;
using Serilog;
using Xunit;

namespace RoUexport.Tests;

public sealed class UsmapFitTests
{
    [Theory]
    [InlineData("{\"NetCullDistanceSquared\":4.06444e-40}", true)]
    [InlineData("{\"A\":[{\"BaseTurnRate\":1e284}]}", true)]
    [InlineData("{\"X\":0.0,\"Y\":-203618.72,\"Z\":0.0001}", false)]
    public void Integers_read_as_floats_and_absurd_floats_look_broken(string json, bool broken) =>
        Assert.Equal(broken, DecodeCheck.LooksBroken(Json.Parse(json)));

    [Fact]
    public void Every_placed_actor_but_the_world_settings_needs_a_root_component()
    {
        var without = (JObject)Json.Parse("{\"SSid\":80008}");
        var with = (JObject)Json.Parse("{\"RootComponent\":{\"ObjectPath\":\"/Game/Maps/L.7\"}}");
        Assert.True(DecodeCheck.LostRoot("NPC_C", without));
        Assert.False(DecodeCheck.LostRoot("NPC_C", with));
        Assert.False(DecodeCheck.LostRoot(LevelClasses.WorldSettingsClass, without));
    }

    [Fact]
    public void Messages_of_the_package_reader_are_counted_per_form()
    {
        ReaderMessages.Listen();
        Log.Warning("Could not read {0} named {1} correctly", "FishArea_C", "B");
        Log.Warning("Could not read {0} named {1} correctly", "FishArea_C", "A");
        Log.Information("mounted");

        var json = ReaderMessages.ToJson();

        var form = Assert.Single(json.Properties());
        Assert.Equal("Warning: Could not read {0} named {1} correctly", form.Name);
        Assert.Equal(2, (long)form.Value["count"]!);
        Assert.Equal(2, ((JArray)form.Value["examples"]!).Count);
    }
}
