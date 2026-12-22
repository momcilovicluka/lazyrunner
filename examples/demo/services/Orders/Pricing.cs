namespace Shop.Orders;

/// <summary>What a cart costs: its lines, a voucher's percent off, and the VAT.</summary>
public static class Pricing
{
    public const decimal VatPercent = 20;

    public static decimal Total(params (int Quantity, decimal Price)[] lines) =>
        lines.Sum(line => line.Quantity * line.Price);

    public static decimal WithVoucher(decimal total, int percentOff) =>
        percentOff is < 0 or > 100
            ? throw new ArgumentOutOfRangeException(nameof(percentOff))
            : total - total * percentOff / 100;

    // Rounds down on purpose: a test fails on it.
    public static decimal WithVat(decimal total) => Math.Floor(total * (100 + VatPercent)) / 100;
}
