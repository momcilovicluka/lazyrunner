using Shop.Billing;

var builder = WebApplication.CreateBuilder(args);
builder.Services.AddOpenApi();
var app = builder.Build();
app.MapOpenApi();

app.MapGet("/", () => "Billing API").ExcludeFromDescription();

app.MapGet("/api/invoices/{id:int}", (int id, ILogger<Program> log) =>
{
    log.LogInformation("Loading invoice {Id}", id);
    if (id % 7 == 0)
        throw new InvalidOperationException($"Invoice {id} has no currency.");
    return Results.Ok(new Invoice(id, Invoicing.Number(id, 2026), Invoicing.Amount(id), "EUR"));
}).WithSummary("One invoice");

app.MapPost("/api/invoices/{id:int}/send", (int id) => Results.Accepted()).WithSummary("Email an invoice");

app.Run();

record Invoice(int Id, string Number, decimal Amount, string Currency);
