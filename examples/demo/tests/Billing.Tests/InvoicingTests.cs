using Shop.Billing;
using Xunit;

namespace Billing.Tests;

public class InvoicingTests
{
    [Fact]
    public void ANumberHasItsYearAndFiveDigits() => Assert.Equal("2026-00012", Invoicing.Number(12, 2026));

    [Fact]
    public void AnAmountGrowsWithTheId() => Assert.True(Invoicing.Amount(13) > Invoicing.Amount(12));
}
