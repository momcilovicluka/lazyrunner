namespace Shop.Billing;

/// <summary>An invoice's number and what it comes to.</summary>
public static class Invoicing
{
    public static string Number(int id, int year) => $"{year}-{id:D5}";

    public static decimal Amount(int id) => 10 + id * 3.25m;
}
