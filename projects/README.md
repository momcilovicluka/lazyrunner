# Project profiles

A **profile** tells lazyrunner what a project is: the file that marks its repo, the folder whose changes need a rebuild,
and the apps it runs - .NET APIs, npm frontends, Python, Go, Rust and Java services - side by side as columns.
Everything about *how* lazyrunner runs them (building, ports, readiness, logs) is in its code; the profile only says
*what*. One JSON file per project.

This guide is for people and for LLMs alike: "write a lazyrunner profile for this repo" is a task an agent can do with it,
using `lazyrunner profile init` and `lazyrunner profile check` (below).

## Where lazyrunner looks

`lazyrunner` walks up from the current folder. In each folder it checks, in this order:

1. **The repo's own `.lazyrunner.json`** - versioned with the code, so it can differ per branch. It needs no `detect`
   (the file marks the repo). It can be a whole profile, or just changes to a profile lazyrunner knows:

   ```json
   { "schemaVersion": 1, "extends": "shop", "name": "Shop (team)", "apps": [{ "key": "web", "name": "Storefront" }] }
   ```

   With `extends`, each top-level field replaces the base profile's, and `apps` merge by `key`: an app's fields
   replace that app's, a new key adds an app at the end.
2. **Your profiles**, `projects/<id>.json` in lazyrunner's settings folder (`%APPDATA%\lazyrunner` on Windows,
   `~/.config/lazyrunner` on Linux, `~/Library/Application Support/lazyrunner` on macOS): for projects whose repo has
   no profile, without committing anything there. One with the id of a bundled profile replaces it.
3. **The bundled ones**, `projects/<id>.json` next to the lazyrunner binary, matched by their `detect.anyFile`.

The first folder where one of these matches is the repo root. Outside any project, `repoRoot` from
`lazyrunner.config.json` is used.

**Trust.** A repo's `.lazyrunner.json` says what lazyrunner runs, and a clone or a branch can bring one you haven't seen.
The first time, and whenever the file changes, `lazyrunner` lists what it would run and asks before using it; the answer is
kept per file (by its hash) in `%LOCALAPPDATA%\lazyrunner\trusted-profiles.json`. Your own and the bundled profiles need no
trust.

**On a branch change** lazyrunner reads the profile again. If it changed, the log says how (`+ Wiki, ~ Store`) and
lazyrunner keeps running with the one it has; `,` then `p` reopens it with the new one (asking for trust first if it
needs it). The same happens when `lazyrunner start` runs in another project's checkout while lazyrunner is open: it reopens
there.

**Per project:** the settings that depend on the project (`columnWidths`, `apps`, `frontend`, `stopFrontendOnStop`)
live under `projects.<id>` in `lazyrunner.config.json`, and its state (build stamps, logs, timings) under
`%LOCALAPPDATA%\lazyrunner\<id>\`.

## A minimal profile

One ASP.NET API and one Vite frontend:

```json
{
  "schemaVersion": 1,
  "id": "shop",
  "name": "Shop",
  "watch": ["services"],
  "apps": [
    { "key": "api", "name": "API", "type": "dotnet", "project": "services/Api/Api.csproj", "launchProfile": "Api", "swagger": "/swagger" },
    { "key": "web", "name": "Web", "type": "npm", "dir": "web", "variants": [{ "script": "dev", "port": 5173 }] }
  ]
}
```

- `schemaVersion`, `id`, `name`: the format version, a short id (it names the project's settings and state), and the
  name shown in messages.
- `watch`: the folder with the .NET code. A change there means the APIs need a rebuild; nothing changed, and the
  build is skipped.
- The **API** is built with `dotnet build` and run with `dotnet run --no-build --launch-profile Api`. The port comes
  from that launch profile's `applicationUrl` in `services/Api/Properties/launchSettings.json`. lazyrunner probes
  `/swagger/index.html` for the response time, and `w` opens Swagger.
- The **frontend** runs `npm run dev` in `web/` and is up once port 5173 listens.

Saved as `.lazyrunner.json` at the repo root, that's all lazyrunner needs. (Saved in your profiles folder instead, it also
needs `"detect": { "anyFile": ["Shop.sln"] }`: a file only this repo has.)

## Field reference

`profile.schema.json` is the source of these tables; editors that read `$schema` (VS Code does) check a profile and
complete it as you type. Paths are relative to the repo root; `/` and `\` both work.

<!-- reference: made from profile.schema.json (LAZYRUNNER_WRITE_REFERENCE=1 cargo test -p lazyrunner-core reference) - change the schema, not this -->

#### The profile

What a project is for lazyrunner: the file that marks its repo, the folder whose changes need a rebuild, and the apps it runs. Schema version 1 (projects/README.md). In a repo's .lazyrunner.json, detect can be left out, and with extends only the changes are needed.

| Field | Type | Required | What it does |
|---|---|---|---|
| `$schema` | string |  | Lets editors check the file; lazyrunner ignores it. |
| `schemaVersion` | `1` | yes | The profile format version. lazyrunner refuses a version it doesn't know. |
| `extends` | string |  | Only in a repo's .lazyrunner.json: the id of a known profile this file changes. Its top-level fields replace that profile's; apps merge by key. Example: `"shop"`. |
| `id` | string | yes | Short lowercase name. Names the project's settings in lazyrunner.config.json and its state folder. Example: `"shop"`. |
| `name` | string | yes | Shown in messages and notifications. Example: `"Shop"`. |
| `detect` | object |  | How lazyrunner recognises the repo. Required, except in a repo's .lazyrunner.json (that file marks the repo). |
| `detect.anyFile` | array of paths | yes | A file only this project's repo has, relative to its root. lazyrunner looks for it upward from the current folder. One file for now. Example: `["Shop.sln"]`. |
| `watch` | array of paths | yes | The folder whose changes need a rebuild of the .NET apps (unchanged builds are skipped; restart on code change). One folder for now. Example: `["services"]`. |
| `apps` | array | yes | The apps lazyrunner runs, left to right as its columns: .NET apps, npm apps and command apps (the tables below). |
| `tasks` | array of objects |  | Optional. One-off commands run from the palette or by an agent (the task table below). Example: `[{"key":"seed","name":"Seed the database","run":"python seed.py"}]`. |
| `lint` | array of objects |  | Optional. Folders that lint but aren't an app's - an end-to-end test project - beside the npm apps, whose lint lazyrunner finds itself (the lint folder table below). Example: `[{"key":"e2e","dir":"tests/e2e"}]`. |
| `presets` | object |  | Optional. This profile's own presets, by name: a command app's "preset" finds them before yours and lazyrunner's (the preset table below). Example: `{"fastapi":{"run":"uvicorn main:app --port {port}","install":"uv sync"}}`. |
| `layers` | object |  | Optional. Rules for the code map (K, then Tab): each key a project's name, in any language (* for anything, e.g. *.Api), and the projects it must not reference - a link that does is marked as a rule break. Nx's module boundaries (.eslintrc.json's depConstraints) are read as well. Example: `{"Orders.Core":{"mustNotReference":["Orders.Api"]}}`. |
| `databaseSources` | array of objects |  | Optional. The other environments a copy of the database is pulled from (p on the database screen, the database source table below): one database each, or a whole server whose databases are listed and picked - never a password: one is asked for once and kept in the OS's credential store, one per server and login. The same list under the project in lazyrunner.config.json is this machine's only, and wins by name. The database screen's Sources section adds and edits them (a), changing only this key. Example: `[{"name":"qa-shop","server":"qa-sql.example.com,1433","database":"Shop","auth":"sql","user":"reader"},{"name":"qa","server":"qa-sql.example.com,1433","auth":"sql","user":"reader"},{"name":"staging","connectionStringEnv":"SHOP_STAGING_DB"}]`. |
| `afterPull` | array of paths |  | Optional. .sql files from the repo root run in order on a pulled copy, stopping at the first error: point integration URLs at local, reset test logins, mask personal data. GO lines split a file into batches. Example: `["scripts/local-urls.sql","scripts/test-logins.sql"]`. |
| `keepPulled` | integer |  | Optional. How many pulled copies of a source are kept: after a pull, lazyrunner offers to drop the older ones (never the one in use). The keepPulled setting overrides it on this machine. Example: `2`. |
| `migrateAfterPull` | boolean |  | Optional. A pull applies the pending EF Core migrations to its copy before switching to it, as the migrations screen does (false without it). The migrateAfterPull setting overrides it on this machine. Example: `true`. |
| `worktreeFiles` | array of strings |  | Optional. The files git ignores that a new worktree (Alt+w, then n) gets a copy of from the checkout it's made from: globs from the repo root (** any folders, * and ? within a name; one without a / names a file in any folder, as in .gitignore). Only ignored files are copied, never from node_modules, bin or obj. Without it: .env*, **/appsettings.*.local.json and **/environment*.local.ts; [] copies none. Example: `[".env*","**/appsettings.*.local.json","**/environment*.local.ts"]`. |
| `worktreeEnv` | object |  | Optional. Environment variables the apps get only in a linked worktree, never in the main checkout: by an app's key, or * for every app (an app's own win over *'s). {slot} in a value is the worktree's slot number, {worktree} its folder's name. They come after the slot's moved ports and before the start sheet's overrides (x then e), which still win - e.g. to keep a second copy of the stack from running the background jobs. Example: `{"*":{"Jobs__Enabled":"false"},"api":{"Cache__Prefix":"{worktree}"}}`. |
| `compareIgnore` | array of strings |  | Optional. What comparing a request with another worktree (C on it in H) leaves out of the count: JSON paths into the answer's body, each with all that's in it. [*] or .* is every item or key, .. any depth. Moments at most 5 minutes apart, ids made for the answer, ETags and the apps' own addresses are left out without it. Example: `["$.items[*].updatedAt","$..version"]`. |
| `logs` | string |  | Optional. lazyrunner receives the apps' structured logs. As a Seq on localhost would: each .NET app whose projects reference Serilog.Sinks.Seq starts with Seq__ServerUrl pointing at a free local port of lazyrunner's (never 5341) and Seq__ApiKey set, and its events show in its column as its console would print them, its requests (H) read from them. An app whose own args or env set a Seq key ("--Seq:ApiKey=") keeps that choice. And over OpenTelemetry, in any language: each app whose own packages have an OTLP exporter that speaks HTTP starts with OTEL_EXPORTER_OTLP_LOGS_ENDPOINT pointing there, its logs alone, unless its env already says where they go. Nothing is written to the app's settings or user secrets. Off without it: the apps start exactly as they do now. Example: `"lazyrunner"`. |
| `services` | array of strings |  | Optional. Dev services run in containers beside the apps, as one compose app after them (its key is devservices, for an app's dependsOn): seq, azurite, aspire (the Aspire dashboard), sqlserver, redis, postgres. A name with a port (redis:6380) has the apps connect to it there, its other ports moved by as much. Their ports are open to this computer only, and their data stays when they stop. Naming seq or sqlserver accepts its licence terms. The compose file is lazyrunner's, in its state folder; nothing is written to the repo. seq:installed is no container but the Seq installed on this computer (Windows), an app of its own after them (its key is seq): its Windows service is started with the apps when it isn't running, and stopped only when lazyrunner started it. From lazyrunner 1.206.0; seq:installed is newer, and an older one says it isn't a port. Example: `["seq","azurite","redis:6380"]`. |

#### A .NET app ("type": "dotnet")

An ASP.NET (or any dotnet run) project. lazyrunner builds it with dotnet build, one build at a time and skipped when nothing in watch changed, then runs it with dotnet run --no-build --launch-profile.

| Field | Type | Required | What it does |
|---|---|---|---|
| `key` | app key | yes | Short name, unique in the profile. Used in settings (columnWidths, apps.<key>) and by servedBy. Example: `"orders"`. |
| `name` | string | yes | The column's title. Example: `"Orders"`. |
| `icon` | character |  | One character before the app's name in its title bar. Default: `■`. Example: `"◆"`. |
| `nerdIcon` | character |  | Optional. Its icon in the title bar when Nerd Font icons are on (nerdIcons): one Nerd Font character. Without it .NET's, or the framework's in package.json (Angular, React, Vue) else Node.js's, as a JSON escape (\uf0ac, a globe) or the character itself. |
| `type` | `"dotnet"` | yes | The app type: what lazyrunner does with the app follows from it. |
| `enabled` | boolean |  | Optional. false: the team leaves it out - it doesn't run unless a machine turns it on (apps.<key>.enabled in its settings, which wins over this either way). Default: `True`. |
| `project` | path | yes | The .csproj to build and run. Example: `"services/Orders/Orders.csproj"`. |
| `launchProfile` | string | yes | A profile in the project's Properties/launchSettings.json. Its applicationUrl gives the port. Example: `"Orders"`. |
| `swagger` | string |  | Optional. The Swagger UI path: lazyrunner probes <swagger>/index.html for the response time, and w opens it. Without it lazyrunner probes /. Example: `"/swagger"`. |
| `args` | array of strings |  | Optional. What dotnet run passes the app besides lazyrunner's own, after --: configuration for local runs, say. An app that logs through Serilog to Seq only prints nothing for the requests view (H); an empty Seq key (--Seq:ApiKey=) brings its console log back, when its code reads it that way. Example: `["--Seq:ApiKey="]`. |
| `env` | object |  | Optional. Environment variables the app gets on top of lazyrunner's own (x then e shows them). Example: `{"ASPNETCORE_ENVIRONMENT":"Development"}`. |
| `tests` | array of strings |  | Optional. Test suites that belong to this app in the tests view (T), whatever lazyrunner works out: .NET test projects by path from the repo root or by name, Nx projects by name. Without it a .NET test project belongs to the app whose project it references, an npm or Nx suite to the npm app whose folder it runs in. Example: `["tests/Orders.Tests/Orders.Tests.csproj"]`. |
| `dependsOn` | array of app keys |  | Optional. The apps it calls, by key: the stack map (K) draws these edges dashed until a call is seen (a .NET app's own calls are seen in its log without this). Example: `["billing"]`. |
| `waitFor` | array of app keys |  | Optional. The apps that are up before it starts, by key: it waits while they start, and doesn't start when one fails (u starts it anyway). From lazyrunner 1.207.0. Example: `["infra"]`. |
| `restart` |  |  | Optional. onCrash: when it crashes (exits by itself, not with 0) lazyrunner starts it again after a wait that doubles each time - 1 s, 2 s, 4 s, at most 30 s, starting over once it has stayed up a minute - and holds it after 3 crashes within 2 minutes (u starts it again). A stop you asked for, a restart or a branch change never counts. never (the default): it stays down. Default: `never`. Example: `"onCrash"`. |
| `logFile` | path |  | Optional. The file its log goes to, from the repo root. When it runs outside lazyrunner (debugged in Visual Studio, started in a terminal) and a adopts it, its column tails this file - lazyrunner can't read the console of a process it didn't start. Example: `"src/Orders/logs/orders.log"`. |
| `lint` | object |  | Optional. How it lints (I, run_lint), when lazyrunner shouldn't work it out: false leaves it out. An npm app lints by itself when it's an Nx workspace or uses ESLint, a .NET app with an .editorconfig, by dotnet format on its solution - unless every one of its .NET apps is false; a command app only with a run here. |
| `lint.run` | text or list |  | Optional. The command that lints it, in its folder, instead of what lazyrunner found. One that asks for ESLint's JSON (--format json) is told where to write it (--output-file) and gives findings; any other only whether it passed. Example: `"npm run lint -- --format json"`. |
| `lint.env` | object |  | Optional. Variables its lint gets on top of lazyrunner's own, with a run or without. Example: `{"NODE_OPTIONS":"--max-old-space-size=8192"}`. |
| `migrations` | object |  | Optional. Where its EF Core migrations are, for the migrations view (M), when lazyrunner shouldn't find them itself (the model snapshots in the app's project and the projects it builds). dotnet ef runs with this app's project as the startup project (its Development settings, the database picked with d) and its last build. |
| `migrations.project` | path |  | The project with the migrations, when it isn't the app's own. Example: `"src/Shop.Data/Shop.Data.csproj"`. |
| `migrations.contexts` | array of strings |  | Its DbContexts. Without them, those of the model snapshots in project, else what dotnet ef dbcontext list finds. Example: `["ShopDbContext"]`. |
| `health` | object |  | Optional, on a .NET, npm, Python, Go, Rust, Java or command app. What the Stack screen's Health tab (K) holds the app to, and what its response-time probe asks for. A reading over its target for a minute is an alert - the log says so, the app's title flashes and a notification goes out - until it recovers; a on the Health tab acknowledges it. Without it: p95 1000 ms, 5% 5xx, 2048 MB, 90% CPU; for a .NET app's runtime, read over its diagnostics channel: starvation above a 0 thread pool queue, 20% time in GC, 20% heap growth, 10 exceptions a second. |
| `health.p95Ms` | number |  | Optional. The p95 latency over the last minute, in milliseconds (a .NET app, or one with requests). Default 1000. Example: `500`. |
| `health.errorRate` | number |  | Optional. The share of 5xx answers over the last minute, judged from 10 requests on (a .NET app, or one with requests). Default 0.05. Example: `0.02`. |
| `health.memoryMb` | number |  | Optional. Memory of the app's whole process tree, in MB. Default 2048. Example: `1500`. |
| `health.cpuPercent` | number |  | Optional. CPU of the app's whole process tree, as a percent of the machine. Default 90. Example: `80`. |
| `health.threadPoolQueue` | number |  | Optional. A .NET app's thread pool starves when its queue stays above this and rises for 5 s while its thread count climbs about one a second. Default 0. Example: `10`. |
| `health.gcPercent` | number |  | Optional. A .NET app's % time in garbage collection, an alert after 30 s over it. Default 20. Example: `15`. |
| `health.heapGrowthPercent` | number |  | Optional. How much a .NET app's GC heap may grow over 10 minutes without dropping back to its earlier low before it's a leak suspect, in percent. Default 20. Example: `30`. |
| `health.exceptionsPerSecond` | number |  | Optional. A .NET app's exceptions a second, an alert after 10 s over it. Default 10. Example: `5`. |
| `health.path` | string |  | Optional. The app's own health endpoint: the response-time probe asks for it instead of the Swagger page (or /). Example: `"/healthz"`. |
| `health.expectedStatus` | integer |  | Optional. The status the probe expects; any other counts as not responding. Without it any answer counts. Example: `200`. |

#### An npm app ("type": "npm")

A folder with package.json, run with npm run <script>. It needs no build from lazyrunner; i runs npm ci for it.

| Field | Type | Required | What it does |
|---|---|---|---|
| `key` | app key | yes | Short name, unique in the profile. Example: `"shop"`. |
| `name` | string | yes | The column's title. Example: `"Shop"`. |
| `icon` | character |  | One character before the app's name in its title bar. Default: `■`. Example: `"◆"`. |
| `nerdIcon` | character |  | Optional. Its icon in the title bar when Nerd Font icons are on (nerdIcons): one Nerd Font character. Without it .NET's, or the framework's in package.json (Angular, React, Vue) else Node.js's, as a JSON escape (\uf0ac, a globe) or the character itself. |
| `type` | `"npm"` | yes | The app type: what lazyrunner does with the app follows from it. |
| `enabled` | boolean |  | Optional. false: the team leaves it out - it doesn't run unless a machine turns it on (apps.<key>.enabled in its settings, which wins over this either way). Default: `True`. |
| `dir` | path | yes | The folder with package.json. Example: `"web/shop"`. |
| `variants` | array of objects | yes | How it runs, chosen again on every start: the first variant whose when.packageScript package.json has. One without when always applies, so only the last can leave it out. Example: `[{"script":"dev","port":5173}]`. |
| `env` | object |  | Optional. Environment variables the app gets on top of lazyrunner's own (x then e shows them). Example: `{"VITE_API_URL":"http://localhost:5001"}`. |
| `tests` | array of strings |  | Optional. Test suites that belong to this app in the tests view (T), whatever lazyrunner works out: .NET test projects by path from the repo root or by name, Nx projects by name. Without it a .NET test project belongs to the app whose project it references, an npm or Nx suite to the npm app whose folder it runs in. Example: `["admin","shared-ui"]`. |
| `lint` | object |  | Optional. How it lints (I, run_lint), when lazyrunner shouldn't work it out: false leaves it out. An npm app lints by itself when it's an Nx workspace or uses ESLint, a .NET app with an .editorconfig, by dotnet format on its solution - unless every one of its .NET apps is false; a command app only with a run here. |
| `lint.run` | text or list |  | Optional. The command that lints it, in its folder, instead of what lazyrunner found. One that asks for ESLint's JSON (--format json) is told where to write it (--output-file) and gives findings; any other only whether it passed. Example: `"npm run lint -- --format json"`. |
| `lint.env` | object |  | Optional. Variables its lint gets on top of lazyrunner's own, with a run or without. Example: `{"NODE_OPTIONS":"--max-old-space-size=8192"}`. |
| `dependsOn` | array of app keys |  | Optional. The apps it calls, by key: the stack map (K) draws these edges dashed until a call is seen (a .NET app's own calls are seen in its log without this). Example: `["orders"]`. |
| `waitFor` | array of app keys |  | Optional. The apps that are up before it starts, by key: it waits while they start, and doesn't start when one fails (u starts it anyway). From lazyrunner 1.207.0. Example: `["infra"]`. |
| `restart` |  |  | Optional. onCrash: when it crashes (exits by itself, not with 0) lazyrunner starts it again after a wait that doubles each time - 1 s, 2 s, 4 s, at most 30 s, starting over once it has stayed up a minute - and holds it after 3 crashes within 2 minutes (u starts it again). A stop you asked for, a restart or a branch change never counts. never (the default): it stays down. Default: `never`. Example: `"onCrash"`. |
| `logFile` | path |  | Optional. The file its log goes to, from the repo root. When it runs outside lazyrunner (debugged in Visual Studio, started in a terminal) and a adopts it, its column tails this file - lazyrunner can't read the console of a process it didn't start. Example: `"src/Orders/logs/orders.log"`. |
| `health` | object |  | Optional, on a .NET, npm, Python, Go, Rust, Java or command app. What the Stack screen's Health tab (K) holds the app to, and what its response-time probe asks for. A reading over its target for a minute is an alert - the log says so, the app's title flashes and a notification goes out - until it recovers; a on the Health tab acknowledges it. Without it: p95 1000 ms, 5% 5xx, 2048 MB, 90% CPU; for a .NET app's runtime, read over its diagnostics channel: starvation above a 0 thread pool queue, 20% time in GC, 20% heap growth, 10 exceptions a second. |
| `health.p95Ms` | number |  | Optional. The p95 latency over the last minute, in milliseconds (a .NET app, or one with requests). Default 1000. Example: `500`. |
| `health.errorRate` | number |  | Optional. The share of 5xx answers over the last minute, judged from 10 requests on (a .NET app, or one with requests). Default 0.05. Example: `0.02`. |
| `health.memoryMb` | number |  | Optional. Memory of the app's whole process tree, in MB. Default 2048. Example: `1500`. |
| `health.cpuPercent` | number |  | Optional. CPU of the app's whole process tree, as a percent of the machine. Default 90. Example: `80`. |
| `health.threadPoolQueue` | number |  | Optional. A .NET app's thread pool starves when its queue stays above this and rises for 5 s while its thread count climbs about one a second. Default 0. Example: `10`. |
| `health.gcPercent` | number |  | Optional. A .NET app's % time in garbage collection, an alert after 30 s over it. Default 20. Example: `15`. |
| `health.heapGrowthPercent` | number |  | Optional. How much a .NET app's GC heap may grow over 10 minutes without dropping back to its earlier low before it's a leak suspect, in percent. Default 20. Example: `30`. |
| `health.exceptionsPerSecond` | number |  | Optional. A .NET app's exceptions a second, an alert after 10 s over it. Default 10. Example: `5`. |
| `health.path` | string |  | Optional. The app's own health endpoint: the response-time probe asks for it instead of the Swagger page (or /). Example: `"/healthz"`. |
| `health.expectedStatus` | integer |  | Optional. The status the probe expects; any other counts as not responding. Without it any answer counts. Example: `200`. |

#### A dev-server variant

The script starts a server on a port (vite, ng serve, next dev …). The app is up once the port listens.

| Field | Type | Required | What it does |
|---|---|---|---|
| `label` | string |  | Shown in the column next to the script. Default: `dev server`. Example: `"mock API"`. |
| `when` | object |  | When the variant applies; without it, always. |
| `when.packageScript` | string | yes | The variant applies on a checkout whose package.json has this script (so it can differ per branch). Example: `"dev:mock"`. |
| `script` | string | yes | The npm script to run. Example: `"dev"`. |
| `port` | integer | yes | The dev server's port, unless the script itself says --port <n>. Example: `5173`. |

#### A watch-build variant

The script builds and keeps watching, and a .NET app serves the output. The app is up once ready.file is written.

| Field | Type | Required | What it does |
|---|---|---|---|
| `label` | string |  | Shown in the column next to the script. Default: `watch build`. Example: `"served by Orders"`. |
| `when` | object |  | When the variant applies; without it, always. |
| `when.packageScript` | string | yes | The variant applies on a checkout whose package.json has this script (so it can differ per branch). Example: `"dev:mock"`. |
| `script` | string | yes | The npm script to run. Example: `"watch"`. |
| `servedBy` | app key | yes | The key of the .NET app that serves the build: w opens the app on its port. Example: `"orders"`. |
| `ready` | object | yes | When the build is done. |
| `ready.file` | path | yes | A file the build writes, relative to dir: the app is ready once it is newer than the start. Example: `"dist/index.html"`. |

#### A Python, Go, Rust or Java app ("type": "python", "go", "rust", "java")

A service in one of these languages: a command app (below) with its language's preset. Each field it leaves out - its run, build, install, when it's up, what counts as its code, what its errors and stack frames look like - comes from what's in its folder; anything set here wins. The same as "type": "command" with "preset": "python".

| Field | Type | Required | What it does |
|---|---|---|---|
| `key` | app key | yes | Short name, unique in the profile. Example: `"pricing"`. |
| `name` | string | yes | The column's title. Example: `"Pricing"`. |
| `icon` | character |  | One character before the app's name in its title bar. Default: `■`. Example: `"◆"`. |
| `nerdIcon` | character |  | Optional. Its icon in the title bar when Nerd Font icons are on (nerdIcons): one Nerd Font character. Without it .NET's, or the framework's in package.json (Angular, React, Vue) else Node.js's, as a JSON escape (\uf0ac, a globe) or the character itself. |
| `type` | string | yes | Its language: python (its install by uv.lock, requirements.txt or pyproject.toml, its .venv on PATH), go (go mod download, go build), rust (cargo build) or java (Maven or Gradle, by its wrapper when it has one). |
| `enabled` | boolean |  | Optional. false: the team leaves it out - it doesn't run unless a machine turns it on (apps.<key>.enabled in its settings, which wins over this either way). Default: `True`. |
| `run` | text or list |  | The long-running command; required unless its folder says it: a manage.py, main.py or app.py, a main.go, a src/main.rs, or Spring Boot or Quarkus in its pom.xml or build.gradle. Example: `"uvicorn main:app --port {port}"`. |
| `path` | array of strings |  | Optional. Folders from cwd (or from your home folder, starting ~/) put first on PATH when they exist, and where its programs are looked for first (a .venv's Scripts, ~/.cargo/bin). Example: `[".venv/Scripts",".venv/bin"]`. |
| `tools` | array of strings |  | Optional. Programs the startup checklist shows with their versions. Example: `["python","uv"]`. |
| `cwd` | path |  | Optional. Where it runs, from the repo root (the root without it). Example: `"services/pricing"`. |
| `port` | integer |  | Optional. Its port: {port} in run, build, install and env is replaced with it, and the ports view (P) and port conflicts see it. Without ready it is up once the port listens. Example: `8000`. |
| `build` | text or list |  | Optional. Runs before it starts and on b, one build at a time; skipped when nothing in cwd changed since its last good build (as git sees the folder). Example: `"cargo build"`. |
| `install` | text or list |  | Optional. Installs its packages, as npm ci does an npm app's: i runs it. Example: `"uv sync"`. |
| `setup` |  |  | Optional. Runs before i's install while none of its own path folders is there - it makes them ([] for none). Example: `"python -m venv .venv"`. |
| `installFrom` | array of strings |  | Optional. The files its install installs from, from cwd: when they change since lazyrunner's last install, the startup checklist and the panel say it's due. Example: `["uv.lock","pyproject.toml"]`. |
| `ready` | object |  | Optional. When it counts as up: one of port, line or http. Without it, once its port listens - or once it has started, when it has no port. |
| `ready.port` | integer |  | Up once this port listens. Example: `8000`. |
| `ready.line` | string |  | Up once a line of its output matches this regular expression. Example: `"Uvicorn running on"`. |
| `ready.orPort` | boolean |  | With line: up once the line shows or its port listens, whichever comes first. |
| `ready.http` | string |  | Up once this path on its port answers with a 2xx (it needs port). Example: `"/health"`. |
| `watch` | array of strings |  | Optional. Globs of its code, from cwd (** any folders, * and ? within a name): with restart on code change, saving one restarts it - built first when it builds. .git, .venv, venv, node_modules, target, __pycache__, bin, obj, dist and build are never watched. Example: `["**/*.py"]`. |
| `errors` | array of strings |  | Optional. Regular expressions of an error line: shown red and counted as an error (the title flashes). Example: `["^ERROR","Traceback"]`. |
| `warnings` | array of strings |  | Optional. Regular expressions of a warning line: shown yellow and counted as a warning. Example: `["^WARNING"]`. |
| `frames` | string |  | Optional. A regular expression of a stack frame with (?P<file>...) and (?P<line>...) groups, and (?P<col>...) when it says: the file becomes a link that opens the editor at its line. Example: `"File \"(?P<file>[^\"]+)\", line (?P<line>\\d+)"`. |
| `requests` | array of strings |  | Optional. Regular expressions of the line it logs for each request it served: with (?P<method>...), (?P<path>...) and (?P<status>...) groups, and one for how long it took when the line says it - (?P<ms>...), or s, us or ns, named for the unit of a number alone; a unit the line writes (12.3ms, 1.2s) wins. The groups can be in alternatives (a\|b\|c), for fields that come in any order. Those lines go to the requests view (H) and the app's log file instead of its column, unless they're errors or warnings too. [] for none, over its preset's. Example: `["\"(?P<method>[A-Z]+) (?P<path>\\S+) HTTP/[\\d.]+\" (?P<status>\\d{3}) .* (?P<ms>\\d+)$"]`. |
| `calls` | object |  | Optional. How its HTTP clients log the calls it makes, over its preset's (python, go, rust and java have one), for the stack map (K); false leaves the preset's out. |
| `calls.log` | array of strings |  | Optional. Regular expressions, the first that finds a call in a line wins. Groups: where it went, (?P<url>...) - or (?P<host>...) and (?P<port>...) - with (?P<path>...) when the line says it apart; (?P<method>...); how it ended, (?P<status>...) or, with no answer, (?P<error>...); its time, (?P<ms>...), or s, us or ns, as requests has it. A client that logs a call as two lines has a pattern without status and error for its start and one without url for its end; (?P<id>...) in both - the thread, the client's own id - says which belong together. The groups can be in alternatives (a\|b\|c), for a structured log. Example: `["HTTP Request: (?P<method>[A-Z]+) (?P<url>\\S+) \"HTTP/[\\d.]+ (?P<status>\\d{3})"]`. |
| `calls.turnOn` | object |  | Optional. For a library that logs nothing by default, what turns its log on: the start sheet (x, e) shows it until the app's log has a line of these. lazyrunner never sets it itself. Example: `{"httpx":"logging.basicConfig(level=logging.INFO)"}`. |
| `database` | object |  | Optional. What says it uses a database and how its commands are logged, over its preset's (python, go, rust and java have one), for the stack map (K); false leaves the preset's out. |
| `database.drivers` | array of objects |  | Optional. The packages that say so, by name (globs work: ojdbc*), as pyproject.toml, requirements.txt, go.mod, Cargo.toml, pom.xml, build.gradle, build.gradle.kts or gradle/libs.versions.toml in the app's folder names them. One with anyFileContains counts only when one of those files (globs, from the app's folder) has one of its texts. Example: `["psycopg",{"name":"django","anyFileContains":{"**/settings**.py":"django.db.backends.postgresql"}}]`. |
| `database.log` | array of strings |  | Optional. Regular expressions of its SQL log's lines: each line one finds is a command, with its time from a (?P<ms>...), s, us or ns group when there is one. The map then says its commands a minute. Example: `["^Hibernate: "]`. |
| `database.turnOn` | object |  | Optional. For a library that logs nothing by default, what turns its log on: the start sheet (x, e) shows it until the app's log has a line of these. lazyrunner never sets it itself. Example: `{"sqlalchemy":"create_engine(..., echo=True)"}`. |
| `audit` | object |  | Optional. How the audit view (A) finds its vulnerable and outdated packages and installs a fix, over its preset's (python, go, rust and java have one); false leaves it out of the view, as an app without one is. |
| `audit.vulnerable` | object |  | What lists its vulnerable packages. Example: `{"run":"cargo audit --json","format":"cargo-audit","tool":"cargo-audit","get":"cargo install cargo-audit"}`. |
| `audit.outdated` | object |  | What lists its outdated packages. Example: `{"run":"go list -mod=readonly -m -u -json all","format":"go-list"}`. |
| `audit.fix` | array of text or lists |  | The commands that install a fix, one after another (i in the view, after a yes): {package} is the package's name, {version} the version that fixes it, {current} the one it has. One with none of these runs once, after the others. Without fix the view only shows what was found. Example: `["go get {package}@{version}","go mod tidy"]`. |
| `audit.change` | string |  | Optional. What to change by hand for a fix, where no command can: the view shows it with {package} and {version} filled in. Example: `"set {package} to {version} in pom.xml"`. |
| `migrations` | object |  | Optional. What its database migrations are made with, for the migrations view (M), over its preset's (python's finds Alembic's alembic.ini and Django's manage.py); false leaves it out of the view, as an app without one is. |
| `migrations.tool` |  | yes | What makes them, so what the command is asked and how its answers are read. Example: `"alembic"`. |
| `migrations.command` | text or list | yes | What runs the tool, in the app's folder with its env, its path folders first on PATH; lazyrunner adds the tool's own words (current, upgrade heads; showmigrations, migrate). Example: `"alembic -c db/alembic.ini"`. |
| `env` | object |  | Optional. Environment variables the app gets on top of lazyrunner's own (x then e shows them); {port} in a value is its port, {cwd} its folder, {host} the host its browser pages are on. Example: `{"APP_ENV":"dev"}`. |
| `tests` | object |  | Its tests as a suite in the Tests view (T): what runs them, what their results are written in, how some of them are asked for, and what tells that it has any. The python, go, rust and java presets have one; an app's own fields win over its preset's one by one, and false leaves its tests out. Example: `{"run":"python -m pytest --junitxml={results}","format":"junit","picked":"{tests}"}`. |
| `tests.run` | text or list |  | What runs all of its tests, in its folder; required unless its preset has it. {results} is the file lazyrunner reads the results from; {cwd} and {port} are the app's. Example: `"python -m pytest --junitxml={results}"`. |
| `tests.format` | string |  | What the results are written in; required unless its preset has it. junit: a JUnit XML file, or a folder of them. go-json: go test -json, read from what it prints. libtest: cargo test, read from what it prints. surefire: Maven's JUnit XML files, one for each class of each module. gradle: Gradle's. Example: `"junit"`. |
| `tests.picked` | text or list |  | Optional. What run gets after it for some of the tests (one, a class, the failed ones); {tests} is those tests as the format names them: pytest's file.py::test for junit, the pattern of -run for go-json, --exact and their names for libtest, Class#method for surefire (after -Dtest=), --tests Class.method for gradle. Without it every run is of the whole suite. Example: `"-- {tests}"`. |
| `tests.detect` | object |  | Optional. What tells that the app has tests: one of these files is there, or one of those says one of its texts. Without it, or empty, it has. |
| `tests.results` | path or list |  | Optional, for junit, surefire and gradle. Where the tool writes its results when it chooses the place itself, from the app's folder: the file, or the folder with a file for each part, or several of them. **/ at the start is every module's folder, * any part of a name. Only what this run wrote is read. Example: `"target/nextest/default/junit.xml"`. |
| `tests.env` | object |  | Optional. Variables for the tests on top of lazyrunner's own. The app's env isn't theirs: it can name a database they shouldn't touch. Example: `{"APP_ENV":"test"}`. |
| `lint` | object |  | Optional. How it lints (I, run_lint), when lazyrunner shouldn't work it out: false leaves it out. An npm app lints by itself when it's an Nx workspace or uses ESLint, a .NET app with an .editorconfig, by dotnet format on its solution - unless every one of its .NET apps is false; a command app only with a run here. |
| `lint.run` | text or list |  | Optional. The command that lints it, in its folder, instead of what lazyrunner found. One that asks for ESLint's JSON (--format json) is told where to write it (--output-file) and gives findings; any other only whether it passed. Example: `"npm run lint -- --format json"`. |
| `lint.env` | object |  | Optional. Variables its lint gets on top of lazyrunner's own, with a run or without. Example: `{"NODE_OPTIONS":"--max-old-space-size=8192"}`. |
| `dependsOn` | array of app keys |  | Optional. The apps it calls, by key: the stack map (K) draws these edges dashed. Example: `["orders"]`. |
| `waitFor` | array of app keys |  | Optional. The apps that are up before it starts, by key: it waits while they start, and doesn't start when one fails (u starts it anyway). From lazyrunner 1.207.0. Example: `["infra"]`. |
| `restart` |  |  | Optional. onCrash: when it crashes (exits by itself, not with 0) lazyrunner starts it again after a wait that doubles each time - 1 s, 2 s, 4 s, at most 30 s, starting over once it has stayed up a minute - and holds it after 3 crashes within 2 minutes (u starts it again). A stop you asked for, a restart or a branch change never counts. never (the default): it stays down. Default: `never`. Example: `"onCrash"`. |
| `logFile` | path |  | Optional. The file its log goes to, from the repo root. When it runs outside lazyrunner (debugged in Visual Studio, started in a terminal) and a adopts it, its column tails this file - lazyrunner can't read the console of a process it didn't start. Example: `"src/Orders/logs/orders.log"`. |
| `health` | object |  | Optional, on a .NET, npm, Python, Go, Rust, Java or command app. What the Stack screen's Health tab (K) holds the app to, and what its response-time probe asks for. A reading over its target for a minute is an alert - the log says so, the app's title flashes and a notification goes out - until it recovers; a on the Health tab acknowledges it. Without it: p95 1000 ms, 5% 5xx, 2048 MB, 90% CPU; for a .NET app's runtime, read over its diagnostics channel: starvation above a 0 thread pool queue, 20% time in GC, 20% heap growth, 10 exceptions a second. |
| `health.p95Ms` | number |  | Optional. The p95 latency over the last minute, in milliseconds (a .NET app, or one with requests). Default 1000. Example: `500`. |
| `health.errorRate` | number |  | Optional. The share of 5xx answers over the last minute, judged from 10 requests on (a .NET app, or one with requests). Default 0.05. Example: `0.02`. |
| `health.memoryMb` | number |  | Optional. Memory of the app's whole process tree, in MB. Default 2048. Example: `1500`. |
| `health.cpuPercent` | number |  | Optional. CPU of the app's whole process tree, as a percent of the machine. Default 90. Example: `80`. |
| `health.threadPoolQueue` | number |  | Optional. A .NET app's thread pool starves when its queue stays above this and rises for 5 s while its thread count climbs about one a second. Default 0. Example: `10`. |
| `health.gcPercent` | number |  | Optional. A .NET app's % time in garbage collection, an alert after 30 s over it. Default 20. Example: `15`. |
| `health.heapGrowthPercent` | number |  | Optional. How much a .NET app's GC heap may grow over 10 minutes without dropping back to its earlier low before it's a leak suspect, in percent. Default 20. Example: `30`. |
| `health.exceptionsPerSecond` | number |  | Optional. A .NET app's exceptions a second, an alert after 10 s over it. Default 10. Example: `5`. |
| `health.path` | string |  | Optional. The app's own health endpoint: the response-time probe asks for it instead of the Swagger page (or /). Example: `"/healthz"`. |
| `health.expectedStatus` | integer |  | Optional. The status the probe expects; any other counts as not responding. Without it any answer counts. Example: `200`. |

#### A command app ("type": "command")

Any long-running command - a Python, Go or Rust service, a queue emulator, a script - with what .NET and npm apps get, each optional: a build before it starts, an install (i), when it counts as up, what counts as its code (restart on code change), and what its errors and stack frames look like. Stopping takes its whole process tree down.

| Field | Type | Required | What it does |
|---|---|---|---|
| `key` | app key | yes | Short name, unique in the profile. Example: `"pricing"`. |
| `name` | string | yes | The column's title. Example: `"Pricing"`. |
| `icon` | character |  | One character before the app's name in its title bar. Default: `■`. Example: `"◆"`. |
| `nerdIcon` | character |  | Optional. Its icon in the title bar when Nerd Font icons are on (nerdIcons): one Nerd Font character. Without it .NET's, or the framework's in package.json (Angular, React, Vue) else Node.js's, as a JSON escape (\uf0ac, a globe) or the character itself. |
| `type` | `"command"` | yes | The app type: what lazyrunner does with the app follows from it. |
| `enabled` | boolean |  | Optional. false: the team leaves it out - it doesn't run unless a machine turns it on (apps.<key>.enabled in its settings, which wins over this either way). Default: `True`. |
| `run` | text or list |  | The long-running command; required unless its preset knows it for this folder. Example: `"uvicorn main:app --port {port}"`. |
| `preset` | string |  | Optional. A preset that fills in each field this app leaves out - by what's in its folder: python (its install by uv.lock or requirements.txt, its .venv on PATH, its errors and stack frames, *.py as its code), go (go mod download, go build, go run . by a main.go), rust (cargo build, cargo run by a src/main.rs) or java (Maven or Gradle, Spring Boot or Quarkus). With one of these, "type": "python" says the same. Example: `"python"`. |
| `path` | array of strings |  | Optional. Folders from cwd (or from your home folder, starting ~/) put first on PATH when they exist, and where its programs are looked for first (a .venv's Scripts, ~/.cargo/bin). Example: `[".venv/Scripts",".venv/bin"]`. |
| `tools` | array of strings |  | Optional. Programs the startup checklist shows with their versions. Example: `["python","uv"]`. |
| `cwd` | path |  | Optional. Where it runs, from the repo root (the root without it). Example: `"services/pricing"`. |
| `port` | integer |  | Optional. Its port: {port} in run, build, install and env is replaced with it, and the ports view (P) and port conflicts see it. Without ready it is up once the port listens. Example: `8000`. |
| `build` | text or list |  | Optional. Runs before it starts and on b, one build at a time; skipped when nothing in cwd changed since its last good build (as git sees the folder). Example: `"cargo build"`. |
| `install` | text or list |  | Optional. Installs its packages, as npm ci does an npm app's: i runs it. Example: `"uv sync"`. |
| `setup` |  |  | Optional. Runs before i's install while none of its own path folders is there - it makes them ([] for none). Example: `"python -m venv .venv"`. |
| `installFrom` | array of strings |  | Optional. The files its install installs from, from cwd: when they change since lazyrunner's last install, the startup checklist and the panel say it's due. Example: `["uv.lock","pyproject.toml"]`. |
| `ready` | object |  | Optional. When it counts as up: one of port, line or http. Without it, once its port listens - or once it has started, when it has no port. |
| `ready.port` | integer |  | Up once this port listens. Example: `8000`. |
| `ready.line` | string |  | Up once a line of its output matches this regular expression. Example: `"Uvicorn running on"`. |
| `ready.orPort` | boolean |  | With line: up once the line shows or its port listens, whichever comes first. |
| `ready.http` | string |  | Up once this path on its port answers with a 2xx (it needs port). Example: `"/health"`. |
| `watch` | array of strings |  | Optional. Globs of its code, from cwd (** any folders, * and ? within a name): with restart on code change, saving one restarts it - built first when it builds. .git, .venv, venv, node_modules, target, __pycache__, bin, obj, dist and build are never watched. Example: `["**/*.py"]`. |
| `errors` | array of strings |  | Optional. Regular expressions of an error line: shown red and counted as an error (the title flashes). Example: `["^ERROR","Traceback"]`. |
| `warnings` | array of strings |  | Optional. Regular expressions of a warning line: shown yellow and counted as a warning. Example: `["^WARNING"]`. |
| `frames` | string |  | Optional. A regular expression of a stack frame with (?P<file>...) and (?P<line>...) groups, and (?P<col>...) when it says: the file becomes a link that opens the editor at its line. Example: `"File \"(?P<file>[^\"]+)\", line (?P<line>\\d+)"`. |
| `requests` | array of strings |  | Optional. Regular expressions of the line it logs for each request it served: with (?P<method>...), (?P<path>...) and (?P<status>...) groups, and one for how long it took when the line says it - (?P<ms>...), or s, us or ns, named for the unit of a number alone; a unit the line writes (12.3ms, 1.2s) wins. The groups can be in alternatives (a\|b\|c), for fields that come in any order. Those lines go to the requests view (H) and the app's log file instead of its column, unless they're errors or warnings too. [] for none, over its preset's. Example: `["\"(?P<method>[A-Z]+) (?P<path>\\S+) HTTP/[\\d.]+\" (?P<status>\\d{3}) .* (?P<ms>\\d+)$"]`. |
| `calls` | object |  | Optional. How its HTTP clients log the calls it makes, over its preset's (python, go, rust and java have one), for the stack map (K); false leaves the preset's out. |
| `calls.log` | array of strings |  | Optional. Regular expressions, the first that finds a call in a line wins. Groups: where it went, (?P<url>...) - or (?P<host>...) and (?P<port>...) - with (?P<path>...) when the line says it apart; (?P<method>...); how it ended, (?P<status>...) or, with no answer, (?P<error>...); its time, (?P<ms>...), or s, us or ns, as requests has it. A client that logs a call as two lines has a pattern without status and error for its start and one without url for its end; (?P<id>...) in both - the thread, the client's own id - says which belong together. The groups can be in alternatives (a\|b\|c), for a structured log. Example: `["HTTP Request: (?P<method>[A-Z]+) (?P<url>\\S+) \"HTTP/[\\d.]+ (?P<status>\\d{3})"]`. |
| `calls.turnOn` | object |  | Optional. For a library that logs nothing by default, what turns its log on: the start sheet (x, e) shows it until the app's log has a line of these. lazyrunner never sets it itself. Example: `{"httpx":"logging.basicConfig(level=logging.INFO)"}`. |
| `database` | object |  | Optional. What says it uses a database and how its commands are logged, over its preset's (python, go, rust and java have one), for the stack map (K); false leaves the preset's out. |
| `database.drivers` | array of objects |  | Optional. The packages that say so, by name (globs work: ojdbc*), as pyproject.toml, requirements.txt, go.mod, Cargo.toml, pom.xml, build.gradle, build.gradle.kts or gradle/libs.versions.toml in the app's folder names them. One with anyFileContains counts only when one of those files (globs, from the app's folder) has one of its texts. Example: `["psycopg",{"name":"django","anyFileContains":{"**/settings**.py":"django.db.backends.postgresql"}}]`. |
| `database.log` | array of strings |  | Optional. Regular expressions of its SQL log's lines: each line one finds is a command, with its time from a (?P<ms>...), s, us or ns group when there is one. The map then says its commands a minute. Example: `["^Hibernate: "]`. |
| `database.turnOn` | object |  | Optional. For a library that logs nothing by default, what turns its log on: the start sheet (x, e) shows it until the app's log has a line of these. lazyrunner never sets it itself. Example: `{"sqlalchemy":"create_engine(..., echo=True)"}`. |
| `audit` | object |  | Optional. How the audit view (A) finds its vulnerable and outdated packages and installs a fix, over its preset's (python, go, rust and java have one); false leaves it out of the view, as an app without one is. |
| `audit.vulnerable` | object |  | What lists its vulnerable packages. Example: `{"run":"cargo audit --json","format":"cargo-audit","tool":"cargo-audit","get":"cargo install cargo-audit"}`. |
| `audit.outdated` | object |  | What lists its outdated packages. Example: `{"run":"go list -mod=readonly -m -u -json all","format":"go-list"}`. |
| `audit.fix` | array of text or lists |  | The commands that install a fix, one after another (i in the view, after a yes): {package} is the package's name, {version} the version that fixes it, {current} the one it has. One with none of these runs once, after the others. Without fix the view only shows what was found. Example: `["go get {package}@{version}","go mod tidy"]`. |
| `audit.change` | string |  | Optional. What to change by hand for a fix, where no command can: the view shows it with {package} and {version} filled in. Example: `"set {package} to {version} in pom.xml"`. |
| `migrations` | object |  | Optional. What its database migrations are made with, for the migrations view (M), over its preset's (python's finds Alembic's alembic.ini and Django's manage.py); false leaves it out of the view, as an app without one is. |
| `migrations.tool` |  | yes | What makes them, so what the command is asked and how its answers are read. Example: `"alembic"`. |
| `migrations.command` | text or list | yes | What runs the tool, in the app's folder with its env, its path folders first on PATH; lazyrunner adds the tool's own words (current, upgrade heads; showmigrations, migrate). Example: `"alembic -c db/alembic.ini"`. |
| `env` | object |  | Optional. Environment variables the app gets on top of lazyrunner's own (x then e shows them); {port} in a value is its port, {cwd} its folder, {host} the host its browser pages are on. Example: `{"APP_ENV":"dev"}`. |
| `tests` | object |  | Its tests as a suite in the Tests view (T): what runs them, what their results are written in, how some of them are asked for, and what tells that it has any. The python, go, rust and java presets have one; an app's own fields win over its preset's one by one, and false leaves its tests out. Example: `{"run":"python -m pytest --junitxml={results}","format":"junit","picked":"{tests}"}`. |
| `tests.run` | text or list |  | What runs all of its tests, in its folder; required unless its preset has it. {results} is the file lazyrunner reads the results from; {cwd} and {port} are the app's. Example: `"python -m pytest --junitxml={results}"`. |
| `tests.format` | string |  | What the results are written in; required unless its preset has it. junit: a JUnit XML file, or a folder of them. go-json: go test -json, read from what it prints. libtest: cargo test, read from what it prints. surefire: Maven's JUnit XML files, one for each class of each module. gradle: Gradle's. Example: `"junit"`. |
| `tests.picked` | text or list |  | Optional. What run gets after it for some of the tests (one, a class, the failed ones); {tests} is those tests as the format names them: pytest's file.py::test for junit, the pattern of -run for go-json, --exact and their names for libtest, Class#method for surefire (after -Dtest=), --tests Class.method for gradle. Without it every run is of the whole suite. Example: `"-- {tests}"`. |
| `tests.detect` | object |  | Optional. What tells that the app has tests: one of these files is there, or one of those says one of its texts. Without it, or empty, it has. |
| `tests.results` | path or list |  | Optional, for junit, surefire and gradle. Where the tool writes its results when it chooses the place itself, from the app's folder: the file, or the folder with a file for each part, or several of them. **/ at the start is every module's folder, * any part of a name. Only what this run wrote is read. Example: `"target/nextest/default/junit.xml"`. |
| `tests.env` | object |  | Optional. Variables for the tests on top of lazyrunner's own. The app's env isn't theirs: it can name a database they shouldn't touch. Example: `{"APP_ENV":"test"}`. |
| `lint` | object |  | Optional. How it lints (I, run_lint), when lazyrunner shouldn't work it out: false leaves it out. An npm app lints by itself when it's an Nx workspace or uses ESLint, a .NET app with an .editorconfig, by dotnet format on its solution - unless every one of its .NET apps is false; a command app only with a run here. |
| `lint.run` | text or list |  | Optional. The command that lints it, in its folder, instead of what lazyrunner found. One that asks for ESLint's JSON (--format json) is told where to write it (--output-file) and gives findings; any other only whether it passed. Example: `"npm run lint -- --format json"`. |
| `lint.env` | object |  | Optional. Variables its lint gets on top of lazyrunner's own, with a run or without. Example: `{"NODE_OPTIONS":"--max-old-space-size=8192"}`. |
| `dependsOn` | array of app keys |  | Optional. The apps it calls, by key: the stack map (K) draws these edges dashed. Example: `["orders"]`. |
| `waitFor` | array of app keys |  | Optional. The apps that are up before it starts, by key: it waits while they start, and doesn't start when one fails (u starts it anyway). From lazyrunner 1.207.0. Example: `["infra"]`. |
| `restart` |  |  | Optional. onCrash: when it crashes (exits by itself, not with 0) lazyrunner starts it again after a wait that doubles each time - 1 s, 2 s, 4 s, at most 30 s, starting over once it has stayed up a minute - and holds it after 3 crashes within 2 minutes (u starts it again). A stop you asked for, a restart or a branch change never counts. never (the default): it stays down. Default: `never`. Example: `"onCrash"`. |
| `logFile` | path |  | Optional. The file its log goes to, from the repo root. When it runs outside lazyrunner (debugged in Visual Studio, started in a terminal) and a adopts it, its column tails this file - lazyrunner can't read the console of a process it didn't start. Example: `"src/Orders/logs/orders.log"`. |
| `health` | object |  | Optional, on a .NET, npm, Python, Go, Rust, Java or command app. What the Stack screen's Health tab (K) holds the app to, and what its response-time probe asks for. A reading over its target for a minute is an alert - the log says so, the app's title flashes and a notification goes out - until it recovers; a on the Health tab acknowledges it. Without it: p95 1000 ms, 5% 5xx, 2048 MB, 90% CPU; for a .NET app's runtime, read over its diagnostics channel: starvation above a 0 thread pool queue, 20% time in GC, 20% heap growth, 10 exceptions a second. |
| `health.p95Ms` | number |  | Optional. The p95 latency over the last minute, in milliseconds (a .NET app, or one with requests). Default 1000. Example: `500`. |
| `health.errorRate` | number |  | Optional. The share of 5xx answers over the last minute, judged from 10 requests on (a .NET app, or one with requests). Default 0.05. Example: `0.02`. |
| `health.memoryMb` | number |  | Optional. Memory of the app's whole process tree, in MB. Default 2048. Example: `1500`. |
| `health.cpuPercent` | number |  | Optional. CPU of the app's whole process tree, as a percent of the machine. Default 90. Example: `80`. |
| `health.threadPoolQueue` | number |  | Optional. A .NET app's thread pool starves when its queue stays above this and rises for 5 s while its thread count climbs about one a second. Default 0. Example: `10`. |
| `health.gcPercent` | number |  | Optional. A .NET app's % time in garbage collection, an alert after 30 s over it. Default 20. Example: `15`. |
| `health.heapGrowthPercent` | number |  | Optional. How much a .NET app's GC heap may grow over 10 minutes without dropping back to its earlier low before it's a leak suspect, in percent. Default 20. Example: `30`. |
| `health.exceptionsPerSecond` | number |  | Optional. A .NET app's exceptions a second, an alert after 10 s over it. Default 10. Example: `5`. |
| `health.path` | string |  | Optional. The app's own health endpoint: the response-time probe asks for it instead of the Swagger page (or /). Example: `"/healthz"`. |
| `health.expectedStatus` | integer |  | Optional. The status the probe expects; any other counts as not responding. Without it any answer counts. Example: `200`. |

#### A compose app ("type": "compose")

Docker Compose services as one app: starting it runs docker compose up for them, its column shows their output and its title each one's state (● up, ◌ starting, ✗ down, ✓ done), and it is up once each runs - healthy, when it has a healthcheck. Stopping it stops them (docker compose stop); the startup checklist says whether Docker is running. The ports are Docker's: a compose app has none of its own.

| Field | Type | Required | What it does |
|---|---|---|---|
| `key` | app key | yes | Short name, unique in the profile. Example: `"services"`. |
| `name` | string | yes | The column's title. Example: `"Services"`. |
| `icon` | character |  | One character before the app's name in its title bar. Default: `■`. Example: `"◆"`. |
| `nerdIcon` | character |  | Optional. Its icon in the title bar when Nerd Font icons are on (nerdIcons): one Nerd Font character. Without it .NET's, or the framework's in package.json (Angular, React, Vue) else Node.js's, as a JSON escape (\uf0ac, a globe) or the character itself. |
| `type` | `"compose"` | yes | The app type: what lazyrunner does with the app follows from it. |
| `enabled` | boolean |  | Optional. false: the team leaves it out - it doesn't run unless a machine turns it on (apps.<key>.enabled in its settings, which wins over this either way). Default: `True`. |
| `file` | path |  | Optional. The compose file, from cwd; without it Docker's own (compose.yaml, docker-compose.yml, with its override file). Example: `"docker-compose.dev.yml"`. |
| `cwd` | path |  | Optional. The folder of the compose file, from the repo root (the root without it). Example: `"ops"`. |
| `services` | array of strings |  | Optional. The services it runs; all of the file's without it. Example: `["db","redis"]`. |
| `env` | object |  | Optional. Environment variables docker compose gets on top of lazyrunner's own: the compose file's ${VARIABLES}. Example: `{"DB_PORT":"5433"}`. |
| `dependsOn` | array of app keys |  | Optional. The apps it calls, by key: the stack map (K) draws these edges dashed. Example: `["orders"]`. |
| `waitFor` | array of app keys |  | Optional. The apps that are up before it starts, by key: it waits while they start, and doesn't start when one fails (u starts it anyway). From lazyrunner 1.207.0. Example: `["infra"]`. |

#### An app's health ("health")

Optional, on a .NET, npm, Python, Go, Rust, Java or command app. What the Stack screen's Health tab (K) holds the app to, and what its response-time probe asks for. A reading over its target for a minute is an alert - the log says so, the app's title flashes and a notification goes out - until it recovers; a on the Health tab acknowledges it. Without it: p95 1000 ms, 5% 5xx, 2048 MB, 90% CPU; for a .NET app's runtime, read over its diagnostics channel: starvation above a 0 thread pool queue, 20% time in GC, 20% heap growth, 10 exceptions a second.

| Field | Type | Required | What it does |
|---|---|---|---|
| `p95Ms` | number |  | Optional. The p95 latency over the last minute, in milliseconds (a .NET app, or one with requests). Default 1000. Example: `500`. |
| `errorRate` | number |  | Optional. The share of 5xx answers over the last minute, judged from 10 requests on (a .NET app, or one with requests). Default 0.05. Example: `0.02`. |
| `memoryMb` | number |  | Optional. Memory of the app's whole process tree, in MB. Default 2048. Example: `1500`. |
| `cpuPercent` | number |  | Optional. CPU of the app's whole process tree, as a percent of the machine. Default 90. Example: `80`. |
| `threadPoolQueue` | number |  | Optional. A .NET app's thread pool starves when its queue stays above this and rises for 5 s while its thread count climbs about one a second. Default 0. Example: `10`. |
| `gcPercent` | number |  | Optional. A .NET app's % time in garbage collection, an alert after 30 s over it. Default 20. Example: `15`. |
| `heapGrowthPercent` | number |  | Optional. How much a .NET app's GC heap may grow over 10 minutes without dropping back to its earlier low before it's a leak suspect, in percent. Default 20. Example: `30`. |
| `exceptionsPerSecond` | number |  | Optional. A .NET app's exceptions a second, an alert after 10 s over it. Default 10. Example: `5`. |
| `path` | string |  | Optional. The app's own health endpoint: the response-time probe asks for it instead of the Swagger page (or /). Example: `"/healthz"`. |
| `expectedStatus` | integer |  | Optional. The status the probe expects; any other counts as not responding. Without it any answer counts. Example: `200`. |

#### An audit's tool ("vulnerable" and "outdated" of "audit")

A program the audit view runs in the app's folder, its path folders first on PATH, and what it prints. It runs only when you scan: these ask the package registries.

| Field | Type | Required | What it does |
|---|---|---|---|
| `run` | text or list | yes | The command. It has to print its JSON (Maven its log). {packages} in vulnerable's is a file with the packages that outdated lists, one group:artifact:version= a line as in a gradle.lockfile, for an outdated of the format maven or gradle: it runs first. Example: `"govulncheck -json ./..."`. |
| `format` |  | yes | What its output is read as: pip-audit, uv-audit, govulncheck, cargo-audit or osv-scanner for vulnerable; pip-list (uv pip list has it too), go-list, cargo-outdated, maven (dependency:tree with versions:display-dependency-updates) or gradle (the lazyrunnerPackages task, which lazyrunner hands to Gradle itself) for outdated. Example: `"govulncheck"`. |
| `tool` | string |  | Optional. The program that has to be there, when it isn't the command's first word. Example: `"cargo-audit"`. |
| `get` | string |  | Optional. How to get the program, for when it isn't there. Example: `"go install golang.org/x/vuln/cmd/govulncheck@latest"`. |

#### A command app's migrations ("migrations")

The tool an app's database migrations are made with. Only the ones whose list writes nothing to the database: Alembic (1.4.3 or later) and Django.

| Field | Type | Required | What it does |
|---|---|---|---|
| `tool` |  | yes | What makes them, so what the command is asked and how its answers are read. Example: `"alembic"`. |
| `command` | text or list | yes | What runs the tool, in the app's folder with its env, its path folders first on PATH; lazyrunner adds the tool's own words (current, upgrade heads; showmigrations, migrate). Example: `"alembic -c db/alembic.ini"`. |

#### The calls an app makes ("calls")

The lines its HTTP clients log for the calls it makes. One to another app's port is an edge of the stack map (K) with its rate, failures and - when the line says it - p95. Such a line is never a request the app served.

| Field | Type | Required | What it does |
|---|---|---|---|
| `log` | array of strings |  | Optional. Regular expressions, the first that finds a call in a line wins. Groups: where it went, (?P<url>...) - or (?P<host>...) and (?P<port>...) - with (?P<path>...) when the line says it apart; (?P<method>...); how it ended, (?P<status>...) or, with no answer, (?P<error>...); its time, (?P<ms>...), or s, us or ns, as requests has it. A client that logs a call as two lines has a pattern without status and error for its start and one without url for its end; (?P<id>...) in both - the thread, the client's own id - says which belong together. The groups can be in alternatives (a\|b\|c), for a structured log. Example: `["HTTP Request: (?P<method>[A-Z]+) (?P<url>\\S+) \"HTTP/[\\d.]+ (?P<status>\\d{3})"]`. |
| `turnOn` | object |  | Optional. For a library that logs nothing by default, what turns its log on: the start sheet (x, e) shows it until the app's log has a line of these. lazyrunner never sets it itself. Example: `{"httpx":"logging.basicConfig(level=logging.INFO)"}`. |

#### An app's database use ("database")

What says an app uses a database: the stack map (K) draws its line to the database - a compose app's database service when there is one - dashed until a command is seen in its log.

| Field | Type | Required | What it does |
|---|---|---|---|
| `drivers` | array of objects |  | Optional. The packages that say so, by name (globs work: ojdbc*), as pyproject.toml, requirements.txt, go.mod, Cargo.toml, pom.xml, build.gradle, build.gradle.kts or gradle/libs.versions.toml in the app's folder names them. One with anyFileContains counts only when one of those files (globs, from the app's folder) has one of its texts. Example: `["psycopg",{"name":"django","anyFileContains":{"**/settings**.py":"django.db.backends.postgresql"}}]`. |
| `log` | array of strings |  | Optional. Regular expressions of its SQL log's lines: each line one finds is a command, with its time from a (?P<ms>...), s, us or ns group when there is one. The map then says its commands a minute. Example: `["^Hibernate: "]`. |
| `turnOn` | object |  | Optional. For a library that logs nothing by default, what turns its log on: the start sheet (x, e) shows it until the app's log has a line of these. lazyrunner never sets it itself. Example: `{"sqlalchemy":"create_engine(..., echo=True)"}`. |

#### A preset ("presets")

What a language needs to run as a command app ("preset" names it): each field the app leaves out comes from the first of the preset's options that holds in the app's folder and has it, else from the preset (env merged, the app's own on top). lazyrunner's own are in projects/presets (python, go, rust, java), each an app type too; a presets folder beside your profiles and a profile's "presets" add to them or replace them.

| Field | Type | Required | What it does |
|---|---|---|---|
| `id` | string |  | Its name, as "preset" says it (a profile's own presets go by their key). Example: `"python"`. |
| `name` | string |  | The language, in messages. Example: `"Python"`. |
| `nerdIcon` | character |  | Optional. Its icon in the title bar when Nerd Font icons are on (nerdIcons): one Nerd Font character. Without it .NET's, or the framework's in package.json (Angular, React, Vue) else Node.js's, as a JSON escape (\uf0ac, a globe) or the character itself. |
| `detect` | object |  | Optional. The files that mark a folder as this language's: profile check suggests lazyrunner's own for a command app there, and profile init adds an app of its type. |
| `detect.anyFile` | array of strings |  | Example: `["pyproject.toml"]`. |
| `tools` | array of strings |  | Optional. Programs the startup checklist shows with their versions. Example: `["python","uv"]`. |
| `path` | array of strings |  | Optional. Folders from the app's cwd put first on PATH when they exist, and where its programs are looked for first. Example: `[".venv/Scripts",".venv/bin"]`. |
| `env` | object |  | Optional. Variables for the app, under its own; {cwd} is its folder, {port} its port, {host} its host. Example: `{"PYTHONUNBUFFERED":"1"}`. |
| `run` | text or list |  | Optional. What runs it. |
| `build` | text or list |  | Optional. Its build. |
| `install` | text or list |  | Optional. Its install. |
| `setup` |  |  | Optional. What makes its path folder before its first install. |
| `installFrom` | array of strings |  | Optional. The files its install installs from. |
| `ready` | object |  | Optional. When it counts as up, as a command app's ready. |
| `ready.port` | integer |  | Up once this port listens. |
| `ready.line` | string |  | Up once a line of its output matches this regular expression. |
| `ready.orPort` | boolean |  | With line: or once its port listens. |
| `ready.http` | string |  | Up once this path on its port answers with a 2xx. |
| `watch` | array of strings |  | Optional. Globs of its code. Example: `["**/*.py"]`. |
| `errors` | array of strings |  | Optional. Regular expressions of an error line. |
| `warnings` | array of strings |  | Optional. Regular expressions of a warning line. |
| `frames` | string |  | Optional. A regular expression of a stack frame, with file and line groups. |
| `requests` | array of strings |  | Optional. Regular expressions of the line that says a request was served, with method, path and status groups, and ms, s, us or ns for its time. |
| `calls` | object |  | Optional. How the language's HTTP clients log a call, as an app's calls. |
| `calls.log` | array of strings |  | Optional. Regular expressions, the first that finds a call in a line wins. Groups: where it went, (?P<url>...) - or (?P<host>...) and (?P<port>...) - with (?P<path>...) when the line says it apart; (?P<method>...); how it ended, (?P<status>...) or, with no answer, (?P<error>...); its time, (?P<ms>...), or s, us or ns, as requests has it. A client that logs a call as two lines has a pattern without status and error for its start and one without url for its end; (?P<id>...) in both - the thread, the client's own id - says which belong together. The groups can be in alternatives (a\|b\|c), for a structured log. Example: `["HTTP Request: (?P<method>[A-Z]+) (?P<url>\\S+) \"HTTP/[\\d.]+ (?P<status>\\d{3})"]`. |
| `calls.turnOn` | object |  | Optional. For a library that logs nothing by default, what turns its log on: the start sheet (x, e) shows it until the app's log has a line of these. lazyrunner never sets it itself. Example: `{"httpx":"logging.basicConfig(level=logging.INFO)"}`. |
| `database` | object |  | Optional. The language's database packages and SQL logs, as an app's database. |
| `database.drivers` | array of objects |  | Optional. The packages that say so, by name (globs work: ojdbc*), as pyproject.toml, requirements.txt, go.mod, Cargo.toml, pom.xml, build.gradle, build.gradle.kts or gradle/libs.versions.toml in the app's folder names them. One with anyFileContains counts only when one of those files (globs, from the app's folder) has one of its texts. Example: `["psycopg",{"name":"django","anyFileContains":{"**/settings**.py":"django.db.backends.postgresql"}}]`. |
| `database.log` | array of strings |  | Optional. Regular expressions of its SQL log's lines: each line one finds is a command, with its time from a (?P<ms>...), s, us or ns group when there is one. The map then says its commands a minute. Example: `["^Hibernate: "]`. |
| `database.turnOn` | object |  | Optional. For a library that logs nothing by default, what turns its log on: the start sheet (x, e) shows it until the app's log has a line of these. lazyrunner never sets it itself. Example: `{"sqlalchemy":"create_engine(..., echo=True)"}`. |
| `tests` | object |  | Optional. How its tests run, as an app's tests. Example: `{"run":"python -m pytest --junitxml={results}","format":"junit","picked":"{tests}"}`. |
| `tests.run` | text or list |  | What runs all of its tests, in its folder; required unless its preset has it. {results} is the file lazyrunner reads the results from; {cwd} and {port} are the app's. Example: `"python -m pytest --junitxml={results}"`. |
| `tests.format` | string |  | What the results are written in; required unless its preset has it. junit: a JUnit XML file, or a folder of them. go-json: go test -json, read from what it prints. libtest: cargo test, read from what it prints. surefire: Maven's JUnit XML files, one for each class of each module. gradle: Gradle's. Example: `"junit"`. |
| `tests.picked` | text or list |  | Optional. What run gets after it for some of the tests (one, a class, the failed ones); {tests} is those tests as the format names them: pytest's file.py::test for junit, the pattern of -run for go-json, --exact and their names for libtest, Class#method for surefire (after -Dtest=), --tests Class.method for gradle. Without it every run is of the whole suite. Example: `"-- {tests}"`. |
| `tests.detect` | object |  | Optional. What tells that the app has tests: one of these files is there, or one of those says one of its texts. Without it, or empty, it has. |
| `tests.results` | path or list |  | Optional, for junit, surefire and gradle. Where the tool writes its results when it chooses the place itself, from the app's folder: the file, or the folder with a file for each part, or several of them. **/ at the start is every module's folder, * any part of a name. Only what this run wrote is read. Example: `"target/nextest/default/junit.xml"`. |
| `tests.env` | object |  | Optional. Variables for the tests on top of lazyrunner's own. The app's env isn't theirs: it can name a database they shouldn't touch. Example: `{"APP_ENV":"test"}`. |
| `audit` | object |  | Optional. How the audit view finds an app's vulnerable and outdated packages and installs a fix. |
| `audit.vulnerable` | object |  | What lists its vulnerable packages. Example: `{"run":"cargo audit --json","format":"cargo-audit","tool":"cargo-audit","get":"cargo install cargo-audit"}`. |
| `audit.outdated` | object |  | What lists its outdated packages. Example: `{"run":"go list -mod=readonly -m -u -json all","format":"go-list"}`. |
| `audit.fix` | array of text or lists |  | The commands that install a fix, one after another (i in the view, after a yes): {package} is the package's name, {version} the version that fixes it, {current} the one it has. One with none of these runs once, after the others. Without fix the view only shows what was found. Example: `["go get {package}@{version}","go mod tidy"]`. |
| `audit.change` | string |  | Optional. What to change by hand for a fix, where no command can: the view shows it with {package} and {version} filled in. Example: `"set {package} to {version} in pom.xml"`. |
| `migrations` | object |  | Optional. What an app's database migrations are made with. |
| `migrations.tool` |  | yes | What makes them, so what the command is asked and how its answers are read. Example: `"alembic"`. |
| `migrations.command` | text or list | yes | What runs the tool, in the app's folder with its env, its path folders first on PATH; lazyrunner adds the tool's own words (current, upgrade heads; showmigrations, migrate). Example: `"alembic -c db/alembic.ini"`. |
| `options` | array of objects |  | Optional. What depends on the folder: each option's fields apply when its when holds - one of its anyFile in the app's folder, its program on PATH - the first option with a field winning over the later ones and the preset's own. Example: `[{"when":{"anyFile":["uv.lock"]},"install":"uv sync"}]`. |

#### How a command app's tests run ("tests")

Its tests as a suite in the Tests view (T): what runs them, what their results are written in, how some of them are asked for, and what tells that it has any. The python, go, rust and java presets have one; an app's own fields win over its preset's one by one, and false leaves its tests out.

| Field | Type | Required | What it does |
|---|---|---|---|
| `run` | text or list |  | What runs all of its tests, in its folder; required unless its preset has it. {results} is the file lazyrunner reads the results from; {cwd} and {port} are the app's. Example: `"python -m pytest --junitxml={results}"`. |
| `format` | string |  | What the results are written in; required unless its preset has it. junit: a JUnit XML file, or a folder of them. go-json: go test -json, read from what it prints. libtest: cargo test, read from what it prints. surefire: Maven's JUnit XML files, one for each class of each module. gradle: Gradle's. Example: `"junit"`. |
| `picked` | text or list |  | Optional. What run gets after it for some of the tests (one, a class, the failed ones); {tests} is those tests as the format names them: pytest's file.py::test for junit, the pattern of -run for go-json, --exact and their names for libtest, Class#method for surefire (after -Dtest=), --tests Class.method for gradle. Without it every run is of the whole suite. Example: `"-- {tests}"`. |
| `detect` | object |  | Optional. What tells that the app has tests: one of these files is there, or one of those says one of its texts. Without it, or empty, it has. |
| `detect.anyFile` | array of strings |  | Files, or globs of them, from its folder. Example: `["**/test_*.py"]`. |
| `detect.anyFileContains` | object |  | Files, or globs of them, with a text one has, or several. Example: `{"pyproject.toml":"[tool.pytest"}`. |
| `results` | path or list |  | Optional, for junit, surefire and gradle. Where the tool writes its results when it chooses the place itself, from the app's folder: the file, or the folder with a file for each part, or several of them. **/ at the start is every module's folder, * any part of a name. Only what this run wrote is read. Example: `"target/nextest/default/junit.xml"`. |
| `env` | object |  | Optional. Variables for the tests on top of lazyrunner's own. The app's env isn't theirs: it can name a database they shouldn't touch. Example: `{"APP_ENV":"test"}`. |

#### A task ("tasks")

A one-off command run from the palette (: then its name) or by an agent (run_task) - seed the database, regenerate a client - in the background, beside the apps. Its output goes to the panel's log between a rule with its name and its result: how long it took against its usual time, and its first error line when it failed.

| Field | Type | Required | What it does |
|---|---|---|---|
| `key` | app key | yes | Short name, unique among the tasks. Example: `"seed"`. |
| `name` | string | yes | What the palette calls it. Example: `"Seed the database"`. |
| `run` | text or list | yes | The command, as a command app's run. Example: `"python seed.py"`. |
| `cwd` | path |  | Optional. Where it runs, from the repo root (the root without it). Example: `"tools"`. |
| `env` | object |  | Optional. Variables it gets on top of lazyrunner's own; {cwd} is its folder. Example: `{"SEED":"demo"}`. |

#### A lint folder ("lint")

A folder that lints but isn't an app's. It's a project like the others in the Lint view (I) and for an agent's run_lint, by its key.

| Field | Type | Required | What it does |
|---|---|---|---|
| `key` | app key | yes | Short name, unique among the lint folders and the apps. Example: `"e2e"`. |
| `dir` | path | yes | The folder it lints, from the repo root: ESLint runs in it. Example: `"tests/e2e"`. |
| `run` | text or list |  | Optional. The command that lints it; without it, ESLint itself on the folder - from its node_modules or a parent's. One that asks for ESLint's JSON (--format json) is told where to write it (--output-file) and gives findings; any other only whether it passed. Example: `"npx eslint . --format json"`. |
| `env` | object |  | Optional. Variables it gets on top of lazyrunner's own. Example: `{"CI":"true"}`. |

#### A database source ("databaseSources")

Another environment's database a copy is pulled from (#110), or its whole server (#114): p checks the login, exports a .bacpac with SqlPackage - the only thing ever run there, and it only reads - imports it as a new database <database>_<source>_<yyyyMMdd> on the server in use, runs afterPull, applies the migrations (migrateAfterPull) and switches to it. Either its server (and a database, or none for the whole server), or connectionStringEnv.

| Field | Type | Required | What it does |
|---|---|---|---|
| `name` | string | yes | Short name, unique among the sources: in a pulled copy's name. Its password is kept per server and login (lazyrunner/<project>/<user>@<server>). Example: `"qa"`. |
| `server` | string |  | Its server, as a connection string names it. Example: `"qa-sql.example.com,1433"`. |
| `database` | string |  | Optional. The database to pull a copy of; without it the source is the whole server, its databases listed and picked on the database screen. Example: `"Shop"`. |
| `auth` |  |  | Optional. How it logs in: sql (user, and a password asked for once), windows, or entra (not supported yet). sql with a user, windows without. Example: `"sql"`. |
| `user` | string |  | Optional. A SQL login's name. Example: `"reader"`. |
| `connectionStringEnv` | string |  | Optional, instead of the rest: an environment variable holding its whole connection string. Example: `"SHOP_STAGING_DB"`. |

<!-- end of reference -->

## Recipes

**A .NET API.** Point `project` at the `.csproj` and `launchProfile` at a profile in its
`Properties/launchSettings.json` that has an `applicationUrl` (and `"commandName": "Project"`). Add `swagger` if it
has Swagger UI. Without a launch profile lazyrunner can't tell the port, so it can't run it.

**Several APIs.** One `dotnet` app each. They build one at a time, in the order of `apps`, each skipped when nothing
under `watch` changed since its last build; `watch` is the folder they all share.

**An npm dev server.** A variant with `script` and `port`. When the script itself says `--port 4300`, that wins over
`port`, so the profile can keep the usual one.

**A watch build that a .NET app serves.** For a frontend built into an API's `wwwroot` and served from there:

```json
{ "key": "admin", "name": "Admin UI", "type": "npm", "dir": "web/admin",
  "variants": [{ "script": "watch", "servedBy": "api", "ready": { "file": "dist/index.html" } }] }
```

It is up once `web/admin/dist/index.html` is newer than its start, and `w` opens the API's URL.

**Different on some branches.** Variants are tried in order on every start; the first whose `when.packageScript` is
in `package.json` runs. A branch that adds a `dev:mock` script gets the mock setup, every other branch the plain one:

```json
"variants": [
  { "label": "mock API", "when": { "packageScript": "dev:mock" }, "script": "dev:mock", "port": 4300 },
  { "script": "dev", "port": 4200 }
]
```

When a branch switch needs another variant, lazyrunner restarts the app; otherwise npm's own watcher picks up the change.

**Any other command.** A queue emulator, a script, a service in another language: a `command` app with its `run`, and
as much as it needs of the rest - a `port` (`{port}` in its commands and env), a `build` before it starts, an
`install` for `i`, when it's `ready`, the `watch` globs of its code, and patterns for its `errors`, `warnings` and
stack `frames`:

```json
{ "key": "mail", "name": "Mail", "type": "command", "cwd": "tools/mail",
  "run": "ruby mail.rb --port {port}", "port": 8025, "install": "bundle install",
  "ready": { "line": "Listening on" }, "watch": ["**/*.rb"] }
```

**A Python service.** `"type": "python"`: what the app leaves out is filled in by what's in its folder - `uv sync` or `pip install -r requirements.txt` for `i`, its `.venv` first on PATH, `*.py` as its code,
its tracebacks as errors and their frames as links, and a run for Django (`manage.py`), `main.py` or `app.py`:

```json
{ "key": "pricing", "name": "Pricing", "type": "python", "cwd": "services/pricing",
  "run": "uvicorn main:app --port {port}", "port": 8000 }
```

**A one-off command.** Seeding the database, regenerating a client: a task, run from the palette (`:` then its name)
with its output in the panel's log and its result, or by an agent (`run_task`):

```json
"tasks": [{ "key": "seed", "name": "Seed the database", "run": "python seed.py", "cwd": "tools" }]
```

**A Go, Rust or Java service.** `"type": "go"` (`go mod download`, `go build ./...` before a start, `go run .` where
there's a `main.go`), `"type": "rust"` (`cargo build`, `cargo run` where there's a `src/main.rs`) or `"type": "java"`
(Maven or Gradle, by its wrapper when it has one; Spring Boot's or Quarkus' run); each with its errors coloured, its
frames as links and its code watched. Give it a `run` when it isn't the folder's main (`["go", "run", "./cmd/api"]`,
`"cargo run -p api"`).

**The tests of a Python, Go, Rust, Java or command app.** A python, go, rust or java app with tests in its folder has a
suite in `T` by itself: `python -m pytest`, `go test ./...`, `cargo test --no-fail-fast`, `mvn test -fae` or `gradle
cleanTest test --continue` (a Java app's own `mvnw` or `gradlew` first). `"tests"` changes that, field by field - this one runs a Rust app's with cargo-nextest, which writes its results where its own config says:

```json
{ "key": "stock", "name": "Stock", "type": "rust", "cwd": "services/stock",
  "tests": { "run": "cargo nextest run", "format": "junit", "results": "target/nextest/default/junit.xml" } }
```

Any other tool works when it writes JUnit XML - to `{results}` in its `run`, or to a file or folder `results` names:

```json
"tests": { "run": "bundle exec rspec --format progress --format RspecJunitFormatter --out {results}", "format": "junit" }
```

- `"tests": false` leaves an app's tests out; `"detect": {}` says it has tests where its language's preset doesn't see
  any (a Rust crate whose only tests are in a folder the preset doesn't look in, say).
- A Python app's tests run with pytest, which runs `unittest` ones too but has to be installed in the app's
  environment. Without it the suite says `No module named pytest`; a runner of your own that writes JUnit XML does as
  well (`"run": "python run_tests.py {results}"`).
- `picked` is what `run` gets after it for some of the tests only. Without it every run is of the whole suite.
- The tests don't get the app's `env`, which can name a database they shouldn't touch; what they need goes in the
  tests' own `env`.
- A Maven app's tests are those of `mvn test`. For its integration tests too, which Failsafe runs, `"run": "./mvnw
  verify -B -fae"`. To ask for one of either kind, `picked` names it to both plugins: `"-Dtest={tests} -Dit.test={tests}
  -Dsurefire.failIfNoSpecifiedTests=false -Dfailsafe.failIfNoSpecifiedTests=false"`.
- A Gradle app's own test task goes in its `run` with its `clean` before it, or Gradle leaves it out when nothing
  changed: `"tests": { "run": "./gradlew cleanIntegrationTest integrationTest --continue" }`.
- `results` can name every module's folder: `"**/target/surefire-reports"`, `"**/build/test-results/*"` (Java's
  preset has both). Modules that build somewhere else need their own.

A language's type is short for a command app with that preset: `"type": "command", "preset": "python"` is the same
app, and a `presets/python.json` of yours or a profile's own `"presets": { "python": … }` changes both. An older
lazyrunner that doesn't know the type stops with `type must be 'dotnet', 'npm', 'command' or 'compose' (it is
'python')`; the longer form works there.

**Its requests in `H`.** A command or language app's requests come from the access lines its server prints: each preset
knows its usual servers' (the README's "Requests" says which, and what some need switched on). For another format,
`requests` has a pattern with `method`, `path` and `status` groups, and one for the time when the line says it - `ms`,
`s`, `us` or `ns`, the unit of a number alone. For the mail server above, printing `GET /inbox 200 12`:

```json
"requests": ["^(?P<method>[A-Z]+) (?P<path>/\\S*) (?P<status>\\d{3}) (?P<ms>\\d+)$"]
```

Those lines leave the app's column for `H` and its log file, unless they're errors or warnings too. An app's own
`requests` replace its preset's, and `[]` turns them off.

**Its calls and its database in `K`.** The stack map reads a command or language app's calls to the others from its HTTP
client's own log lines, and its use of the database from its dependency files; each preset knows its language's usual
clients, drivers and SQL logs (the README's "Stack" says which). An app's own `calls` and `database` change them field by
field. For the mail server above, whose client prints `-> GET http://localhost:5001/contacts 200 in 12ms`:

```json
"calls": { "log": ["^-> (?P<method>[A-Z]+) (?P<url>\\S+) (?P<status>\\d{3}) in (?P<ms>\\S+)$"] },
"database": { "drivers": ["maildb"], "log": ["^SQL .* took (?P<ms>\\S+)$"] }
```

A call's line needs where it went and how it ended; a client that logs those as two lines has a pattern for each, with
an `id` group for what the two share. `turnOn` names what makes a client that logs nothing do so, for the start sheet to
say; nothing sets it. `false` turns either off.

**Its packages in `A`.** The audit view runs what an app's `audit` names: a tool that lists its `vulnerable` packages, one
that lists its `outdated` ones (either is enough), and the commands that install a `fix`. The python, go, rust and java
presets have one; an app's own replaces it whole, and `false` leaves the app out of the view, as a command app without
one is. A Python script whose dependencies `uv` looks after, only for its vulnerable packages:

```json
"audit": {
  "vulnerable": { "run": "uv audit --frozen --output-format json", "format": "uv-audit" },
  "fix": ["uv lock --upgrade-package {package}=={version}", "uv sync"]
}
```

`format` is how the output reads, one lazyrunner knows: `pip-audit`, `uv-audit`, `govulncheck`, `cargo-audit` or
`osv-scanner` for `vulnerable`, `pip-list`, `go-list`, `cargo-outdated`, `maven` or `gradle` for `outdated`. `get` says
how to get the tool when it's missing, and `tool` names it when it isn't the command's first word (`cargo-audit` for
`cargo audit`). The commands run in the app's folder without a shell, as its `run` does, and only when you scan or say
yes to a fix; a package name or version that doesn't look like one is never put in a command.

Where no command can install a fix, `change` says what to change by hand (`"set {package} to {version} in pom.xml"`), as
the java preset does. Its `outdated` lists every package the app uses, and `{packages}` in the command of `vulnerable` is
a file with that list: `outdated` runs first then. Only the formats `maven` and `gradle` list them all. For `gradle`
lazyrunner adds its own `--init-script`, which has the task `lazyrunnerPackages`; a Java app that needs an option for its
build (a profile, a settings file) says so in an `audit` of its own:

```json
"audit": {
  "outdated": { "run": "./gradlew -q -Penv=dev lazyrunnerPackages", "format": "gradle" },
  "vulnerable": { "run": "osv-scanner scan source --format json --lockfile {packages}", "format": "osv-scanner" }
}
```

**Your own preset.** For a language lazyrunner has no type for, or your own way to run one it has. A preset is the fields it fills in, plus `options` for what depends on the folder (the first
whose `when` holds - a file there, a program on PATH - wins). Put one in a `presets` folder beside your profiles
(`presets/ruby.json`), or in a profile's `"presets"` (the preset table above), and a command app names it (`"preset":
"ruby"`):

```json
"presets": {
  "ruby": { "watch": ["**/*.rb"], "errors": ["Error \\("],
            "options": [{ "when": { "anyFile": ["Gemfile"] }, "install": "bundle install" }] }
}
```

**What the apps lean on, in containers.** `"services": ["seq", "azurite", "redis:6380"]` at the top of the profile runs
them beside the apps, with no compose file to write: which there are, their ports and their licences are in the main
README, under "Built-in dev services". Your own compose file's services are a compose app (above).

**A team's changes to a profile.** A `.lazyrunner.json` with `extends` (see "Where lazyrunner looks") renames, adds or
changes apps without copying the whole profile.

**On one machine.** `lazyrunner.config.json` changes an app for you only:

```json
{ "projects": { "shop": { "apps": { "admin": { "enabled": false }, "web": { "includeInAll": false } } } } }
```

`enabled: false` leaves the app out (no column); `"frontend": false` does that for every npm app. `includeInAll:
false` keeps it running on Stop all / Restart all; npm apps follow `stopFrontendOnStop` (`,` then `s`) unless set.

**Not yet:** toggles, hooks before and after start, and migrations made with anything but EF Core, Alembic or Django.

## Writing a profile for a repo

The same steps for a person and for an LLM. Each says what to look for and which field it fills.

1. **Start from `lazyrunner profile init`** in the repo. It prints a first profile from what it finds (`--save` writes it to
   `.lazyrunner.json`), with notes on what it guessed and what it left out. The steps below check and complete it; if
   init finds nothing or fails, they are all you need.
2. **.NET apps** - `*.csproj` files with a `Properties/launchSettings.json`:
   - one `dotnet` app per project that has a launch profile with an `applicationUrl` and `"commandName": "Project"`;
     `launchProfile` is that profile's name
   - leave out test projects (they reference `Microsoft.NET.Test.Sdk`), and libraries and workers without launch
     settings (lazyrunner can't tell where they listen)
   - `swagger: "/swagger"` when the project references Swashbuckle or NSwag, or `Program.cs` calls `UseSwagger`
3. **npm apps** - `package.json` files outside `node_modules`, one `npm` app per folder (`dir`):
   - a `dev`, `start` or `serve` script: a dev-server variant with that `script` and its `port`
   - a build that keeps watching (`watch`, `build:watch` …) and whose output a .NET app serves - wherever the output
     goes, the API's `wwwroot` or the client's own `dist/`: a watch-build variant with that `script`, `servedBy` (the
     API's key) and `ready.file` (a file the build writes, relative to `dir`). The repo's README or the API's
     static-files setup says which app serves it.
   - `port`: from the script (`--port`, `-p`, `PORT=`), else the tool's config (`vite.config.*` `server.port`,
     `angular.json` `serve.options.port`, `.env` `PORT`), else the code the script runs (a `PORT` constant,
     `listen(4300)`), else the tool's default (Vite 5173, Angular 4200, webpack 8080)
   - scripts that only some branches have: a variant per script, with `when`
4. **Python, Go, Rust and Java services** - a folder with a `pyproject.toml`, `requirements.txt` or `manage.py`, a
   `go.mod`, a `Cargo.toml`, a `pom.xml` or a `build.gradle`: one app per service with its language as `type` and its
   folder as `cwd`, a `port` when it listens on one, and a `run` when the folder doesn't say it (`uvicorn main:app
   --port {port}`). Leave libraries out.
5. **`watch`** - the folder that holds the .NET code the apps build from: the common folder of the .NET projects and
   their libraries, without the tests (usually `src`); `.` if there is no .NET app.
6. **`detect`** - only for a profile kept outside the repo: a file only this repo has, usually its `.sln`.
7. **Names** - what the team calls each app; keys short and lowercase (`api`, `admin`; the folder's name is fine).
   Leave `$schema` out of a committed file: the path to the schema is different on every machine (map
   `.lazyrunner.json` to `projects/profile.schema.json` in your editor instead - VS Code: `json.schemas`).
8. **Check** - `lazyrunner profile check` until it says OK (the next section). Fix errors; read the warnings.
9. **Save** - `.lazyrunner.json` at the repo root (committed, shared with the team), or
   `%APPDATA%\lazyrunner\projects\<id>.json` (yours only; then `detect` is required).
10. **Run `lazyrunner`** in the repo. It shows what the profile runs and asks to trust it; the person answers.

**Rules for LLMs:**
- Use only the fields in the reference above; never invent one (`lazyrunner profile check` reports unknown fields).
- Relative paths with forward slashes; no drive letters, no machine-specific paths.
- No secrets, connection strings or tokens in a profile.
- Read the ports from the repo (step 3); don't guess when the repo says.
- Run `lazyrunner profile check` until it says OK, then show the profile to the person - before saving it, unless they
  asked you to save it.
- Never answer the trust question for the person, and never write to `trusted-profiles.json`: trusting a profile is
  how they approve what it runs.

## Checking a profile

```
lazyrunner profile check                    the profile lazyrunner uses here
lazyrunner profile check path\to\file.json  a given file (a draft, or one from your profiles folder)
lazyrunner profile check --json             the same, as JSON for tools: { file, source, root, ok, problems: [{ level, at, message }] }
```

Which checkout: a `.lazyrunner.json` is checked against its own folder; another file with `detect` against the checkout
that `detect` finds from where you run it; a draft without `detect` (or with `extends`) against the folder you run it
in.

It checks the fields (types, required ones, unknown ones, the rules between them), the schema, and the checkout:
that the projects, launch profiles, `package.json` files and scripts exist, that a variant applies on this branch,
and that no two apps want one port. Each problem names its field (`apps[1] (web).variants[0].script`). The exit code
is 1 when there are errors.

| Message | What to do |
|---|---|
| `… is not a profile field - did you mean …?` | A typo, or a field that doesn't exist: see the reference |
| `apps[0] (api).launchProfile: 'Api' is not in …launchSettings.json (it has: …)` | Use one of the names listed |
| `… has no applicationUrl, so lazyrunner can't tell its port` | Pick a launch profile with an `applicationUrl`, or add one |
| `… package.json has no script 'dev'` | Use a script that exists, or add `when` if only some branches have it |
| `no variant applies on this branch` | A warning: on this branch the app won't start. Expected if it only exists on some branches |
| `A and B both use port 4200 on this branch` | Give one of them another port (in the profile, or `--port` in its script) |
| `node_modules is missing` | Information: install the packages (`i` in lazyrunner runs `npm ci`) |
| `… is a test project` | A warning: lazyrunner runs apps; leave test projects out |
| `servedBy 'x' must be the key of a dotnet app` | `servedBy` names a .NET app's `key` |
| `extends 'x', which is not a known profile` | No profile with that id in your folder or `projects\` |

A broken profile also stops `lazyrunner` itself, with the same messages.

**In lazyrunner:** `,` then `Tab` (All settings) edits the profile on its Project tab - every field of the reference
above, each as its type wants, checked as it's typed with these same checks, the problem under its field and a red
count on its section. The changes wait until `Ctrl+S` writes them (`c` shows the diff), and only the changed keys are
written: the file keeps its order, indentation and line endings, so its diff in git is just the change. In a repo with
no profile yet, lazyrunner opens on that tab with what `profile init` found, the apps as a checklist, and saves it to
the repo or to your own profiles folder. An agent's change (`set_setting` with `"scope": "profile"`) waits there too:
it's never written without you. `lazyrunner settings apps[0].launchProfile` opens a field there from a shell - `profile
check` prints that line for its first problem - and the doctor's Profile row links to the field it names.

**Only me:** an app's `enabled`, `launchProfile` and `restart` can be set on one machine too, in lazyrunner's settings
(`projects.<id>.apps.<key>`), where they win over the profile's from lazyrunner's next start: the editor shows both
(`Mine (profile: Orders)`), and `m` moves a value between the profile and your machine. `"enabled": false` in the
profile leaves an app out for the team unless a machine turns it on.

## Limits for now

- one marker file in `detect.anyFile`, one folder in `watch`
- app types are `dotnet`, `npm`, `python`, `go`, `rust`, `java`, `command` and `compose` (what each does is in
  `crates/lazyrunner-core/src/apptypes.rs`, a language's in `projects/presets`)
- the apps are columns side by side, focused with 1-9
- a watch build's page (`w`) opens at the root of the app that serves it; there is no field for a path under it

## Format versions

`schemaVersion` changes only when a profile written for the new version would be misread by an older lazyrunner; a
newer version stops an older lazyrunner with "needs a newer lazyrunner".

- **1** - the first: `detect`, `watch`, `extends`, `dotnet` and `npm` apps, dev-server and watch-build variants.

## Tests

`tests\profile.Tests.ps1` checks the profile loader, that no code names an app or compares an app type outside
`apptypes.ps1`, variants, `lazyrunner profile check` and `init`, and that the reference above matches the schema.
`tests\projects.Tests.ps1` covers where lazyrunner looks, `extends`, trust, and settings and state per project. The
`*.e2e.ps1` tests run lazyrunner itself. See `tests\README.md`.
