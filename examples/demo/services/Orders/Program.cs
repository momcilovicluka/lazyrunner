using OpenTelemetry;
using Shop.Orders;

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

var orders = Enumerable.Range(1001, 40)
    .Select(id => new Order(id, $"Order {id}", Pricing.WithVat(20 + id % 17 * 7.5m)))
    .ToList();

app.MapGet("/", () => "Orders API").ExcludeFromDescription();

app.MapGet("/api/orders", (ILogger<Program> log, int page = 1) =>
{
    log.LogInformation("Listing orders, page {Page}", page);
    return orders.Skip((page - 1) * 10).Take(10);
}).WithSummary("A page of orders");

app.MapGet("/api/orders/{id:int}", (int id, ILogger<Program> log) =>
{
    var order = orders.FirstOrDefault(order => order.Id == id);
    if (order is null)
        return Results.NotFound();
    log.LogInformation("Loaded order {Id} ({Total})", id, order.Total);
    return Results.Ok(order);
}).WithSummary("One order");

app.MapPost("/api/orders", (ILogger<Program> log) =>
{
    var order = new Order(orders.Max(order => order.Id) + 1, "New order", Pricing.WithVat(49.90m));
    orders.Add(order);
    log.LogInformation("Created order {Id}", order.Id);
    return Results.Created($"/api/orders/{order.Id}", order);
}).WithSummary("Place an order");

app.MapGet("/api/orders/report", async (ILogger<Program> log) =>
{
    log.LogInformation("Building the monthly report");
    await Task.Delay(1400);
    log.LogWarning("The report scanned all {Count} orders - it needs an index", orders.Count);
    return Results.Ok(new { orders.Count, Total = orders.Sum(order => order.Total) });
}).WithSummary("The monthly report");

app.Run();

record Order(int Id, string Name, decimal Total);
