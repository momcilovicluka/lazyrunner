// lazyrunner's faults on the calls between apps (#105). lazyrunner builds this into a startup hook and loads it into a
// .NET app (DOTNET_STARTUP_HOOKS) once a fault is set on one of its calls, or on the calls that come to it. Its own
// calls: it listens to HttpClient's diagnostics; for a call a fault in LAZYRUNNER_FAULTS matches, it waits (delay),
// throws (drop), or sends the call to lazyrunner's fault server instead (fail, mock). The calls that come to it from a
// browser app (their Origin or Referer is that app's port): a hosting startup (ASPNETCORE_HOSTINGSTARTUPASSEMBLIES)
// puts a middleware first in its pipeline that waits, drops the connection, or answers with the fault server's answer
// and the CORS headers a browser needs to see it. The app's own code doesn't change.
// In a worktree's slot (#36) every .NET app gets it, with LAZYRUNNER_PORT_MAP: each IHttpClientFactory client's calls
// to another app's port go to that app's moved port, and the middleware shows the app's CORS the main checkout's origin
// for a page on the slot's host, and the page its own origin in what the app allows.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Net.Http;
using System.Runtime.Loader;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.AspNetCore.Builder;
using Microsoft.AspNetCore.Hosting;
using Microsoft.AspNetCore.Http;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.Http;

[assembly: HostingStartup(typeof(Arrivals))]

internal static class StartupHook
{
    public static void Initialize()
    {
        try
        {
            var own = typeof(StartupHook).Assembly;
            AssemblyLoadContext.Default.Resolving += (context, name) => name.Name == own.GetName().Name ? own : null;
            DiagnosticListener.AllListeners.Subscribe(new Listeners());
        }
        catch
        {
        }
    }
}

/// The faults in LAZYRUNNER_FAULTS, read again as the file changes; the fault server's port; which app this is.
internal static class Faults
{
    private static readonly string? Source = Environment.GetEnvironmentVariable("LAZYRUNNER_FAULTS");
    public static readonly string App = Environment.GetEnvironmentVariable("LAZYRUNNER_APP") ?? "";
    private static readonly object Gate = new object();
    private static DateTime read;
    private static List<JsonElement> list = new List<JsonElement>();
    public static int Port;

    public static List<JsonElement> Current()
    {
        lock (Gate)
        {
            Load();
            return list;
        }
    }

    public static string Text(JsonElement fault, string name) =>
        fault.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.String ? value.GetString() ?? "" : "";

    public static int Number(JsonElement fault, string name) =>
        fault.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.Number ? value.GetInt32() : 0;

    public static bool Rolled(JsonElement fault) => Random.Shared.Next(100) < Number(fault, "share");

    /// A delay's wait: its ms, or somewhere up to its ms_max (a slow network).
    public static int Wait(JsonElement fault)
    {
        var least = Number(fault, "ms");
        var most = Number(fault, "ms_max");
        return most > least ? Random.Shared.Next(least, most + 1) : least;
    }

    public static bool Local(string host) =>
        host == "localhost" || host == "127.0.0.1" || host == "::1" || host == "[::1]" || PortMap.Slotted(host);

    public static string Answering(JsonElement fault) =>
        $"http://127.0.0.1:{Port}/__lazyrunner_fault/{fault.GetProperty("id").GetInt64()}";

    private static void Load()
    {
        if (Source == null || !System.IO.File.Exists(Source))
        {
            list = new List<JsonElement>();
            return;
        }
        var when = System.IO.File.GetLastWriteTimeUtc(Source);
        if (when == read)
        {
            return;
        }
        try
        {
            using var document = JsonDocument.Parse(System.IO.File.ReadAllText(Source));
            Port = document.RootElement.GetProperty("port").GetInt32();
            var loaded = new List<JsonElement>();
            foreach (var fault in document.RootElement.GetProperty("faults").EnumerateArray())
            {
                loaded.Add(fault.Clone());
            }
            list = loaded;
            read = when;
        }
        catch
        {
        }
    }
}

/// LAZYRUNNER_PORT_MAP, a worktree's slot (#36): where each app port moved ("localhost:5000=wt1.localhost:5100,...").
/// None in the main checkout.
internal static class PortMap
{
    private const string Loopback = "127.0.0.1";
    private const string MainHost = "localhost";
    private static readonly Dictionary<int, (string Host, int Port)> Moves = Read();

    public static bool Active => Moves.Count > 0;

    /// A slot's host: wt1.localhost.
    public static bool Slotted(string host) =>
        host.EndsWith("." + MainHost, StringComparison.OrdinalIgnoreCase);

    private static bool Plain(string host) =>
        host == MainHost || host == Loopback || host == "::1" || host == "[::1]";

    private static Dictionary<int, (string Host, int Port)> Read()
    {
        var moves = new Dictionary<int, (string Host, int Port)>();
        var text = Environment.GetEnvironmentVariable("LAZYRUNNER_PORT_MAP") ?? "";
        foreach (var pair in text.Split(',', StringSplitOptions.RemoveEmptyEntries))
        {
            var sides = pair.Split('=');
            if (sides.Length == 2 && Split(sides[0], out _, out var from) && Split(sides[1], out var host, out var to))
            {
                moves[from] = (host, to);
            }
        }
        return moves;
    }

    private static bool Split(string hostPort, out string host, out int port)
    {
        var at = hostPort.LastIndexOf(':');
        host = at > 0 ? hostPort.Substring(0, at) : "";
        port = 0;
        return at > 0 && int.TryParse(hostPort.Substring(at + 1), out port);
    }

    /// Where an app's own call goes: another app's port on this machine moved, a slot's host on 127.0.0.1 (.NET
    /// doesn't resolve *.localhost); null when it goes where it was going.
    public static Uri? Outgoing(Uri uri)
    {
        if (!uri.IsAbsoluteUri)
        {
            return null;
        }
        if (Plain(uri.Host) && Moves.TryGetValue(uri.Port, out var to))
        {
            return With(uri, to.Port);
        }
        return Slotted(uri.Host) ? With(uri, uri.Port) : null;
    }

    private static Uri With(Uri uri, int port) => new UriBuilder(uri) { Host = Loopback, Port = port }.Uri;

    /// A page's origin on the slot's host as the main checkout's (what the app's CORS was written for); null when it
    /// isn't one.
    public static string? Back(string origin)
    {
        if (!Uri.TryCreate(origin, UriKind.Absolute, out var uri))
        {
            return null;
        }
        foreach (var move in Moves)
        {
            if (move.Value.Port == uri.Port && string.Equals(move.Value.Host, uri.Host, StringComparison.OrdinalIgnoreCase))
            {
                return $"{uri.Scheme}://{MainHost}:{move.Key}";
            }
        }
        return null;
    }

    /// A whole address (a Referer) with its origin as the main checkout's.
    public static string? BackUrl(string url)
    {
        if (!Uri.TryCreate(url, UriKind.Absolute, out var uri))
        {
            return null;
        }
        var back = Back(uri.GetLeftPart(UriPartial.Authority));
        return back == null ? null : back + uri.PathAndQuery;
    }

    /// The main checkout's origin as the slot's; null when it isn't an app's.
    public static string? Forward(string origin)
    {
        if (!Uri.TryCreate(origin, UriKind.Absolute, out var uri) || !Plain(uri.Host))
        {
            return null;
        }
        return Moves.TryGetValue(uri.Port, out var to) ? $"{uri.Scheme}://{to.Host}:{to.Port}" : null;
    }
}

/// In a slot: every IHttpClientFactory client's calls go through Moved.
internal sealed class MovedCalls : IHttpMessageHandlerBuilderFilter
{
    public Action<HttpMessageHandlerBuilder> Configure(Action<HttpMessageHandlerBuilder> next) => builder =>
    {
        next(builder);
        builder.AdditionalHandlers.Insert(0, new Moved());
    };
}

/// A call to another app's port sent to where it moved.
internal sealed class Moved : DelegatingHandler
{
    protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken token)
    {
        Move(request);
        return base.SendAsync(request, token);
    }

    protected override HttpResponseMessage Send(HttpRequestMessage request, CancellationToken token)
    {
        Move(request);
        return base.Send(request, token);
    }

    private static void Move(HttpRequestMessage request)
    {
        var moved = request.RequestUri == null ? null : PortMap.Outgoing(request.RequestUri);
        if (moved != null)
        {
            request.RequestUri = moved;
        }
    }
}

internal sealed class Listeners : IObserver<DiagnosticListener>
{
    public void OnNext(DiagnosticListener listener)
    {
        if (listener.Name == "HttpHandlerDiagnosticListener")
        {
            listener.Subscribe(new Calls(), name => name == "System.Net.Http.Request");
        }
    }

    public void OnError(Exception error)
    {
    }

    public void OnCompleted()
    {
    }
}

/// The app's own calls.
internal sealed class Calls : IObserver<KeyValuePair<string, object?>>
{
    public void OnNext(KeyValuePair<string, object?> pair)
    {
        var request = pair.Value?.GetType().GetProperty("Request")?.GetValue(pair.Value) as HttpRequestMessage;
        var uri = request?.RequestUri;
        if (request == null || uri == null || !uri.IsAbsoluteUri)
        {
            return;
        }
        var found = Find(uri);
        if (found == null)
        {
            return;
        }
        var fault = found.Value;
        switch (Faults.Text(fault, "kind"))
        {
            case "delay":
                Thread.Sleep(Faults.Wait(fault));
                break;
            case "drop":
                throw new HttpRequestException("lazyrunner dropped this call: a fault on its stack map (K)");
            default:
                request.RequestUri = new Uri(Faults.Answering(fault));
                break;
        }
    }

    public void OnError(Exception error)
    {
    }

    public void OnCompleted()
    {
    }

    private static JsonElement? Find(Uri uri)
    {
        foreach (var fault in Faults.Current())
        {
            if (Faults.Text(fault, "caller") != Faults.App || !Targets(Faults.Text(fault, "target"), uri))
            {
                continue;
            }
            if (!uri.AbsolutePath.StartsWith(Faults.Text(fault, "path"), StringComparison.OrdinalIgnoreCase))
            {
                continue;
            }
            if (Faults.Rolled(fault))
            {
                return fault;
            }
        }
        return null;
    }

    private static bool Targets(string target, Uri uri)
    {
        var at = target.LastIndexOf(':');
        var host = at > 0 ? target.Substring(0, at) : target;
        var wanted = at > 0 ? target.Substring(at + 1) : "";
        var same = string.Equals(host, uri.Host, StringComparison.OrdinalIgnoreCase) || (Faults.Local(host) && Faults.Local(uri.Host));
        return same && (wanted.Length == 0 || wanted == uri.Port.ToString());
    }
}

/// The calls that come to it: a middleware first in its pipeline.
internal sealed class Arrivals : IHostingStartup, IStartupFilter
{
    private const string Faulted = "x-lazyrunner-faulted";
    private static readonly HttpClient Client = new HttpClient();

    public void Configure(IWebHostBuilder builder) =>
        builder.ConfigureServices(services =>
        {
            services.Insert(0, ServiceDescriptor.Transient<IStartupFilter, Arrivals>());
            if (PortMap.Active)
            {
                services.AddSingleton<IHttpMessageHandlerBuilderFilter, MovedCalls>();
            }
        });

    public Action<IApplicationBuilder> Configure(Action<IApplicationBuilder> next) => app =>
    {
        app.Use(Arrive);
        if (PortMap.Active)
        {
            app.Use(Translate);
        }
        next(app);
    };

    /// In a slot: a page on the slot's host calls with its own Origin (and Referer); the app's CORS, written for the
    /// main checkout, sees that one's, and the origin it allows goes back to the page as the page's.
    private static Task Translate(HttpContext context, Func<Task> next)
    {
        var headers = context.Request.Headers;
        var back = PortMap.Back(headers["Origin"].ToString());
        if (back != null)
        {
            headers["Origin"] = back;
            var response = context.Response;
            response.OnStarting(() =>
            {
                var forward = PortMap.Forward(response.Headers["Access-Control-Allow-Origin"].ToString());
                if (forward != null)
                {
                    response.Headers["Access-Control-Allow-Origin"] = forward;
                }
                return Task.CompletedTask;
            });
        }
        var referer = PortMap.BackUrl(headers["Referer"].ToString());
        if (referer != null)
        {
            headers["Referer"] = referer;
        }
        return next();
    }

    private static async Task Arrive(HttpContext context, Func<Task> next)
    {
        var found = Find(context.Request);
        if (found == null)
        {
            await next();
            return;
        }
        var fault = found.Value;
        switch (Faults.Text(fault, "kind"))
        {
            case "delay":
                await Task.Delay(Faults.Wait(fault));
                await next();
                return;
            case "drop":
                context.Abort();
                return;
        }
        using var answer = await Client.GetAsync(Faults.Answering(fault));
        var response = context.Response;
        response.StatusCode = (int)answer.StatusCode;
        response.ContentType = answer.Content.Headers.ContentType?.ToString() ?? "application/json";
        response.Headers["x-lazyrunner-fault"] = fault.GetProperty("id").GetInt64().ToString();
        var origin = context.Request.Headers["Origin"].ToString();
        if (origin.Length > 0)
        {
            response.Headers["Access-Control-Allow-Origin"] = origin;
            response.Headers["Access-Control-Allow-Credentials"] = "true";
            response.Headers["Vary"] = "Origin";
        }
        var body = await answer.Content.ReadAsByteArrayAsync();
        await response.Body.WriteAsync(body, 0, body.Length);
    }

    /// The fault on a call from a browser app: its Origin (or Referer) is that app's port. A preflight passes, and so
    /// does a call a Node app's hook faulted on its way already.
    private static JsonElement? Find(HttpRequest request)
    {
        if (HttpMethods.IsOptions(request.Method) || request.Headers.ContainsKey(Faulted))
        {
            return null;
        }
        var from = PortOf(request.Headers["Origin"].ToString()) ?? PortOf(request.Headers["Referer"].ToString());
        if (from == null)
        {
            return null;
        }
        var path = request.PathBase.Add(request.Path).Value ?? "/";
        foreach (var fault in Faults.Current())
        {
            if (Faults.Text(fault, "to_app") != Faults.App || Faults.Number(fault, "from_port") != from)
            {
                continue;
            }
            if (!path.StartsWith(Faults.Text(fault, "path"), StringComparison.OrdinalIgnoreCase))
            {
                continue;
            }
            if (Faults.Rolled(fault))
            {
                return fault;
            }
        }
        return null;
    }

    private static int? PortOf(string url) =>
        Uri.TryCreate(url, UriKind.Absolute, out var uri) && Faults.Local(uri.Host) ? uri.Port : null;
}
