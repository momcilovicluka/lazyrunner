using OpenTelemetry;
using Shop.Billing;

var builder = WebApplication.CreateBuilder(args);
builder.Services.AddOpenApi();
// Its logs as structured events, when something says where to: lazyrunner does ("logs" in its profile).
if (builder.Configuration["OTEL_EXPORTER_OTLP_LOGS_ENDPOINT"] is not null)
{
    builder.Logging.AddOpenTelemetry(logs => logs.IncludeScopes = true);
    builder.Services.AddOpenTelemetry().UseOtlpExporter();
}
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
