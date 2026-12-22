using Shop.Orders;
using Xunit;

namespace Orders.Tests;

public class PricingTests
{
    [Fact]
    public void AnEmptyCartCostsNothing() => Assert.Equal(0m, Pricing.Total());

    [Fact]
    public void TheTotalAddsUpItsLines() => Assert.Equal(34.90m, Pricing.Total((2, 12.50m), (1, 9.90m)));

    [Theory]
    [InlineData(0, 80)]
    [InlineData(25, 60)]
    [InlineData(100, 0)]
    public void AVoucherTakesItsPercentOff(int percentOff, int expected) =>
        Assert.Equal(expected, Pricing.WithVoucher(80m, percentOff));

    [Fact]
    public void AVoucherOverTheWholePriceIsRefused() =>
        Assert.Throws<ArgumentOutOfRangeException>(() => Pricing.WithVoucher(80m, 101));

    // Fails on purpose, so the tests view (T) has a failure to show.
    [Fact]
    public void VatRoundsTheHalfCentUp()
    {
        var total = Pricing.WithVat(10.288m);
        Assert.Equal(12.35m, total);
    }

    [Fact(Skip = "No refunds yet")]
    public void ARefundGivesTheVatBack() => Assert.Fail();
}
