using RoUexport;
using Xunit;

namespace RoUexport.Tests;

public sealed class PinRulesTests
{
    [Theory]
    [InlineData("pakchunk61-WindowsClient.utoc", 0)]
    [InlineData("pakchunk0-WindowsClient.pak", 0)]
    [InlineData("pakchunk62-WindowsClient_0_P.utoc", 1)]
    [InlineData("pakchunk0-WindowsClient_0_P.pak", 1)]
    [InlineData("pakchunk0-WindowsClient_1_P.pak", 2)]
    [InlineData("global.utoc", 0)]
    public void Tier_ranks_patch_containers_over_base(string container, int expected)
    {
        Assert.Equal(expected, PinRules.Tier(container));
    }

    [Fact]
    public void Choose_takes_the_patch_tier_then_the_ordinal_first_container()
    {
        var copies = new[]
        {
            new PinCopy("pakchunk61-WindowsClient.utoc", 53289),
            new PinCopy("pakchunk62-WindowsClient_0_P.utoc", 55480),
            new PinCopy("pakchunk108-WindowsClient_0_P.utoc", 55480),
            new PinCopy("pakchunk48-WindowsClient.utoc", 53289),
        };

        var choice = PinRules.Choose("p.uasset", copies);

        Assert.Equal(2, choice.Chosen);
        Assert.Equal(new[] { 1, 2 }, choice.TierCopies.Order().ToArray());
        Assert.Equal(1, choice.Tier);
    }

    [Fact]
    public void Choose_is_independent_of_the_mount_order()
    {
        var a = new[] { new PinCopy("b_0_P.utoc", 5), new PinCopy("a_0_P.utoc", 5), new PinCopy("c.utoc", 4) };
        var b = new[] { a[2], a[0], a[1] };

        Assert.Equal("a_0_P.utoc", a[PinRules.Choose("p", a).Chosen].Container);
        Assert.Equal("a_0_P.utoc", b[PinRules.Choose("p", b).Chosen].Container);
    }

    [Fact]
    public void Choose_stops_when_the_chosen_tier_differs_in_size()
    {
        var copies = new[] { new PinCopy("a_0_P.utoc", 5), new PinCopy("b_0_P.utoc", 6), new PinCopy("c.utoc", 6) };

        var ex = Assert.Throws<ExportException>(() => PinRules.Choose("RiseOnline/x.uasset", copies));

        Assert.Contains("RiseOnline/x.uasset", ex.Message, StringComparison.Ordinal);
        Assert.Contains("size", ex.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void Base_copies_may_differ_from_the_patch_tier()
    {
        var copies = new[] { new PinCopy("a.utoc", 1), new PinCopy("b_0_P.utoc", 9) };

        var choice = PinRules.Choose("p", copies);

        Assert.Equal(1, choice.Chosen);
        Assert.Single(choice.TierCopies);
    }

    [Fact]
    public void Hashes_must_be_equal_within_the_tier()
    {
        PinRules.CheckHashes("p", new[] { "aa", "aa", "aa" });
        var ex = Assert.Throws<ExportException>(() => PinRules.CheckHashes("RiseOnline/y.uasset", new[] { "aa", "ab" }));
        Assert.Contains("SHA-256", ex.Message, StringComparison.Ordinal);
        Assert.Contains("RiseOnline/y.uasset", ex.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void Choose_rejects_an_empty_copy_list()
    {
        Assert.Throws<ExportException>(() => PinRules.Choose("p", Array.Empty<PinCopy>()));
    }
}
