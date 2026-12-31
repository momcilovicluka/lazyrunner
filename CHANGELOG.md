# Changelog

What changed in each lazyrunner version, newest first. lazyrunner shows the new entries in its startup checklist after
it updates itself; `,` then `c` shows the whole file. How to release a version: README, "Releasing".

## [1.215.2] - 2026-12-31

### Fixed
- The key list (`?`) is no longer cut off on smaller terminals: it uses only as many columns as fit whole and scrolls with `j` `k`, the page keys and the wheel. Long descriptions go on in the next line, and any other key still closes it.
- The About box names every kind of app lazyrunner runs, not just .NET and npm.
- The line under a Health chart no longer ends in "…" on a narrow card when the app has no earlier run to compare with.

## [1.215.1] - 2026-12-31

### Changed
- Newer packages under the hood: a burst of file changes on Windows is less likely to be missed (notify 9), and sysinfo, jsonschema, qrcode and ureq are up to date.
- The README starts with installing lazyrunner and trying it on the demo shop, and says plainly that it's free but not open source, built by AI, and has no telemetry. Its screenshots and recordings show today's screens.

### Fixed
- The demo shop's Python packages no longer have known vulnerabilities.

## [1.215.0] - 2026-12-31

### Added
- A Seq installed on your Windows computer can be part of the project, without containers: `"seq:installed"` in the profile's `"services"`. It gets a column of its own, and `Alt+o` opens its page. lazyrunner starts its Windows service with the apps when it isn't running, and stops it again only if it started it; a Seq that was already running is used and left alone. If Windows wants an administrator to start it, lazyrunner says which command to run and carries on with the other apps. Nothing changes without the entry. It's tested against a stand-in for Seq's own command so far: if a real one answers differently, please open an issue.

## [1.214.0] - 2026-12-31

### Added
- Health's memory chart shows the app's last run behind this one: a dim line with what it took at the same age, so a leak or a heavier start stands out. The pointer on the chart says it in numbers too (`2.7 GB · 8 s ago · last run 3.9 GB`). The line goes on when an update or another lazyrunner takes the apps over, and a crash right after a start doesn't replace a longer run. An app needs one earlier run with this version before the line shows.

## [1.213.0] - 2026-12-30

### Added
- `Alt+o` ("Open Seq" in the palette) opens the project's Seq in the browser, on what you're looking at: the request picked in `H` by its `RequestId`, a .NET app's own events from its column, else all events. It finds the Seq that `"services"` or a compose app of your own (`datalust/seq`) runs, on the port it really has, and opens it only once it answers; until then the log says how far it is. `Enter` on Seq's box in the stack map opens it too, and an agent's `get_status` has its address.

## [1.212.1] - 2026-12-30

### Security
- Linux builds use zbus 6.10.0, what desktop notifications go through there: 6.9.0 could be made to use a lot of memory or lose its connection by another program on the same bus (RUSTSEC-2026-0740). The Windows version never had it.

## [1.212.0] - 2026-12-30

### Added
- The build map's boxes fill as their projects build: from the left, each project's own time so far against its usual build time. Past its usual time a box turns amber and says `overtime`; a finished one's tint fades out. A project that's never been built here before has no usual time and doesn't fill. The line under the map says the picked project's time so far and its usual one while it builds (`building · 4.2s · usual 9.1s`).

## [1.211.0] - 2026-12-30

### Added
- The diagnostics zips have a box of their own: `,` `A` then `z` lists the ones written before, newest first, with the lazyrunner that wrote each and its size, and `g` writes a new one. `Enter` looks inside a zip right there, so you can see what's in it before you attach it; `o` shows it in its folder, `y` copies its path and `d` deletes it after a y/n. A zip an older lazyrunner made says so when it holds your apps' output. `c` cleans up: older zips, the old bug report zips and the logs from before the current ones, picked with `Space` and gone after one y/n that says how much it frees; logs being written now are never touched (#131, thanks @ognjen004028).

### Changed
- `,` `A` then `z` opens that box instead of writing a zip right away: `g` does that now. Only the last 5 zips are kept as a new one is written.

## [1.210.1] - 2026-12-29

### Fixed
- An installed update opens by itself, even with a full-screen view or a checklist you opened left on the screen: a view only holds it until you've pressed nothing for 3 s, and opens again after. Updates installed after the checklist closed, or with its `f`, are no longer forgotten. A build, tests, lint, an audit scan, an open box or something you're typing still hold it back, and the log says which (#130, thanks @ognjen004028).
- The diagnostics zip (`,` `A` then `z`) leaves the project out, as it's made to be attached to public issues: no app output and no picture of the screen, the project's names, paths, queries and addresses taken out of lazyrunner's log, and only the shape of the settings and the profile. It says more about lazyrunner instead: its update, the screen open, each app's kind and state. Still look over its log before you share it (#130, thanks @ognjen004028).

## [1.210.0] - 2026-12-29

### Added
- Select text with the mouse: a drag over a column's output copies it as you let go - just that text, without the borders, the columns beside it or the gutter, and a wrapped line in one piece. The column holds still while you select and follows its newest line again after; a drag past its top or bottom scrolls it, and `Esc` lets go without copying. A parsed column gives the log's own lines, folded stack frames too.

## [1.209.0] - 2026-12-29

### Added
- Hide lines like this: `Alt+h` lists the focused column's kinds of lines, the loudest first, on the one at its bottom or the search match. `Enter` hides every line like it, `Space` several, `a` shows them all again; times, durations, ports and ids don't tell lines apart, and an entry goes with its header. Errors, exceptions and answers that failed (`responded 503`) always show. The column's top row says what it leaves out - a click lists it - and it's kept for the app between runs. The log file, the counts, the timeline and agents still have every line.

### Changed
- In the parsed view, an answer that failed no longer counts as a repeat (`×N`) of one that went well.

### Fixed
- `n` and `N` in the diff mode (`Alt+d`) no longer get stuck on a new line the column's filter (`f`) hides: they go on to the next one that shows.

## [1.208.1] - 2026-12-29

### Fixed
- The Health tab no longer marks a .NET app's thread pool `✗` for any queued work item: only while the pool starves, as its alerts judge it. The queue is still shown, and `get_health` says `over` by the same rule.

## [1.208.0] - 2026-12-29

### Changed
- The Health tab's cards share the whole width: as many side by side as fit, and no empty strip beside them. On a 170 column screen a third card fits in each row, a narrow terminal shows two, and with only a few apps their cards and charts get wider.

## [1.207.0] - 2026-12-29

### Added
- Apps that wait for others: `"waitFor": ["infra"]` on an app in the profile holds it until `infra` is up - its services healthy, its port listening - so an API no longer starts before its database answers. Its column says what it waits for (`◌ waiting for Infra · db starting`), `u` starts it anyway and `s` lets it go; when what it waits for fails, it doesn't start and the log says why. On the stack map (`K`) a waiting app's box is dashed and its line fills as each service gets healthy. README, "Apps that wait for others". Without `"waitFor"`, nothing changes.

## [1.206.0] - 2026-12-29

### Added
- Built-in dev services: `"services": ["seq", "azurite", "redis:6380"]` in the profile runs what your apps lean on in containers beside them, with no compose file to write - Seq, Azurite, the Aspire dashboard, SQL Server, Redis and Postgres. They are one **Dev services** column with each one's state, health and ports, stop when lazyrunner quits, and keep their data. Their ports are open to this computer only, and a name can say another port. Naming Seq or SQL Server accepts its licence terms: the trust question and `profile check` say so. README, "Built-in dev services". Without `"services"`, nothing changes.

### Fixed
- The README said that the apps after a compose app start once its database answers: they start at once, and it says so now.

## [1.205.2] - 2026-12-28

### Fixed
- The port map (`P`) no longer loses its last ports on a short screen without a word: the table follows the picked port and says how many more there are above and below.
- A long name in the requests' Endpoints tab ends in `…` instead of losing its last three characters at the edge.

## [1.205.1] - 2026-12-28

### Fixed
- Starting Claude Code, or any agent with lazyrunner's tools, no longer takes your keys before it does anything: it asks for the list of tools as it connects, and that looked like a call the agent made. Follow mode now starts with its first tool call (#128, thanks @ognjen004028).

## [1.205.0] - 2026-12-28

### Changed
- The three old computers have a name for the ports, too.

## [1.204.0] - 2026-12-28

### Changed
- The three old computers show only what they know: the flame chart's contour rises where a comparison got slower and falls where it got faster, and nothing is made up beside an audit's scan any more.

## [1.203.0] - 2026-12-28

### Added
- The three old computers see your requests as a field of load: thin lines where it's calm, double ones where it strains, and what happened then written over it.

## [1.202.0] - 2026-12-28

### Added
- The three old computers remember how fast each endpoint has been these ten minutes, and say when one drifts from it.

## [1.201.0] - 2026-12-28

### Added
- The three old computers say whether two worktrees are in step on a single request, or on a whole test suite.

## [1.200.1] - 2026-12-28

### Fixed
- Lint: a project whose lint command fails without listing any findings says `failed` and why, not `clean` - in the list, the heading, the log and what agents read (`get_status` and `get_lint_results` gain a `failed` count).

## [1.200.0] - 2026-12-28

### Added
- On the code map, the three old computers watch a change spread, a step at a time, to all it would affect.

## [1.199.0] - 2026-12-28

### Added
- The three old computers count down to the next recurring background job, and notice when a server's heart stops.

## [1.198.0] - 2026-12-28

### Added
- The three old computers build lint a wall: a slab for each project that shuts as it passes and breaks open on its errors.

## [1.197.0] - 2026-12-28

### Added
- The three old computers listen in: a followed request runs through the apps, a lane for each, from its first event to its last.

## [1.196.0] - 2026-12-28

### Added
- The three old computers test your endpoint's output: a burst's requests fly between two walls, and once it's over they approve it or they don't.

## [1.195.0] - 2026-12-28

### Added
- With the three old computers awake, comparing every endpoint shows how far apart the two worktrees are: a line for each, bent to how much longer it took on one side.

## [1.194.0] - 2026-12-28

### Added
- When an app crashes, the three old computers cut its lines on the map until it's back. One you stopped yourself keeps them.

## [1.193.0] - 2026-12-28

### Added
- The three old computers have found their big clock: it counts up what's under way, and says when that starts racing its usual time.

## [1.192.0] - 2026-12-28

### Added
- While the three old computers are awake, a .NET app's heap, threads, garbage collection and exceptions are signs of life too, and a card says so when its threads starve.

## [1.191.2] - 2026-12-28

### Fixed
- Newer versions of the packages lazyrunner is built with: `serde` 1.0.229 was withdrawn, `ureq` and `tokio` have fixes, and on Linux a message with an unknown field can no longer cut the notifications off (RUSTSEC-2026-0724). 34 packages fewer in all.

## [1.191.1] - 2026-12-28

### Fixed
- The selected row's colours read in every theme: a red status, a yellow warning or a green pass keeps its hue on the selection bar, darker or lighter where it used to vanish (Events, Requests, Tests, Migrations, Lint, the audit and every other list).
- A stack's frames no longer count as errors by a word in them: `errors.py` in a Python traceback's path, or an `ErrorHandler` in a Java one, made one exception several errors and problems.

## [1.191.0] - 2026-12-25

### Added
- Compose apps run with whatever container engine is there: `docker` on PATH as before, else `podman` (with Docker Compose), else a Docker inside a WSL distro, which gets the app's variables too.
- The startup checklist says which engine it found, whether it's running with the command that starts it when it isn't, and how much memory WSL may take. With no engine it says how to get a free one; lazyrunner installs nothing.

## [1.190.0] - 2026-12-25

### Added
- With `"logs": "lazyrunner"`, apps in any language can send their structured logs over OpenTelemetry (OTLP over HTTP), not only .NET apps that log to Seq: npm, Python, Go, Rust and Java apps, by the exporter among their own packages. They show in `V`, in the app's column, and for `get_events`.
- An ASP.NET app that exports its logs gets its requests in `H` from them, each with its own log lines.
- Only an app's logs are sent to lazyrunner, its spans and metrics go where they went, and an app that already says where its logs go keeps that. The startup checklist's `Logs` row says which apps send theirs, and which .NET apps need `openTelemetry` on for it.

### Fixed
- The receiver of OpenTelemetry spans takes at most 10 MB a request, and reads compressed ones and ones sent in chunks.

## [1.189.0] - 2026-12-25

### Added
- The migrations view (`M`) has a Python app's Alembic and Django migrations beside EF Core's: the same list, apply, migrate-to and questions. They're found by `alembic.ini` or `manage.py`, or named with `"migrations"` in the profile (#95).
- A move by Alembic or Django looks at the database first, and runs nothing when it has moved since you were asked (#95).
- An agent has to confirm every Alembic or Django move, forward ones too, and passwords in their output are hidden (#95).

## [1.188.0] - 2026-12-25

### Added
- The build map (`Alt+b`) shows Rust and Java builds too: a workspace's crates with their own times and the critical path, and the modules of a Gradle or Maven build (#95).
- It says what was up to date, and what a build that failed or was stopped didn't finish (#95).
- A build command of your own runs exactly as you wrote it; a build that doesn't say enough has no map rather than a wrong one (#95).

## [1.187.0] - 2026-12-24

### Added
- The code map (`K`, `Tab`) has Python, Go, Rust, Java and Kotlin too: projects, crates and modules, the modules or packages inside them, and what uses what, with the same cycles, `layers` rules, search and focus (#95).
- `get_dependencies` answers for them too, and says each project's language (#95).

### Changed
- The code map is read faster in a repo with many files, and stays out of virtualenvs and of what Cargo or Maven built (#95).

### Fixed
- A Java app with its own `gradlew` or `mvnw` is no longer told at startup that Gradle or Maven isn't installed (#108).

## [1.186.0] - 2026-12-24

### Added
- `A` scans Java apps too, with Maven or Gradle: the app's own build lists its packages and the newest releases, and osv-scanner (free, no account) finds the vulnerable ones. It sends the packages' names and versions to osv.dev (#108).
- Where no command can install a fix, the details say what to change by hand; an audit in the profile says it with `change` (#108).
- A Java package that can't be worked out, a build that fails or a lookup that broke off says `couldn't scan` and why, never that there's nothing (#108).

### Fixed
- A background lazyrunner, as an agent starts it, no longer opens a terminal window for each git it runs, taking the keyboard from what you were typing in.
- Versions ending in `.Final`, `.GA`, `.RELEASE`, `-jre` or `-android` count as releases, not as something before one (#108).

## [1.185.0] - 2026-12-24

### Added
- Java apps have their tests in `T`: Maven and Gradle, the project's own `mvnw` or `gradlew` first, all modules as one suite. Picked and failed tests, test watch and "affected" work as for the other languages (#108).
- A Maven or Gradle run in which a module didn't compile or wasn't reached is never green, and says which module or line it was (#108).
- `"tests"` of an app: `results` can name several places, and every module's folder with `**/` (#108).

### Fixed
- An app that logs a call answered with `500 Internal Server Error`, or a query of a table named `errors`, no longer has that line counted as its own error, unless it logs it as one (#94).
- A Python app with a `uv.lock` no longer makes its profile read as changed because of the audit its preset gives it (#93).

## [1.184.0] - 2026-12-24

### Added
- The stack map (`K`) shows the calls Python, Go, Rust and Java apps make to the other apps, read from their HTTP client's own log: httpx, requests, slog, zap, resty, tracing, ureq, RestTemplate, WebClient, java.net.http, OkHttp, Feign and Quarkus. A time the client doesn't log is left out, never guessed (#94).
- It draws their line to the database when their dependency files name a driver, with the commands a minute once the app logs its SQL (#94).
- An app's start sheet says what turns on the log of a client or SQL library that's silent; lazyrunner doesn't set it for you (#94).
- `"calls"` and `"database"` in the profile, for a client, a driver or a log format of your own (#94).

## [1.183.0] - 2026-12-24

### Added
- The audit (`A`) covers Python, Go and Rust apps too: their vulnerable and outdated packages, from pip-audit or uv, govulncheck and cargo audit, with the fix installed after a yes. Nothing is scanned until you ask (#93).
- For a Go app, the vulnerabilities its code really calls come first, with where they're called from (#93).
- A profile's `"audit"` says how any other command app's packages are listed and fixed (#93).

### Changed
- A severity the tool doesn't give is shown as unknown, never guessed (#93).

### Fixed
- An app that couldn't be scanned, or not all of it, no longer reads as "up to date" or "nothing high or critical" - .NET and npm apps too; a missing tool is named, with how to get it (#93).

## [1.182.0] - 2026-12-24

### Added
- Python, Go and Rust apps' tests are in the tests view (`T`): run them all, one or the failed ones, watch them, see a failure's likely cause, and compare them with another worktree. An agent's test tools have them too (#91).
- Any command app can say how its tests run with `"tests"` in the profile, when they write JUnit XML or print what `go test -json` or `cargo test` does (#91).
- A Rust app's tests also run while the app does: Windows won't let cargo replace a program that runs, so they build in a folder of their own until it stops (#91).

### Fixed
- A test run that broke off or didn't build is never shown as passed, not after a restart either, nor when its failed tests pass again (#91).
- A .NET results file with elements nested without end closed lazyrunner.

## [1.181.0] - 2026-12-24

### Added
- `H` lists the requests of Python, Go, Rust, Java and command apps too, read from the lines their servers print: uvicorn, gunicorn, Django, Flask, gin, slog, tower-http, actix and Reactor Netty are known, and `"requests"` in the profile teaches it another format. They count in the endpoints, the heat map, the Health tab, the stack map and an agent's `get_requests`. The README says which servers need their access log switched on (#91).
- A request whose line doesn't say how long it took (uvicorn's, Django's) shows `-` and stays out of the averages and percentiles, instead of counting as 0 ms (#91).

## [1.180.0] - 2026-12-23

### Added
- Python, Go, Rust and Java are app types: `"type": "python"` is short for a command app with that language's preset, and everything you set yourself still wins. Profiles that name the preset work as before (#108).
- `profile init` writes these types, `profile check` and the start sheet suggest them, and the settings editor has a picker for the language (#108).
- `get_status` and a bug report say a command app's language (#108).

### Fixed
- An app that listens on `127.0.0.1` only, uvicorn's default, showed as answering two seconds slower than it does.

## [1.179.0] - 2026-12-23

### Added
- `V`: the structured events the .NET apps sent, each with its properties, as a screen of their own - in the bar while the profile has `"logs": "lazyrunner"`. `v` narrows to a level and those above it, `a` to an app, and `/` filters by words and properties: `StatusCode=500`, `SourceContext~Orders`, `Region!=EU`.
- An event's details: its message, its properties and its exception. `]` `[` pick a property, `Enter` narrows to its value and `x` leaves it out.
- `f` follows an event's request: only its events, from the first on, with those of the apps it called. `V` on a request in `H` does the same, and `r` goes from an event to its request.
- An agent's `get_events` narrows the same way: by app, level, filter, time and request. Passwords, tokens and what else looks like a secret come to it masked.

### Fixed
- Stopping an app could reset another app's connection to lazyrunner, where its structured logs and traces come in, so some could come late or get lost.

## [1.178.0] - 2026-12-23

### Added
- `C` on a suite in `T` runs it here and in another worktree, there by the lazyrunner open in it, and lists only what differs: the tests that pass in one and fail in the other, those only one has, and those that took more than twice as long. `Enter` puts a test's two results side by side, and `Esc` stops both (#118).
- An agent's `compare` does the same with a `suite` from `list_tests`.

### Fixed
- A .NET suite whose test host crashed without a failed test counted as passed in `T`. It's an error now, and says why.
- Stopping a build or a test run in one worktree could break off a .NET build in another one, with "0 errors": they shared one C# compiler. Each worktree's builds have their own now.

## [1.177.0] - 2026-12-23

### Added
- `C` on the endpoints in `H` compares every endpoint with another worktree: each GET endpoint the apps served in this run is sent to both, and those that differ are listed, the worst first - another status, no answer, another body, or the same answer much slower. `Enter` compares one in full, and `C` shows the results again later. Endpoints of other methods are listed apart and only sent one by one, each asked about first (#118).
- An agent's `compare` does the same with `"endpoints": true`.

## [1.176.0] - 2026-12-23

### Added
- A burst of one request (#121): `b` on a request in `H` sends it many times over, several at once, to its app on this machine - 200 requests, 10 at once, unless the form says otherwise, or for a number of seconds, with a ramp-up. It shows requests a second, p50, p95 and p99, the answers by status, a histogram, and the app's CPU, memory and thread pool as it runs. `Esc` stops it at once; at most 10 000 requests or 60 s.
- Its verdict in one line, like `p95 182 ms · 12% faster than the baseline`: against the endpoint's last burst and the baseline `m` marks, both kept per worktree, or with `C` against the same burst in another worktree's app.
- GET and HEAD start at once; any other method is asked about first, naming how often it's sent. Answers that turn to 401 or 403 midway are said.
- Agents have it as `burst`, with `headers` and `body` as in `replay_request`: neither reaches lazyrunner's screen or log.

### Changed
- `b` in `H` starts a burst; it no longer builds the focused app from there. It still does from the columns.

### Fixed
- Sending a request again, sending one from the spec tab, and comparing no longer count the 2 seconds Windows takes to find out that an app listens on 127.0.0.1 only.
- An agent pressing keys can't answer the question before a request that changes data is sent: it has to ask you first.

## [1.175.0] - 2026-12-22

### Added
- Comparing a request with another worktree (#118): `C` on a request in `H` sends it to this worktree's app, then to the same app in another worktree that has a lazyrunner open, and shows where the two answers differ - status, headers and JSON fields, with how long each took. It asks which worktree when there's more than one. `j` `k` choose a difference and show it in full, `n` `N` go from one to the next, `Tab` shows the two bodies, `y` copies the comparison and `.` sends it again.
- What differs every time isn't a difference: moments a few minutes apart, trace ids, the worktrees' own ports and cookies are listed as ignored. `compareIgnore` in the project's file adds paths of your own, like `$.etag` or `$.items[*].version`.
- A request that isn't a GET, HEAD or OPTIONS is asked about first, since it writes in both worktrees; the question names the database when both use the same one. The app's log keeps no headers or body, so it goes with those it was last sent with from the spec tab, and otherwise without. Secrets are masked in what's shown and copied.
- Agents have it as `compare`, with `headers` and `body` as in `replay_request`: neither reaches lazyrunner's screen or log.

## [1.174.1] - 2026-12-22

### Fixed
- On Linux an app's memory was counted once for each of its threads, so a 200 MB app could read as 7 GB and set off memory alerts, and its CPU read up to twice what it was. Threads are no longer counted as processes.

## [1.174.0] - 2026-12-22

### Added
- Lint in the durations (`D`): how long each project takes to lint, against its usual, and its log line says when it was notably off. Only a run of the whole project counts (#125, thanks @ognjen004028)
- What keeps projects from linting - a missing plugin, no `node_modules` - is said in Problems (`E`) too, each cause once with how many projects it stops (#125)
- An Angular workspace without Nx lints through `ng lint`, one project each, when their lint builder is `@angular-eslint/builder`; a project without that target doesn't lint any more (#125)
- A baseline for .NET: `s` on a solution in Lint, or `run_lint` with `suppress`, lets its errors be for now and only new ones count. `dotnet format` has no suppressions file, so it's lazyrunner's own, kept per checkout - CI doesn't know it (#125)
- The README has new screenshots, the heatmap's among them, and three more recordings: the code, the apps as they run, and making it yours

## [1.173.0] - 2026-12-22

### Added
- The requests heatmap (#122): a fourth tab in `H` that shows when an endpoint went wrong. A row per endpoint, the busiest first, and a column for every 10 s of the last 10 minutes; `+` `-` zoom from 1 s to 1 minute a column. A cell is its endpoint's p95; `v` switches to the error rate and to how many requests. The apps' starts and restarts, builds, branch and worktree switches and Health alerts are marked on the time axis, so a slow column lines up with its cause. `h` `j` `k` `l` or a click move over the cells, and the lines under the grid say the cell's numbers and what happened then. `Enter`, or a double click, lists the cell's requests and `h` there comes back; `s` sorts by the busiest, the worst p95 or the most errors, `y` copies the grid as a text table. The shades read in greyscale and without colours too. The grid develops as it opens, a new cell fades in and one that gets a 5xx flares - none of it with reduced motion.
- `get_view` with `view: "heatmap"` gives an agent the grid as a matrix: the 40 worst endpoints by p95, or by `kind` their `errors` rate or `count`, with what happened in that time.

## [1.172.0] - 2026-12-22

### Changed
- Lint is a screen in the bar at the top, between Audit and Tests, rather than a box over the columns (#125, thanks @ognjen004028). `I`, or a click on its name, goes there from any other screen, on the app that one is looking at; `Ctrl+O` and `Alt+←` / `Alt+→` remember it. It uses the whole terminal, `/` filters its projects, rules or findings, `y` copies the picked row, and a click picks one (a double click opens its findings).
- In the audit, installing many fixes together is `Alt+m`: `I` goes to Lint from there too.

### Fixed
- The Lint view no longer says `clean` when nothing could lint, nor `No findings` under why a project can't.

## [1.171.0] - 2026-12-22

### Added
- Lint for .NET apps through `dotnet format` (#125, thanks @ognjen004028). An app with an `.editorconfig` beside its project, or in a folder above it in the repo, lints as part of its solution - one project in the Lint view and for an agent, however many of your apps it holds - with `dotnet format --verify-no-changes`: formatting, code style (`IDE…`) and the analyzer rules the `.editorconfig` turns on. `f` (`fix: true`) runs `dotnet format`, then checks again: the result names the files it changed and is what it couldn't fix. `c`, `affected` and `files` lint only the changed files, each in the solution that has its project; more of them than one `dotnet format` takes lint the whole solution, and are never fixed. A solution that doesn't load well says some of it may not have been checked. `dotnet format` keeps no suppressions, so `suppress` leaves .NET out. The profile's `"lint"` works for a .NET app too: `false`, or a `run` of its own.

### Fixed
- `c` in the Lint view and `affected` see changed files with letters like `ž` in their names.

## [1.170.0] - 2026-12-22

### Added
- Lint settings in the profile (#125, thanks @ognjen004028). An app's `"lint"` is `false` to leave it out, or its own command and variables: `{ "run": "npm run lint -- --format json", "env": { "CI": "true" } }`; a command app lints with a `run`. The profile's top-level `"lint"` names folders that aren't apps - `[{ "key": "e2e", "dir": "tests/e2e" }]` - each a project like the others in the Lint view and for an agent. Without a `run` a folder lints with ESLint itself, from its node_modules or a parent folder's, and is fixed and suppressed like the rest. A `run` that asks for ESLint's JSON (`--format json`) is told where to write it, so its findings come back; any other only passes or fails, and `files` doesn't narrow either.

### Changed
- An Nx run that fails to start says why (`Failed to load 1 default Nx plugin(s)`) rather than its last line.

## [1.169.1] - 2026-12-22

### Fixed
- Suppressing lint errors of an app in the repo's own folder (`"dir": "."`) works (#125): it wrote nothing and said it had, and the suppressions already in `eslint-suppressions.json` were ignored, so those errors kept counting. What a suppress run says now counts the errors it did suppress.

## [1.169.0] - 2026-12-22

### Added
- Lint fixes and a baseline (#125, thanks @ognjen004028), each after a yes that says what it changes: the projects, how many findings by the last run, the files with uncommitted changes a fix may rewrite, and that what watches them rebuilds. `f` in the Lint view - `fix: true` for an agent's `run_lint` - runs ESLint's `--fix`, and the result names the files it changed. `s` - `suppress`, `"all"` or a list of rules - lets the errors there are now be, in ESLint's own `eslint-suppressions.json`; on the Rules tab it's the picked rule's, in every project. `p` - `prune_suppressions` - drops what's allowed but gone. Suppressed errors are counted apart from new ones in the view, the log, `get_status` and `get_lint_results`, whose `new_only` leaves them out, and a finding whose file changed since it was linted is `stale`. lazyrunner reads and writes the file itself, as Nx's lint executor (22.7) doesn't: a CI gate on new errors has to run ESLint directly, from the same folder.

### Changed
- `errors` in `get_lint_results`, `get_status` and the lint event counts the suppressed ones too; `new` and `suppressed` split it.

## [1.168.0] - 2026-12-21

### Added
- Lint only what changed (#125, thanks @ognjen004028). `run_lint`'s `files` lints just those files, each in the project whose folder it's deepest in, through its lint target (`--lintFilePatterns`) or ESLint: what they find replaces what those files had in the project's last result, and the rest of it stays, with a note saying so. A file no project owns, one ESLint doesn't read or one that isn't there is left out and named. `affected: true` lints the projects with a file changed since `base` - the default branch unless named - up to `head`, or without one the working tree, uncommitted changes and new files included. `c` in the Lint view lints the projects changed since the default branch.

## [1.167.0] - 2026-12-21

### Added
- The Lint view (#125, thanks @ognjen004028): `I` shows what lint found. Projects: a row per project that lints - a spinner while it lints, its errors, warnings and how many `--fix` clears, `clean`, or `can't lint` and why - and when it last linted, under a line that totals them; `Tab` Rules: each rule with its findings across the projects, the most first. `Enter` lists the picked project's or rule's findings by file and line (a project that can't lint: its setup errors with their hints), `o` opens the picked one in your editor at its line and column; `r` lints the picked project, `R` every one. Following an agent, `run_lint` opens the view on the project it lints and `get_lint_results` on the findings it reads. The one-hand key preset leaves `I` unbound - the palette has it.

## [1.166.0] - 2026-12-21

### Added
- Lint through MCP (#125, thanks @ognjen004028): `run_lint` runs ESLint on every npm app that lints, on one app, or on some of its Nx projects - through their `lint` target, with ESLint's JSON - one after another in one run that takes a slot at the run gate like a build. `get_lint_results` answers each project's status, errors, warnings and how many `--fix` clears, the rules' tallies, and with a filter (`project`, `file`, `rule`, `errors_only`, `fixable`) the findings, 200 at a time; `group_by` counts them by rule, file or project. A project that can't lint is a setup error said once with the projects it stops and a hint - a lint executor that isn't installed (`@nx/linter:eslint` names `@nx/eslint:lint`), an ESLint plugin or shared config that isn't, ESLint 9 with no flat config, no `node_modules`, a file outside the tsconfigs its parser uses - instead of a wall of output. `wait` for `lint_done`, `stop_lint`, and `get_status` says what the last results found under `lint`. A Lint view, linting what changed, `fix` and ESLint's suppressions come next.

## [1.165.2] - 2026-12-21

### Fixed
- Two tests failed when the machine was busy: the jobs trigger test took the first event it got for the dashboard's answer, and the live log level test read a fresh ten minutes on an older clock, so it showed 11m. They now wait for their own answer and read the countdown on the clock it started on.

## [1.165.1] - 2026-12-18

### Fixed
- Following an agent that reads, checks or applies migrations, the migrations view stayed on its first context. It now selects the context the agent's call names - by its key or name - keeping the migration picked in it when it's the one already selected, and dropping a `/` filter that hides it. A call that names no context leaves the view where it is, or opens it where `M` does.

## [1.165.0] - 2026-12-18

### Added
- One test class at a time: `c` in the tests view's test picker (`l`) runs every test in the picked test's class, in one run of its suite, and their results join the suite's as one test's do. Agents get the same with `run_tests`'s `class` - a class's or a namespace's full name, with its suite - so a quick repro no longer needs `dotnet test --filter`. .NET runs it with `FullyQualifiedName~` and the class's name and a dot, so `CartTests` doesn't take `CartTestsSlow`; jest and vitest with a name prefix.

## [1.164.0] - 2026-12-17

### Added
- Requests from the apps' structured logs: with `"logs": "lazyrunner"`, an app that sends its events to lazyrunner gets its requests in the Requests view (`H`) from them, exactly - method, path, status and time from Serilog's request logging or ASP.NET's own request events, and its log lines and database commands from the events that share its RequestId, placed by their own time. A request seen both on the console and as an event shows once. An app that logs only to Seq no longer needs `--Seq:ApiKey=` to show its requests. `get_requests` and `get_request` say where each request came from.

## [1.163.1] - 2026-12-17

### Fixed
- The log receiver closed a connection it refused - a batch too big, or without its length - with the app's data still unread, which on Windows resets it, so the app could lose the answer. It now reads what's left, bounded, before closing.

## [1.163.0] - 2026-12-15

### Added
- lazyrunner receives the apps' structured logs, as a Seq on localhost would: with `"logs": "lazyrunner"` in the profile, each .NET app whose projects reference Serilog.Sinks.Seq starts pointed at a free local port of lazyrunner's (never 5341), and its events show in its column as its console would print them - also for apps that log only to Seq and print nothing. An app whose own args or env set a Seq key keeps that choice, nothing is written to its settings or secrets, and without the key the apps start exactly as before. `get_status` and the startup checklist say what it receives.

## [1.162.2] - 2026-12-15

### Fixed
- While following an agent, the keys row's `F` pulsed between magenta and dark magenta, nearly alike in many themes. It now glows and fades all but into the panel and back, its letter fading the other way, so it's plain to see (#124).

## [1.162.1] - 2026-12-15

### Changed
- Following an agent shows plainly that the keys are its (#124, thanks @ognjen004028): the keys row's `F` pulses while you follow, and a key you press meanwhile shakes the keys row and flashes it purple, so it's clear `F` gives the keys back. With reduced motion the `F` stays still and the row turns purple without blinking.

## [1.162.0] - 2026-12-10

### Added
- .NET runtime health (#119): lazyrunner reads each running .NET app's runtime counters itself - over the runtime's own diagnostics channel, no extra tool - and the Health tab shows them per app: time in GC, collections, heap size, allocation rate, thread pool threads and queue, exceptions and lock contention, drawn in as they arrive. It warns about thread pool starvation, a long time in GC, a heap that keeps growing (a leak suspect) and a burst of exceptions; their targets can be set in the profile. Agents get the readings in `get_status` and `get_health`, and can `wait` for a `runtime_alert`.

## [1.161.2] - 2026-12-10

### Fixed
- A client that only watches - one whose calls ask not to be followed, such as a dashboard reading lazyrunner every half minute - still never starts follow mode or takes the lead by itself, but once you hand it the lead with `F` its calls move the screen like an agent's; before, picking it showed nothing.

## [1.161.1] - 2026-12-10

### Fixed
- A crash or power cut at the wrong moment could leave the registry of open lazyrunners zeroed, and from then on no lazyrunner could register: agents were told lazyrunner wasn't open, and the headless one they started timed out. Shared files are now on the disk before they replace the old ones, and a registry that isn't readable JSON is set aside as `instances.json.broken` and started again.

## [1.161.0] - 2026-12-10

### Added
- Background jobs: an app that uses Hangfire with SQL Server storage is found by itself, and `Alt+j` shows its jobs - recurring ones with their schedule in words (`weekdays at 02:00`) and a countdown burning down like a fuse, processing ones with marching ants, failed ones with their exception (`Enter`) and the log at that moment (`o`), scheduled and enqueued per queue, and the servers with their heartbeat. `t` triggers a recurring job and `r` requeues a failed one through the app's own Hangfire dashboard, after a yes - a pulse runs to the app's column as it goes; lazyrunner only reads Hangfire's tables, never writes them. A job that fails while you're elsewhere raises a `jobs 2 failed` chip in the panel, and agents read it all with `get_view jobs` (#120).

## [1.160.0] - 2026-12-10

### Added
- Branches and pull requests: `Tab` in the worktree list (`Alt+w`) shows every branch - where it's checked out, a bar of how far it's ahead of and behind the default branch (growing out from the centre as the tab opens), its upstream and last commit - and, when `gh` is installed and signed in, its open pull request with a dot for its checks (green, red, or amber pulsing while they run). `Enter` switches this checkout to it after a yes, naming the apps that rebuild; it's refused while the branch is checked out in another worktree (and offers to go there), with changed files here, or while an agent works here. `n` opens a new worktree for it, `o` its pull request, and agents read it all with `get_view branches` (#36).

## [1.159.0] - 2026-12-09

### Added
- A database per worktree: when two worktrees' apps use the same database, the worktree list says so (`shares Shop with main`, and `migrations differ` when their migrations do), the checklist warns, and applying migrations there asks first. `c` in the worktree list - or the new-worktree form, the palette, or an agent's `run_action` - copies the database for that worktree (SQL Server), its progress filling the row and settling into a `⧉ copy` chip; its apps use the copy until `Use main's database again`, and removing the worktree offers to drop it. The profile's `worktreeEnv` sets variables only in worktrees, for every app or one (`{"*": {"Jobs__Enabled": "false"}}`, with `{slot}` and `{worktree}`) (#36).

## [1.158.0] - 2026-12-09

### Added
- Agents work together: builds and test runs across every open lazyrunner share a gate (`parallelRuns`, 2), and one that waits says who it's queued behind (`queued behind fix-login (claude-code)`), the column's top rule pulsing when its turn comes. Follow mode follows one agent and `F` hands the lead to the next; the others' calls never move the screen. `get_test_results` and `wait` answer the caller's own run (`run`: `mine`, `latest` or an id; `who`). Each agent that calls gets a chip in the panel - its last call, a dot that pulses while it works, its calls in an overlay - and the worktree list shows what each agent is doing (`testing 41/120`) and the gate. Starting a stack that would leave less free memory than `memoryFloorGb` (2 GB), estimated from each app's last peak, asks first; removing or leaving a worktree an agent works in asks first too (#36).

## [1.157.0] - 2026-12-09

### Added
- Two worktrees' stacks run at once: a linked worktree takes a slot (`worktreeSlots`, 3) - its own host, `wt1.localhost`, and its apps' ports moved by 100 (`:5000` becomes `:5100`, the column's port chip rolling over to it). .NET apps get `--urls`, Angular and Vite dev servers `--port`, Next `-p`, CRA `PORT`, command apps `{port}` and the new `{host}`; an app whose port can't move doesn't start there, and the checklist says why. The calls between the apps follow: settings naming another app become variables, lazyrunner's .NET hosting startup moves `IHttpClientFactory` calls and shows the app's CORS the main checkout's origins, the Node hook moves the dev server's own calls and the browser script a page's `fetch`, XHR, WebSocket and EventSource. Each slot's cookies are its own; a sign-in through an identity provider needs its redirect registered, which the checklist names (#36).

## [1.156.0] - 2026-12-09

### Added
- Agents get a lazyrunner of their own: every MCP tool takes `wt`, the agent's folder, so subagents sharing one server reach the lazyrunner of the worktree they edit, and when none runs there (a trusted profile) the MCP starts a headless one - its apps stopped until asked - that quits after `headlessIdleMinutes` (10) without calls or when its worktree is removed; `lazyrunner release` stops one sooner. The log names each call's agent and worktree (`▸ claude-code · fix-login: build Orders`, with `LAZYRUNNER_AGENT` as a label), confirm tokens hold for that agent only, and `get_status` says which lazyrunner answered. `lazyrunner` started in that worktree, or `Enter` on its row in the worktree list, takes the headless one over with its apps still running (#36).

## [1.155.0] - 2026-12-08

### Added
- One lazyrunner per worktree: lazyrunner started in another worktree of the repo opens beside the one already running instead of switching it, and the MCP, `stop`, `restart`, `do` and `settings` reach the one whose checkout holds their folder. Each worktree keeps its own runs, builds, test history, session, log levels, faults and migrations state (the main checkout's stays where it was), a worktree whose profile is the same as one you trusted needs no second yes, and settings written by several lazyrunners no longer lose each other's changes. A port held by another worktree's app says so (`Orders runs in worktree fix-login`) and is never offered for adoption; the worktree list shows each other lazyrunner's apps as dots (`●●○`), and a newer lazyrunner open elsewhere shows `restart to update` (#36).

## [1.154.0] - 2026-12-08

### Added
- `n` in the worktree list (`Alt+w`) creates one: a branch - local, remote, new, or `#123` for a pull request through `gh` - and a folder beside the repo, then checklist rows run `git worktree add`, bring your local changes over as a patch (they stay changes there), copy the ignored files the profile's new `"worktreeFiles"` names (`.env*`, local appsettings and environments by default), run the installs and switch lazyrunner there. A branch already checked out in another worktree offers that worktree or a `-2` branch. Below `diskFloorGb` (15 GB) free it's refused, and the free space turns amber. `Del` removes a worktree after a yes - its build output goes with it - and `--force` only after a second yes once git refuses (#36).

## [1.153.0] - 2026-12-08

### Added
- `Alt+w` lists every worktree of the repo - its branch, uncommitted changes (`●3`), ahead/behind its upstream, last commit, size and the free space on the volume, read in the background, each in a colour of its own - and `Enter` switches lazyrunner to one; `/` filters, `y` copies its path, `r` reads again. The columns wipe in and the rule flashes the new name after a switch, and a linked worktree's rule wears its colour. `get_view worktrees` gives agents the same list (#36).

## [1.152.1] - 2026-12-08

### Fixed
- An agent working in a checkout of its own inside the repo - a Claude Code worktree in `.claude/worktrees` - is refused with `wrong_repo`, naming that checkout, instead of lazyrunner building and testing the outer one, which never saw its edits; restart on code change ignores files saved in such a checkout too (#36).

## [1.152.0] - 2026-12-08

### Added
- An app already running outside lazyrunner - debugged in Visual Studio, started in a terminal - is offered for adoption instead of a kill when its process runs from this repo: `a adopts · ! kills`. An adopted column is dashed with an `ext` chip and shows its probe, CPU and memory, or tails the file its profile names (`"logFile"`); `s` lets it go and it runs on; once it exits it says `gone` and `u` starts it here. The port map offers `a` on such a row too (#52).

## [1.151.1] - 2026-12-08

### Security
- serde_json is now 1.0.157, which fixes RUSTSEC-2026-0649, RUSTSEC-2026-0650 and RUSTSEC-2026-0659; pin-project-lite moves off a yanked version.

## [1.151.0] - 2026-12-08

### Added
- One more word, typed whole, dives into the network.

## [1.150.2] - 2026-12-08

### Fixed
- Picking a theme with `t` keeps the screen you're on beside the picker - any screen, and that mode too - instead of going back to the three columns; Esc leaves you where you were.

## [1.150.1] - 2026-12-08

### Fixed
- On the code map, an edge label with wide characters no longer pushes the boxes and lines after it out of their columns.

## [1.150.0] - 2026-12-08

### Added
- One more word, typed whole, measures how far you have drifted.

## [1.149.0] - 2026-12-08

### Changed
- In that mode, the settings are the operational parameters.

## [1.148.0] - 2026-12-08

### Changed
- In that mode, the panes record, and what goes wrong is marked in the gutter.

## [1.147.0] - 2026-12-08

### Changed
- In that mode, a build fills its entry plugs, and the longest chain is the activity limit.

## [1.146.0] - 2026-12-07

### Changed
- In that mode, a change of screen switches feeds.

## [1.145.0] - 2026-12-07

### Changed
- Durations count what's under way - a build, an app starting, npm ci or install, a test suite, a task - up against its usual: `◉ running 12s · usual 9s`.

## [1.144.0] - 2026-12-07

### Changed
- The Health tab's side panel shows an app's alerts before its slowest endpoints, so a short screen no longer cuts them off.

## [1.143.0] - 2026-12-07

### Changed
- In that mode, the levels are gauged, the lift is a danger, the reserves and the living are measured, the polluted are named, time runs, and the lost are missing.

## [1.142.0] - 2026-12-07

### Changed
- In that mode, the schematic lights its path and the heat is analysed.

## [1.141.1] - 2026-12-07

### Fixed
- The README's Scripts section says a script that only reads in the background, like a dashboard, sends `"follow": false` beside `"op"`, so the screen doesn't follow its calls.

## [1.141.0] - 2026-12-07

### Changed
- In that mode, the scan reads blood types, and experiments are marked.

## [1.140.0] - 2026-12-07

### Changed
- In that mode, the data banks keep their own records.

## [1.139.0] - 2026-12-07

### Added
- Three more Evangelion themes: `asuka` (Unit-02 red), `rei` (a light one) and `misato` (red and gold on indigo) - and one more for those who know where to look.

## [1.138.0] - 2026-12-07

### Changed
- The three old computers, and what they leave on the rest of the screen, wear your theme's colours instead of their own.

## [1.137.1] - 2026-12-07

### Fixed
- "The port snapshot didn't come back" is logged once per stall, not every 10 seconds, until one comes back.
- The README says what `{"state": true}` answers, and that away means the git tool holds the terminal, not that you're away.

## [1.137.0] - 2026-12-07

### Added
- A request that needs confirming is refused with a prompt that says what it would do, and a token: the same request with `"confirm": "<token>"` goes ahead, once, within a minute, for that op and its arguments only. `"confirm": true` works as before; `lazyrunner do` prints the prompt and the `--confirm` to go ahead with.

## [1.136.0] - 2026-12-07

### Added
- `lazyrunner do <action>` runs one of the open lazyrunner's actions from a script, a shortcut or a button; without an action it lists them. `--app` picks the app, `--confirm` goes ahead with one that needs confirming, `--json` prints the answer as it came. Exit codes: 0 done, 1 refused, 3 no lazyrunner open, 4 needs confirming first.

## [1.135.0] - 2026-12-07

### Added
- A `run` action for `run_action`: it restarts the apps when any of them runs, else starts them all.

## [1.134.0] - 2026-12-04

### Added
- `summary` answers what a glance needs in one go: each app's state in a word, its port and errors, the tests' totals, the build under way and how the last one went, the last 5 minutes' requests (count, server errors, p95, the slowest endpoint), pending migrations and the branch. Asking it every few seconds starts no following.

## [1.133.0] - 2026-12-04

### Added
- A hook gets what happened as one JSON object in `LAZYRUNNER_PAYLOAD`: a failed build's first error (file, line, text) and how long it took, the first failed tests, a crashed app's exit code and last error line, a task's time and why it failed, the migrations' context and database.

## [1.132.0] - 2026-12-04

### Added
- `timeline` with `"format": "json"` gives its lines as objects - `age_ms`, `app`, `level`, `text` - with no colours or blank lines, and `min_level` narrows the timeline in either form.

## [1.131.0] - 2026-12-04

### Added
- `watch` on the control channel keeps the connection open: first the state of what it watches, then a JSON line per change - an app's state, a build starting and ending (with its first error's file and line), a test run, the apps' output lines (`min_level` and up, no colours), each request served, the branch and its ticket number - and `bye` when lazyrunner quits. A watch never starts following, and nothing is worked out while nobody watches.

## [1.130.0] - 2026-12-04

### Added
- The rest of the rooms learn the three old computers' ways as well.

## [1.129.2] - 2026-12-04

### Fixed
- Once the three old computers are awake, they stay awake everywhere: the tests always come up on their side, even after you stepped back to the columns.
- Their waves follow the traffic: each app's grows taller and tighter the more requests it serves, and swells as each one passes.

## [1.129.1] - 2026-12-04

### Fixed
- A screen with little on it, such as Problems with nothing to show, keeps the panel at the bottom instead of pulling it up under its last row.
- The three old computers let every other key through to where it belongs, and their own key answers on every screen.

## [1.129.0] - 2026-12-04

### Added
- While the three old computers are awake, the rooms you visit most learn their ways too.

## [1.128.2] - 2026-12-04

### Fixed
- A tool that only watches lazyrunner - a dashboard polling its status every few seconds - can send `"follow": false` with its calls, and the screen no longer follows it: it never takes your keys or jumps to the timeline it reads.
- The three old computers answer even while you follow an agent.

## [1.128.1] - 2026-12-04

### Fixed
- The theme picker's Dark, Light, Custom dark and Custom light headings can be picked and folded like the groups on every other screen: Enter, Space or a click folds or opens one, `Alt+z` folds or opens them all (plain `z` still types into the filter), a folded heading shows how many themes it holds, and the folds stay when the picker opens again (#117, thanks @ognjen004028)

## [1.128.0] - 2026-12-04

### Added
- When the three old computers are awake, the rest of the place remembers what it is.

## [1.127.2] - 2026-12-03

### Fixed
- The three old computers stand as they should again: their old shapes, joined to one another, the word between them, drawn in clean lines.
- A disagreement creeps in from a far corner.
- The other side keeps all three arms, slanted, even an empty one; the busiest takes the most room, and each scrolls on its own (`PgUp` `PgDn` `g` `G`, or the wheel).
- It says what `r` will run, and its rings pulse brighter as the wave goes by.

## [1.127.1] - 2026-12-02

### Fixed
- The three old computers no longer paint the empty space: your terminal's own background shows round them.
- They keep up on a big project: what they know is worked out again only when something changes, so every frame stays quick.
- Picking one doesn't lift it any more; its edge brightens instead.

### Changed
- The three are the same size, set out mirror-wise round the hub, with one clean edge each; four to six apps follow the same rule.
- No more block lettering: names are plain bold text, spaced out.
- A disagreement spreads as one patch from a side or a corner, and the name on it stays readable.
- The other side says what's running now and how far the run is, gives each row its state, counts and time, tells a running bar from a finished one, boxes the failures, and scrolls a long arm with how many more are above or below.

## [1.127.0] - 2026-12-02

### Added
- Three old computers, one question, `Alt+3`. They don't always agree.

## [1.126.0] - 2026-12-02

### Added
- Your own keys: `keys.json` beside `lazyrunner.config.json` maps an action's id (`start`, `restart-all`, `palette`, `jump-back`, `task:<key>`, `setting:<key>` - `list_actions` names them all) to a key or a list of keys, on top of a preset. A key you give one action is taken away from the one that had it by default; an action given `[]` has no key and is found in the palette. An unknown action or key is said once in the log and kept in the file as it was (#88).
- Presets: `"preset": "default"` (vim and lazygit as they are today), `"vim"` (`Ctrl+O` / `Alt+i` jump back and forward, `:` the palette, `Ctrl+W` the layouts, `Alt+t` the timeline), `"lazygit"` (`e` opens the focused app in the editor) and `"minimal"` (only the everyday actions keep a key, all within the left hand's reach; the rest are in the palette). Your own keys stay on top of whichever you pick (#88).
- The key editor: `,` then `K`, the settings editor's third tab, **Keys**. Every action with its keys, `●` yours and `◦` the preset's; `Enter` listens for the new key (`press a key…`, 5 s), `a` adds a second one, `Del` unbinds, `r` puts the preset's back, `R` all of them, `u` undoes, `/` filters and `p` previews the next preset - what changes, which of yours it keeps, which of its keys are taken here - before `Enter` takes it. A key another action has says `conflicts with …` (`Enter` swaps them, `Esc` picks another); one the terminal, tmux, Zellij, VS Code or the OS takes first says so before it's kept, and once kept it isn't asked about again (`"acknowledged"` in the file). Each change saves at once (#88).
- Clash warnings: lazyrunner tells Windows Terminal, VS Code's terminal, tmux, Zellij and the terminals that make `Alt+←` a word jump apart from the environment, and knows the OS's keys (`Alt+Tab`, `Alt+F4`, every `Win` combination). A key taken where you run it shows `⚠` in the editor; one taken in a terminal you aren't in says `elsewhere` (#88).
- Motion in the editor: the listening keycap breathes, a conflicting row nudges, a saved row flashes green and a new preset's keys roll in row by row - every frame, and none of it with reduced motion. With Nerd Font icons the Keys tab has a keyboard icon and a clash its warning sign (#88).

### Changed
- The hints under the header, `?`, the command palette, the `x` menu and the screens' bar show your keys, and the main screen runs every key through the keymap; an action with more than one key says `also …` in `?` and the palette, and one with none drops out of the hints. Text typed into a prompt, a filter or a search stays text whatever the keys (#88).
- `?` marks a default key that's taken where lazyrunner runs (`⚠ Alt+← is the terminal's here - Ctrl+O does the same`) and names the key that does the same, or the palette (#88).
- `list_actions` gives each action its `id` and all its `keys`, and `run_action` takes a key or an id; `press_keys` asks first for a key whose action does, whatever it's bound to (#88).
- `Ctrl+R` reads `keys.json` again with the settings and themes (#88).

### Fixed
- The doctor opened by hand (`,` then `r`) no longer closes on the first key: `j` `k` `↓` `↑` move through its checks while they run and after, and only `Esc` or `q` closes it - any other key shakes the hints.

## [1.125.0] - 2026-12-02

### Added
- Foldable groups everywhere a list is split under headers: the Problems screen's apps (`a`), the Tests screen's Backend, Frontend and apps, the Requests spec tab's apps and their tags (the log's endpoints the document lacks too; an app folds its tags away with it), the marks box's bookmarks and this run's marks, and the servers card's servers (`a` on the database screen), as the Durations groups already folded. `Enter` or `Space` on a header, or a click on it, folds its group or unfolds it, and a folded header says how much it hides (`▸ ORDERS · 3`) (#116, thanks @ognjen004028).
- `z` folds every group of the screen, or opens them all again - on Durations too (#116, thanks @ognjen004028).
- The folds move, drawn every frame: the triangle turns, the rows fold up or unfold down and the count fades in on the folded header (none with reduced motion) (#116, thanks @ognjen004028).

### Changed
- Every header that folds shows `▾` open and `▸` folded; `j` `k` never land in a folded group but step onto its header, and the folds are kept per screen while lazyrunner runs (#116, thanks @ognjen004028).
- On the Tests screen a click on a side or an app folds it, and a double click runs its suites (`r` still runs them too); `Enter` on one folds it (#116, thanks @ognjen004028).
- The Durations groups fold with the same shared folds as every other screen's (#116, thanks @ognjen004028).

## [1.124.1] - 2026-12-01

### Fixed
- The release built no binaries for 1.124.0: one line of its notes looked like a password to GitHub, which then dropped the release plan, so nothing was built and `lazyrunner update` had nothing to download. The notes say it another way, and a test keeps such text out of this file.

## [1.124.0] - 2026-11-30

### Added
- All settings (`,` then `Tab`, or `Enter` on the `,` menu's new last row): every setting and the profile edited in lazyrunner, no JSON by hand. It grows out of the menu into the whole screen: a lazyrunner tab (this machine's settings, every project's and this one's) and a Project tab (the profile), sections on the left and their fields on the right, each edited as its type wants - a switch, a picker, a number stepped with `←` `→` within its range or typed, text, lists that add (`a`), remove (`Del`) and reorder (`Alt+j` / `Alt+k`), and apps, variants and database sources that open into their own fields. The fields are made from the same descriptions as the schema and the references, so a field added later is there with no more work (#115).
- The settings are described in `projects/config.schema.json`, and the README's configuration table is made from it, as the profile guide's reference is made from the profile's schema (#115).
- Picks where the repo knows the answer, as `profile init` finds it: a .NET app's project among the `.csproj` files, its launch profile among its `launchSettings.json`, an npm variant's script among `package.json`'s, the apps' keys; a path completes with `Tab` and shows `✓` or `✗` as it's typed (#115).
- Checked as it's typed, the profile with the same checks as `lazyrunner profile check`: the problem under its field, red counts on its section and tab, and no save while one is an error (#115).
- `●` marks what isn't its default, the default dimmed beside it; `r` puts the default back, `u` undoes every change one at a time (a move's two sides in one step), `/` searches every field of both tabs by name and meaning - each list item's too: every app, variant, source and task - and `Enter` goes to one with its item open, `y` copies one (#115).
- Each field says where its value comes from - the default, the profile, this project or every project - and what it overrides (`2 (profile: 3)`); `m` moves a value between the team and only you, or between every project and this one (#115).
- The profile's changes wait in a bar (`3 changes to .lazyrunner.json`): `c` shows them as a diff - each changed field first, by its path with its app named (`apps[0] (Orders).swagger: /swagger → /docs`), then the file's changed lines wrapped whole - `Ctrl+S` writes only the changed keys - the file's order, indentation and line endings kept - and `Esc` asks before it drops them. lazyrunner trusts the profile it wrote; when the file changes on disk under the editor, it's read in under your changes and a field changed in both is named. What a change needs is offered: `R` restarts it, `p` reloads the profile (#115).
- A pasted connection string with a password in it is split: the password to the credential store (a database source's for its server and login), the rest to its fields - no field ever holds a secret (#115).
- No profile yet: lazyrunner opens in such a repo on the editor's Project tab with what `profile init` found - the apps as a checklist (`Space`), their fields editable - and `Ctrl+S` saves it to the repo (for the team) or to your own profiles folder (only you), then opens on it (#115).
- A field's name in the log or in the startup doctor's Profile row (`keepPulled`, `apps[0] (orders).project`) is a link: a click - or `Enter` on the doctor's row - opens the editor on it. The doctor's Profile row names `profile check`'s first problem with the checkout (#115).
- `lazyrunner settings [field]` opens the editor on a setting or a profile field, in the open lazyrunner if there is one; `lazyrunner profile check` prints that line for its first problem (#115).
- An app's own `enabled`, `launchProfile` and `restart` on this machine (`projects.<id>.apps.<key>` in the settings) win over the profile's from lazyrunner's next start, and the profile's apps take `"enabled": false` (the team leaves one out unless a machine turns it on). The editor shows both - `Mine (profile: Orders)` - on either tab, and `m` moves the value between them; the pairs come from the schemas' `x-team` / `x-team-by` annotations (#115).
- The mouse in the editor: a click picks a tab, a section or a field (twice: as `Enter`), flips a switch, takes a picker's choice, a pick or a search result, and the pending bar's diff, save and drop; the wheel moves through the fields (#115).
- Agents: `set_setting` sets any setting by its key, typed and checked, with `scope` `global` or `project` (`on` still flips a switch); `scope` `profile` makes a pending change in the editor's bar that the user saves - never written by the agent. `get_view` answers `settings`: every field, its value, where it comes from, what it overrides and its default. Follow mode opens the editor on the setting (#115).
- The editor's motion (none with reduced motion), drawn every frame: it grows out of the `,` menu, the menu's group titles gliding to become the sections; a section's fields slide in, and out as you go back to the sections, numbers roll, a switch's knob glides, a picker unfolds, a refused value shakes its field with the message unfolding and folding away once fixed, `●` pops in and fades on `r`, `m` glides the value's place, a save rolls the count down and wipes the bar with a glint, a jump pulses its row, the search lights the letters it matched (#115).

### Changed
- The Sources section's writes to the profile and the editor's go one way: only the changed keys written, the profile read again and trusted as written when it was trusted before (#115).

## [1.123.0] - 2026-11-30

### Added
- An app with nothing to show yet - not started this session, no output, no last start or build to say - is a slim strip instead of a whole column: its icon, its name down the strip, its state and its port (focused, `u` to start it). The other columns get the width; once it starts or prints anything it glides out to a whole column, every frame (at once with reduced motion). When no app has anything to show yet they all keep whole columns, and stacked top to bottom a slim app is its title row alone. Saved column widths still apply to the others.
- The servers-vs-`secrets.json` card (`a` on the database screen) moves as it changes: a row taken out strikes through, then folds away; a row added slides in, its `+` turning into a green `●`; the counts roll to their new numbers.
- Agents can do what `a` does: the `database` tool's op `sync` answers each server the connection strings name - whether it answers, and per database whether it's in both, only on the server or gone - with no connection string or password; with `apply` (`add`, `remove` or `both`) and `confirm` it makes `secrets.json` match, never taking out the one in use and touching nothing on a server. Follow mode opens the card.
- Every screen with rows filters them with `/` and copies the picked one with `y`: the Migrations (`/` by context or app, `y` its row), the Ports (`/` by port, app or holder; `y` the row, on a reserved port what frees it), the Durations (`/` by name, `y` the row), the Requests' Spec tab (`/` its endpoints) and the Timeline (`y` the picked line). `Esc` drops a filter before it closes the screen.
- `?` on a full screen lists that screen's own keys first; filtered, the key reference finds every screen's keys too.

### Changed
- `Ctrl+L` links or unlinks a database on the database screen (and in the Sources section, beside `l`); `L` opens lazygit there too, as on every other screen.
- No screen keeps another screen's key any more: the tests watch with `w` / `W` (`a` still watches the picked suites), so `A` goes to the Audit from the tests; the database screen pulls again with `.` (shown only when there are sources), so `P` goes to the Ports; a source changes with `c`, so `E` goes to the Problems from the Sources section.
- The pull graph on the database screen takes only the rows it draws: a row of boxes with its header and the picked step's line, without blank rows, so the list of databases keeps more of its rows during a pull. Once the switch (or an update's swap) is reached it scrolls to the APIs and grows down to them, every frame; short of rows it cuts under a whole box, never through one.
- `Esc` on the Problems and Requests screens drops a filter before it closes, as on the Tests, Audit and Timeline.
- A key the Problems, Durations or Timeline screen doesn't use does what it does on the columns, as on the other screens: `?`, `:`, `,`, `x` and `L` work there too, and `?` and `L` on the database screen.
- The panel's hints for the focused app (`r` restart, `s` stop, `q` quit...) give way on a full screen that gives the letter its own meaning; the screen's own hints stand.
- A card or a y/n box over the database screen keeps the screen keys until it's closed, as the Migrations' y/n box does, so nothing picked or typed in it is lost to a screen switch.
- Every key that works is in its screen's hints: `O` (open in your editor) on the Problems, Requests, Tests, Code map and Health; `p` on the Map; `o`, `y` and `+` `-` on the Audit; `+` `-` on the Migrations; `g` on a flame graph; `y` on the Timeline.
- One key per action across the screens: on the Requests `v` shows errors only (as on the Problems; `e` still works), `p` profiles the picked request's app (as on the Map and Health; `f` still works) and `.` sends it again; in the Sources section `r` lists a source again (`g` still works).
- `c` on the Requests asks before it clears every request kept.

### Fixed
- Letters typed into the Requests screen's Spec form went to the screens instead (`d` opened the database screen, `D` the Durations): the form now takes every key as text, as the other forms do.
- `K` on a flame graph closes it, as on the Map, the Code map and Health; it reopened the Map's last tab.
- `r` in the Sources section went to the database above it - asking to rewind its newest save point - instead of listing the source again.

## [1.122.0] - 2026-11-27

### Added
- `a` on the database screen puts the servers next to `secrets.json`: under each server that answers, its databases marked `●` (in a connection string too), `+` (in none) or `✗` (gone from the server), and a server that doesn't answer in red with its connection strings. `Enter` adds a `+`, takes a `✗` out or goes to a `●`; `+` adds them all, `-` takes them all out, `r` does both - never the one in use, and nothing on a server is touched.
- `Del` on a connection string whose server doesn't answer (an old name of this machine) only takes it out of `secrets.json`, and `a` in that box takes out every one to that server; the box names the servers that answer and have a database by that name.

## [1.121.0] - 2026-11-27

### Added
- The database screen lists the databases on a server that no connection string in `secrets.json` names (`+ 2 more on localhost not in secrets.json`): while the name after `n` is typed they narrow to what matches, and `Tab` fills one in - `Enter` adds it, as `n` does.

### Fixed
- A connection string whose database is no longer on the server says `✗ no database` in its row instead of the server's answer, and `Del` on it only removes the connection string: dropping it failed with SQL Server's "does not have permission to alter database ..., the database does not exist". A drop that finds its database already gone says so.

## [1.120.2] - 2026-11-27

### Fixed
- Importing a `.bacpac` (a pull, `U`, `i`) signs in as the Windows user when it may create databases there, as SSMS does - not as the connection string's login: when that login is a sysadmin and the `.bacpac` has a user of the same name (a QA database's own login), the import failed with "The object [...] already exists in database with a different definition". Without a Windows login it signs in as before (#114).
- The Sources section stays on the database screen while a pull or an update runs: the graph took its rows on a long list of databases, so `Tab` from the pull's steps went to a section that wasn't drawn; the list of databases scrolls to make room instead, and the steps' hint says `Tab sources` (#114).

## [1.120.1] - 2026-11-27

### Fixed
- The new source form on the database screen takes every key as text: a screen's key (`A` Audit, `T` Tests, `K`, `P`...) switched screens instead, so a name, a server or a pasted connection string couldn't be typed - nor in any other text field while a screen was open (#114).
- `←` `→` on the form's Database row go back to "the whole server" from "one:" while a database name is being typed (#114).

## [1.120.0] - 2026-11-27

### Added
- Database sources can be whole servers: a source without `database` is one, its databases listed and picked on the database screen, beside the single-database sources of 1.118.0 - also for the same server. The same `databaseSources` list under the project in `lazyrunner.config.json` is this machine's only (`only mine`), winning by name (#114).
- The database screen's Sources section, under the files (`Tab`): a whole server opens (`Enter`) into its databases - size, when each last changed where the login may see it, `-` otherwise - listed in the background, kept in the state folder with its age, listed again with `g` and filtered with `/`. On a remote database `p` pulls, `e` only exports its `.bacpac`, `i` imports it without switching, `l` links it and `+` keeps it as a source of its own; on a source `,` sets its password, `E` edits it and `Del` removes it from its list (asked; nothing on the server is touched) (#114).
- Adding a source without JSON: `a` in Sources (or `p` with no source yet) opens a form - name, server, login, user, password straight to Credential Manager, database, and the team's or only mine. Pasting a connection string (`Ctrl+V`, or typed into the first field) fills it, the parts a pull sets itself left out and listed once; `Ctrl+G` tries it and turns `Database` into a pick of the server's databases, the whole server first, several making a source each (#114).
- A source saved for the team changes only `databaseSources` in the profile - its order, indentation and line endings kept - and lazyrunner trusts the profile it just wrote; a change from outside still asks (#114).
- Links: `L` on a local database links it to its remote twin, the closest suggested first (the same name, the same without a pull's suffix, the most alike); a pull or an import links what it made. A linked row says `↔ qa/Shop · pulled 12 d ago`, `•` when the twin changed since. Links are per machine (#114).
- `U` updates a linked database from its twin as a pull's graph with one more step, the swap: its new copy imported beside it, the after-pull scripts and migrations run on that, then the old one renamed `Shop_old_<yyyyMMdd>` and the new one given its name, its apps stopped and started again - connection strings unchanged. Nothing is renamed or dropped before the new copy is in; `x` or a failure before the swap leaves everything as it was, a failed swap puts every name back, and the old copy is offered for dropping afterwards (#114).
- `stalePulled` (days, off by default) dims a linked database older than that and puts `U` in its hint; lazyrunner never pulls on its own (#114).
- Sources with the same server and login share one password; one 1.118.0 kept per source is found and moved there quietly (#114).
- Motion: a pasted connection string's parts glide into their fields; a try's dot breathes and the databases cascade in; a failure shakes the form once; saving folds it into its new row, which glints; a server's databases unfold row by row; a new link's `↔` draws itself in; the swap shows the two names trading places; an updated row glints, `pulled just now` - none of it with reduced motion (#114).
- MCP: `database` gains `op: "sources"` (the sources, links and a source's listed databases - no secrets), `op: "update"` (a linked database, with `confirm`) and `op: "link"`; `export` and `import` take a `source` and a `database`. An agent never adds a source or types a password (#114).

## [1.119.0] - 2026-11-27

### Added
- Bookmarks: `b` in the marks list (`'`) keeps the picked mark as a bookmark and asks for its name (its note comes along) - kept for the project in the state folder's `bookmarks.json` with its line, the two lines either side, its app, when and on which branch. The list shows the bookmarks in a section above this run's marks (#84).
- After a restart a bookmark finds its line again when its app prints one of the same shape - `Alt+d`'s comparison, so times, ids and ports don't count: the line is marked again, the rail shows it and `[` `]` jump to it. Until then it says `from an earlier run`, and `Enter` shows the lines it kept in a box; one that hasn't found its line in 30 days says so, dimmed (#84).
- Bookmarks are in the accent colour on the rail and in the column (`▌`), marks stay magenta; with Nerd Font icons the list shows a bookmark icon before each (#84).
- `e` in the list exports the bookmarks to Markdown - name, app, time, branch, note and their lines - as `bookmarks.md` in the state folder, its path copied; `y` copies them with the marks as a timeline, `a` writes a bookmark's note, `d` deletes one (#84).
- The panel shows a bookmark chip with how many bookmarks have their line in a column; a click opens the list (#84).
- Keeping a mark dissolves its edge from magenta to the accent in three steps, in place; a bookmark finding its line again sends the rail's ember to its row and flashes the line once; the naming input slides up from the bottom of the box - none of it with reduced motion (#84).
- MCP: `get_logs` puts `[bookmark: <name>]` before a bookmarked line (and before an entry holding one with `parsed`), and `get_marks` lists the bookmarks too, each with its line number when it has found its line (#84).

## [1.118.0] - 2026-11-27

### Added
- Pulling a copy of another environment's database (#110): the profile's `databaseSources` name them - a server, database and login, or a connection string in an environment variable, never a password - and `p` on the database screen pulls one (`P` again from the last) in the background while the apps keep running: it checks the login, exports a `.bacpac` from the source with SqlPackage (the only thing ever run there, and it only reads), imports it as a new database `Shop_qa_20261123` - never over one that's there - runs the profile's `afterPull` scripts on it, applies the pending migrations (`migrateAfterPull`) and switches to it as `Enter` does.
- A source's password is asked for once on a small card, typed masked, and kept in Windows Credential Manager under `lazyrunner/<project>/<source>` - never in the profile, the config, a log or an agent's answer; `,` changes or forgets it (#110).
- The pull shows as a graph of its steps, drawn like the stack map: done steps solid, the running one lit with dots travelling into it, the ones to come dashed, a real progress bar of the tables under it, each step's whole output on `Enter`, its durations once it's done, and a failed step in red with the error under the graph (#110).
- `x` cancels a pull's running step - a half-imported database is dropped - and `keepPulled` offers to drop the older pulled copies of a source, never the one in use (#110).
- `o` on the database screen opens the folder of the backups and exports, or shows the picked file in it; a backup on another server's disk has its path copied instead (#110).
- MCP: `database` with `op: "pull"` pulls a source (with `"confirm": true`) - refused while its password isn't kept, so the user pulls once first - `files` shows the pull's steps, and `wait` takes `pull_done` (#110).

### Fixed
- A box over the database screen (the drop's confirmation, now the pull's cards) no longer draws the screens' bar a second time behind it.

## [1.117.0] - 2026-11-26

### Added
- A frontend's browser errors reach its column: the pages its dev server serves load a small script of lazyrunner's that reports an uncaught error, an unhandled rejection and `console.error` back to the dev server, and each shows as `browser ✗ TypeError: Cannot read properties of undefined (reading 'id')` with its stack and the page's path under it, in the error colour with a globe (#112, thanks @ognjen004028).
- They count as errors wherever errors count: the column's error count, `get_errors`, `get_logs` with `errors_only`, `wait` for an `error`, the Problems screen (`E`) and the column's rail - so an agent that asks you to reproduce a bug sees the one the page threw (#112, thanks @ognjen004028).
- The script sends only an error's message, stack, kind and the page's address without its query or hash - never cookies, storage or form data; the same message again within 2 s is sent once more with how many times it came, and past 20 reports in 10 s one line says how many more weren't sent (#112, thanks @ognjen004028).
- The Node hook lazyrunner already loads into an npm app answers the script and its reports itself, and adds the script's tag to the HTML pages the browser navigates to - asking for them uncompressed - leaving everything else (scripts, JSON, websockets, server-sent events, compressed pages) as it was; `browserErrors` (`,` then `b`, on by default) turns it off from the frontend's next start (#112, thanks @ognjen004028).

## [1.116.0] - 2026-11-26

### Added
- `get_test_results` with `test` - a test's full name, or a part only it has in the suite - answers that test's history: its state as the tests view tells it (a new or known failure, fixed, passing or skipped, and how often it failed when it's flaky), and its last runs, the newest first, each with when, how it did, its time, its failure's first message line and the code it ran on - the commit and how many files differed from it. A part several tests have lists them to pick from (#112, thanks @ognjen004028).
- It says where the test's outcome turned and on which code (`passed on a1b2c3d, failed since d4e5f6a + 2 uncommitted files`), and whether that was the same code - so an agent tells a regression from a flaky test (#112, thanks @ognjen004028).
- The test history keeps each test's time and its failure's first message line in every run from now on; runs kept before say so. Following (`F`), the tests view opens on that test (#112, thanks @ognjen004028).

## [1.115.0] - 2026-11-26

### Added
- `set_log_level` turns one of a running .NET app's log categories to another level for a while - `Microsoft.EntityFrameworkCore.Database.Command` at `Debug` to see its SQL, say - without editing appsettings or restarting it: lazyrunner writes `Logging:LogLevel:<category>` into the app's user secrets, which ASP.NET Core reads again as they change. `minutes` is 10 by default and 120 at most; `"level": "reset"` puts it back now (#112, thanks @ognjen004028).
- It goes back by itself when its time is up, when the app stops, exits or starts again, and when lazyrunner quits - the setting taken out again or its old value back, the rest of the file as it was, and only while the file still says what lazyrunner wrote. One a crash left is put back when lazyrunner opens next (#112, thanks @ognjen004028).
- The column's title says `± log Debug 9m` while one lasts, `get_status` lists them, the log says when one is set (`▸ claude-code: Orders logs ... at Debug for 10 min`) and when it's back, and `t` in `Alt+l` sets the picked level the same way (#112, thanks @ognjen004028).
- A category the app's command line sets - lazyrunner's own `--Logging` arguments, an `Alt+l` level - wins over its user secrets, so it's refused; an app that logs through Serilog gets `Serilog:MinimumLevel:Override:<category>` too, which Serilog reads live only when it reloads its configuration (#112, thanks @ognjen004028).

## [1.114.0] - 2026-11-26

### Added
- `query_database` runs one read-only `SELECT` against the database in use, or the one `database` names by its name or label, and answers its columns, its rows (each an array of values, numbers as numbers), how many, whether there were more than `max_rows` (100 by default, 1000 at most) and how long it took - or the SQL error: checking data is the most common side trip while debugging, and it pairs with `save_point` and `database_changes` (#112, thanks @ognjen004028).
- It can't write: anything but one `SELECT` (or `WITH ... SELECT`) is refused before it runs, saying why - `INSERT`, `UPDATE`, `DELETE`, `EXEC`, DDL, `SELECT ... INTO`, transactions, procedures, a second statement after `;` - and what passes runs in a transaction that's rolled back, waiting 5 s at most for a lock and 30 s for its rows. Values over 500 characters are cut, and the connection string never reaches the answer or the log (#112, thanks @ognjen004028).
- The log says what the agent reads (`▸ claude-code: queries Shop (read-only): SELECT TOP 5 ...`), and following (`F`), the screen shows the database screen on that database (#112, thanks @ognjen004028).

## [1.113.0] - 2026-11-26

### Added
- `wait` with `for: "request"` waits for the next request to come - narrowed by `app`, `method`, `path`, `endpoint` and `errors_only` as in `get_requests` - and answers with its id, app, method, path, status and time, and how many more came: the agent asks you to reproduce a bug and gets exactly your request, not one it guesses from the list afterwards (#112, thanks @ognjen004028).
- `wait` with `for: "error"` waits for the next error in any app, or in `app`, and answers with its app, line number, time and lines, and where `get_errors` and `get_logs` have the rest (#112, thanks @ognjen004028).
- Only what comes after the wait begins counts. The log says what the agent waits for (`▸ claude-code: waits for your next request to /api/orders - reproduce it now`), and following (`F`), the screen shows the requests view meanwhile, then the request or the error that came (#112, thanks @ognjen004028).

## [1.112.0] - 2026-11-26

### Changed
- A calmer panel: the branch comes right after the summary and stays there, before any chip, so a busy run no longer pushes it out. A run's new errors (`1 Orders +2 new errors`) and the stack's alerts (`K 1 alert`) are no chips there any more - their columns, `E` and the Health tab say them, and a column's number still opens its new errors.
- A column's title no longer says `⚠ 2 high` for its app's vulnerable packages, which read unclear on the main screen: the audit view (`A`) and the startup checklist's Vulnerabilities row say it.

## [1.111.0] - 2026-11-26

### Added
- `replay_request` sends a request from `get_requests` again to its app on this machine, with the `headers` and `body` the agent gives it (the app's log keeps neither), and answers with the new request's id, status and time and what differs from the first - so after a fix the agent checks it without rebuilding the request with curl; `get_request` with `baseline` compares the two in full (#112, thanks @ognjen004028).
- It goes only to localhost, on the app's own port (over https when the app served the request so, its dev certificate taken as it is), follows no redirect, and needs the app running. Anything but a GET, HEAD or OPTIONS repeats what it changed, so it needs `"confirm": true` and the agent is told to ask you first (#112, thanks @ognjen004028).
- The headers' values never reach lazyrunner's screen or log - the log line names them and the body's size - and the answer masks credentials, cookies and any header named for a token, key, secret or password. Following (`F`), the screen opens the request sent again, then the new one (#112, thanks @ognjen004028).

### Changed
- `p` in `H` and the requests copied as commands use https when the app served the request over https on its own port, and `p` takes a local app's dev certificate as it is (#112, thanks @ognjen004028).

## [1.110.0] - 2026-11-26

### Changed
- `lazyrunner mcp` offers 42 tools instead of 52, and their list is about a third smaller (about 5,200 tokens instead of 7,900), so an agent pays less for it in every session; nothing it could do is gone (#112, thanks @ognjen004028).
- The read-only views are one tool, `get_view`, with `view` set to `changelog`, `durations`, `ports`, `audit`, `checks` or `snapshot`; their arguments (`count`, `kind`, `rerun`) stay, each saying which view takes it (#112, thanks @ognjen004028).
- The database work that drops nothing is one tool, `database`, with `op` set to `add`, `copy`, `backup`, `export`, `import` or `files`; `drop_database`, `rewind` and `switch_database` stay their own tools, so their warnings and your permission rules still apply (#112, thanks @ognjen004028).
- A call to an old tool's name answers what it is now, e.g. `get_ports is now get_view with view "ports"`, so an older permission rule or a habit of the agent's says what to change (#112, thanks @ognjen004028).
- The longest tool descriptions (`get_requests`, `get_request`, `get_logs`, `get_dependencies` and others) are shorter; what matters only once a tool has answered is in its answer now, as a `note` when it applies - an N+1 in the requests, lines that didn't fit, a request's log lines that may be another's. `get_screen`, `press_keys` and `list_actions` say they're for what the other tools don't do (#112, thanks @ognjen004028).

## [1.109.0] - 2026-11-25

### Added
- The durations' groups fold (`D`): `Enter` or `Space` on a group's title, a click on it, or `Space` on one of its items folds it - `▾` open, `▸` folded - so a long **Projects built** is out of the way. A folded title says how many it holds and how many got slower or failed, its details list its slowest, and its rows slide open and shut. The folds are kept while lazyrunner runs (#113, thanks @ognjen004028).

## [1.108.1] - 2026-11-25

### Fixed
- Every startup checklist check has an icon with Nerd Font icons: dotnet-trace, sqlcmd and SqlPackage had none, and a command app whose language isn't known now gets a terminal's.

## [1.108.0] - 2026-11-25

### Added
- Desktop notifications can be turned off from the settings (`,` then `n`, under Integrations), not only in the config file: the same errors show in lazyrunner's own columns (#111, thanks @ognjen004028).

## [1.107.0] - 2026-11-23

### Added
- Copies, backups, exports and imports of a database (#110), on the database screen (`d`): `c` copies the highlighted database to a new one on the same server - named `Shop_copy` (then `Shop_copy2`...) until you type another - by restoring a `COPY_ONLY` backup to new files, never over a database that's there, and deletes the backup on the way (or says where it was left). `b` backs it up to `Shop_20261123_1042.bak` in the server's own backup folder, `e` exports a `.bacpac` with SqlPackage into lazyrunner's folder for the project (outside the repo), and `i` imports a `.bak` or `.bacpac` as a new database. A new database gets a connection string beside the others, and the screen offers to switch to it.
- `Del` on a database drops it, after a yes that names it and its size: its save point snapshots first, everyone still connected cut off, then its connection string out of `secrets.json` (the file before kept). Never the one in use, nor one a running app is on.
- Each database's size, `2.4 GB` with a bar as a share of the biggest one listed. Under the save points, the files: the backups lazyrunner made and the files in its folder, each with its size as a bar and its age, older ones dimmer. `Tab` gives them the keys: `i` imports the picked one, `Del` deletes it after a yes.
- Exports and `.bacpac` imports need SqlPackage (`dotnet tool install -g microsoft.sqlpackage`); when it's missing, lazyrunner offers to install it. Its connection string goes to it in a response file that's deleted as soon as it's read, never on its command line.
- It moves: a backup, export or copy washes across its database's row as it runs, its edge an eighth of a cell at a time with a shimmer along it, saying `backing up · 64% · 1.5 GB of 2.4 GB · about 20s left`; done, the wash folds into a file icon and the file slides into the files. A new database is a ghost row that fills solid as it's restored and glints once it's there; a database dropped or a file deleted dims and closes up. None of it moves with reduced motion.
- MCP: `copy_database`, `backup_database`, `export_database`, `import_database`, `drop_database` (with `"confirm": true`) and `database_files`, which lists the files, the databases' sizes and the job running - never a connection string (#110).
- The startup checklist checks sqlcmd and SqlPackage, which the database screen runs through: their versions, or what needs them when they're missing. `f` installs SqlPackage, and copies sqlcmd's install (`winget install Microsoft.Sqlcmd`) for a terminal of your own (#110).

## [1.106.0] - 2026-11-23

### Added
- Save points of a database, to check the same case again (#110): on the database screen (`d`), `s` makes a save point of the highlighted database - a SQL Server snapshot, made in a moment whatever its size - and `S` one that's a `COPY_ONLY` backup in the server's own backup folder, slower but as many as you like. Each is named `before 10:42` (`F2` renames it) and keeps every table's row count, and a checksum of the small ones, as they were. `r` rewinds the database to the picked one: after a yes that says what's lost - what changed since, who else is connected and gets cut off, and the other snapshot save points of the database, which SQL Server needs dropped first - the .NET apps on it stop, it's restored, and they start again. `Del` drops a save point's snapshot (a backup's file stays). SQL runs through `sqlcmd`, which reads the password from its environment, never from its command line.
- `R` pins a save point: a restart you ask for (`r`, `R`, `restart_apps`) then rewinds to it first, so trying the same action after each fix needs no reset by hand - `"rewindPinned": "everyRestart"` makes the restarts after a code change rewind too. A start meanwhile waits for the rewind. The status bar says so, `⟲ before 10:42`, breathing while a rewind holds a restart.
- What changed since: under the databases, the highlighted one's save points are a rail - `◉ now`, you are here, on top, `◆` snapshots and `◇` backups below, the stretch down to the picked one saying `+16 −2 rows in 5 tables` - and beside it its tables' changes as bars from an axis, added growing right in green, removed left in red, a table whose rows changed though their count didn't an amber `◆`, the biggest change first. They're counted as the screen opens and with `u`; `Tab` gives the rail the keys, to pick another save point. A snapshot dropped outside lazyrunner shows as gone.
- It moves: a new save point drops onto the rail with a ripple while its database's row glints; a rewind glides "you are here" down to the save point as the server restores (a backup's own percentages), draining the stretch it crosses, the bars shrinking to their axis and their numbers rolling back, the apps' dots lighting again as each answers. The bars grow from the axis row after row as the screen opens and tween to new counts. None of it moves with reduced motion.
- MCP: `save_point` makes one, `rewind` goes back to one (with `"confirm": true`), and `database_changes` says what changed since one, table by table - so an agent can rewind between its attempts and read what each one touched. `get_status` lists the save points (#110).

## [1.105.3] - 2026-11-23

### Fixed
- A git worktree (or another repo) inside the project no longer doubles its tests: the search for test projects, the one that turns file names in errors into links and the one for solutions to audit leave out any folder with a `.git` of its own, so a worktree's copies don't run beside the project's or catch its links.

## [1.105.2] - 2026-11-23

### Changed
- The terminal tab's title says what's going on first, then the project, so even a narrow tab tells it: `● all up (5) · Shop`, `building Orders 40% · Shop`, `✗ Orders exited · Shop`, `doctor 7/12 · Shop`, with `· testing` while tests run and `· ✗ 3 tests` while some fail. It keeps up as things change.

### Fixed
- The tab no longer says `npm`: the startup doctor's version checks, the audit, coverage's installs and stopping Nx's daemon ran in lazyrunner's own console, where npm renames the window. They each get a hidden console of their own now, and if anything still retitles the tab, lazyrunner puts its title back within half a second.
- The startup doctor's bar is a small rectangle for each check, side by side as before 1.105.1: `12 / 12 checks` is 12 of them, without gaps. The other bars that count things - the apps up while they start, a migration run's, the branch changes fixed - are drawn the same way.

## [1.105.1] - 2026-11-20

### Fixed
- A bar of small rectangles that counts things has one for each: the startup doctor's `12 / 12 checks` is 12 of them, the apps up while they start, a migration run's migrations and the branch changes fixed are counted the same way. With room to spare each is wider, up to three cells, with a gap between them so they can still be counted (`▰▰ ▰▰ ▱▱`); with more things than room, the bar shows their share.

## [1.105.0] - 2026-11-20

### Changed
- Every box closes as it opens: the `x` menu, the settings, `y`, `i`, the About box, the y/n box and the others wipe closed towards their middle instead of vanishing in a frame, showing the chosen row pressed for a frame first when Enter chose it. A box that opens another (the `x` menu's `y`) doesn't close first.
- A box is drawn over what it was opened from - the columns, or the view behind it - dimmed instead of a blank screen, so the migrations' y/n box shows the rail it asks about. What's dimmed behind a box can't be clicked.
- The y/n box looks as risky as what it does: a yellow border for a revert, red when a step drops or deletes data, and `y` and `n` as keycaps.
- `z` glides: the focused column grows to the whole width as the others narrow away, and back, side by side and stacked.
- Zooming out of a flame chart frame (Backspace) glides, the frame shrinking back to its place in its caller, as zooming in does.
- The panel's header fits its width: the summary first, then the chips (cut with `…`), then the branch, the database and the folder - the folder going first - instead of being cut mid-word. A failed task's error is cut short, "starting (1/3 up)…" has a spinner and a bar of the apps up, "something failed" the exited icon, and a passed task's chip drains away from the right so the header closes up instead of jumping.
- The requests view's running requests keep a slot of steady height instead of pushing the list down and up for every short request: a finished one stays a moment, its bar flashing green or red, and the slot shrinks only after it has been idle a moment. Their bars fill to an eighth of a cell.
- The database screen's columns no longer shift as the servers' answers come in.
- The tests view's details wipe in from the top as another suite is picked; the snapshot's shutter closes from the top and bottom edges and opens again; a column's sparklines are braille, two samples a cell, in half the width.
- The startup doctor's bar of checks done, a task's bar, a migration run's bar, a breach building up in Health and the fixed changes' count are rows of small rectangles again, `▰▰▰▱▱`: 1.103.0 drew their filled part as full-height blocks beside the small empty ones.
- None of it moves with reduced motion.

## [1.104.0] - 2026-11-20

### Added
- A running suite has a bar of its tests done against how many its last run had (or the failed tests it runs again), and its usual time: `⠋ running ▕████▌     ▏ 12/40 done · 4s · ~9s usual`. While it's the only suite running, the tests view's header and the panel's badge have its bar too.
- A whole run of a suite that goes all green after a red one is celebrated in the panel's banner, as "ready" is: `✦ Orders.Tests: all 438 tests green ✦`.

### Changed
- Spinners, glints and scrolling text are drawn every frame again: stepping them every 50 ms made spinners stutter.
- What moves is drawn as often as the display shows frames: `frameRate` is `auto` - the fastest display's refresh rate, 60 at least, so 120, 144 or 240 on a display that shows them - or a number from 30 to 480.
- The tests' counts roll to their new values instead of jumping, in the tests view's header and the panel's badge, green for a moment as more pass and red as more fail; a column's response time rolls the same way.
- An error line, an alert or a crash lights a column's title red once, holding a moment then draining back to its state's colour, instead of strobing for a second and a half; another error while it's lit lights it again. With reduced motion it's red for the moment, as before.
- A column's title fills yellow from the left as its app starts, as it fills green as it comes up, and every fill and drain moves an eighth of a cell at a time.
- A test fixed by the run just finished has a green band sweep across its row once, instead of turning white; a new failure's `NEW` badge pops white to red as the panel's chips do. A migration context that reaches up to date and a branch change being fixed sweep the same way, and what changed for running has a bar of how many are fixed.
- The slowest tests each have a bar, scaled to the slowest.
- An empty column has its app's icon over what it says, its keys as keycaps, and how it exited in red with the exited icon.
- "Looking for tests…", the affected list's "looking" and a column's "checking…" have a spinner; "not responding" has the exited icon.
- A flipped setting flashes only its switch - green as it turns on, grey as it turns off - instead of the whole row green.
- Folding a parsed entry wipes its lines up into the fold, as unfolding wipes them in, instead of snapping shut.
- None of it moves with reduced motion.

## [1.103.0] - 2026-11-20

### Changed
- One selection bar everywhere: the `x` menu, the settings, `i`, `y` and a request's copy-as box, the About box's links, what changed for running, the start sheet, the launch picker, the repeat history, the marks, the database picker and the tests view (its suites, and a suite's tests while one is picked) now draw their chosen row in the theme's focus colours, on a bar that slides a row at a time as the palette's does, instead of black on cyan jumping from row to row. The menus show their keys as keycaps, as the palette does. Nothing slides with reduced motion.
- The chosen row keeps what its colours say: a request's red 500 and slow time, an endpoint's errors, a database's answer, a migration's state, a timeline line's level and app, a suite's failures and its new-failures badge stay in their colours on the bar instead of all turning the bar's text colour on exactly the row being looked at.
- Every bar of eighth blocks is drawn the same way, to an eighth of a cell: the startup doctor's checks done (gliding as they finish), a migration run's progress (moving with its bead), a breach building up in Health, the stack's memory and CPU in Health (gliding with the cards' figures beside them) and a running task's bar against its usual time fill smoothly instead of a whole cell at a time.
- The tests view's sections have headings with icons, as COVERAGE and LIKELY CAUSE have: FAILURES, fixed since the run before, flaky, slowest, skipped, AFFECTED BECAUSE and RUN HISTORY.
- One easing for everything that moves: the profile's zoom and the durations' charts ease out as the rest do.

## [1.102.0] - 2026-11-20

### Changed
- Snappier while the apps log: lazyrunner drew 60 frames a second for over a second after any app's line, while anything spun or blinked, and for as long as any text scrolled sideways, though what changes then only steps. Now what flows (glides, wipes, sweeps, the reload show) is still drawn every frame; spinners, glints, a blinking cursor, a title's flash and scrolling text twenty times a second; and a new line's fade from white only when its colour steps. A column's rail map goes through its lines again at most ten times a second while they only keep coming (at once for a new error or warning), the start sheet reads launchSettings.json and the user secrets once a second instead of every frame, and `y` counts what it can copy only when the output changed. Fewer frames get in the way of your keys, and the CPU rests.
- Switching from one screen to another (`K`, `H`, the stack map's views) only slides in; it no longer opens from its middle as well, which made the bar of screens blink.

## [1.101.0] - 2026-11-20

### Added
- A parsed view of each app's output: `v` switches the focused column between raw - exactly what the app printed - and parsed, a row per log entry. ASP.NET's console entries with their indented lines, Serilog's `[10:00:00 INF]` lines and plain lines each become one row: the level in a filled capsule (`▐INF▌`, `▐ERR▌`, `DBG` dimmed), the time it came, its category trimmed to its last parts (`EFCore.Command`; in full on the pointer, or in the panel's notice line for the selected entry) and its message, in its level's colour. An exception folds to its first lines and its first frame in the app's own code, a link, over `▸ +18 frames`, and `Enter` unfolds it inside a `╭ │ ╰` bracket; an EF Core command is `SQL 12 ms`, a bar against its endpoint's slowest, and its SQL on one row; a line repeated - npm's chatter, a dev server's rebuilds - is one row `×12`. Search, the level filter, marks, `y`, links, `O` and the rail work on the entries. Each column keeps its view between runs (`columnViews`), and `columnView` picks the one a new column starts with; the MCP's `get_logs` takes `parsed: true` for entries instead of lines (#27).
- `v` keeps the entry at the bottom in place while the column opens from its middle, and the title says for a moment what it did: `parsed · 1,204 lines → 312 entries`. Unfolding wipes the lines in downwards, the `+18 frames` counting down; a repeat's count flashes as it rises. None of it moves with reduced motion. With Nerd Font icons a parsed column's title has an eye, its folds chevrons and its EF Core commands a database.

## [1.100.0] - 2026-11-19

### Added
- Code coverage per test suite, and its change: with `coverage` on (`,` then `C`, off by default), a suite's full run collects it - .NET with coverlet's `--collect "XPlat Code Coverage"`, jest and Nx with `--coverage`, vitest with `--coverage.enabled` - and its row in the tests view says `78.4% (+1.2)`, a gain green and a loss red, beside an eighth-block bar with the change drawn at its end. Each suite's last full runs' coverage is kept in the state folder (`tests/coverage.json`), so the change outlasts a restart; a run of the failed tests or of one test doesn't count. A suite's details list the files whose coverage changed most since the full run before, the drops first, each with a braille line of its last runs and a link to its first line not covered, and `O` on a suite without a failed test opens them there (#33).
- When a run finishes its coverage number and bar ease from the old value to the new, then a glint sweeps once across the change and the bar's changed stretch, green for a gain and red for a loss; the files' trends are braille lines over their last full runs; a `coverage` capsule shows on a suite's row while its run collects it; a suite that lost more than a point gets a panel chip, `T coverage −2.1`, that pops in and opens the tests view on it. None of it moves with reduced motion.
- With `coverage` on the startup doctor checks that every suite can collect it: a .NET test project needs `coverlet.collector` (in itself or a `Directory.*.props`), a vitest suite `@vitest/coverage-v8` or `@vitest/coverage-istanbul`; jest needs nothing more. Its details give each missing one's command, and `f` runs them (`dotnet add <project> package coverlet.collector`, `npm install -D @vitest/coverage-v8`). Until then such a .NET suite says `no coverlet` and runs as before. With Nerd Font icons coverage has a shield.
- The MCP's `get_test_results` gives each suite its coverage, its change and the most changed files.

## [1.99.1] - 2026-11-19

### Changed
- lazyrunner tells and keeps time with jiff instead of chrono, which is no longer maintained: the same times on screen, in the log and in the files it keeps, which read as before (#109).

## [1.99.0] - 2026-11-19

### Added
- A snapshot of this run, to hand a teammate or an agent (#106): `, A v` writes one self-contained HTML page - each app's state, port, errors and last error (its own frames bright, the libraries' dim), the last 5 minutes' requests and slowest endpoints, the tests' failures and their likely causes, Health's alerts, the stack map's calls, what's on screen and the screen itself as a picture - in the theme's colours, masked as the diagnostics zip is. Read-only: a picture, not a remote, and it never updates itself. It's kept in the project's state folder (the last 5), its path copied; the screen dims for a moment as it's taken and the panel says so. The JSON in it is what the new `get_snapshot` tool answers.

## [1.98.1] - 2026-11-19

### Fixed
- An `"editor"` command starting with `wt` (`wt -w 0 new-tab nvim +{line} {file}`) opened in the stable Windows Terminal - a window of its own - when lazyrunner ran in Windows Terminal Preview: `wt` on PATH is one variant's, and `-w 0` means that variant's window. `wt` is now the Windows Terminal lazyrunner runs in, found up the process tree (its package's own `wt`), so the editor opens in a new tab beside lazyrunner; the git tool's pane (`gitBeside`) too. `"terminal"` names one when that isn't found.

## [1.98.0] - 2026-11-19

### Added
- `O` opens what's in front of you in your editor (`"editor"`) at its line (#107): the focused app's last error at its own frame; in the tests view the picked test's failure (a passing .NET test's file at its method, found by its class's name), on a suite its first failed test; the picked problem; a request's exception, from its log lines; an endpoint's controller from the requests view and Health, found from its route (best effort: the controller named for its first word, at the line naming its last); the code map's project (at its first build error when its build failed); the app's last error from its crashes; the flame chart's frame. A stack with more than one place of the app's own asks which - the app's own bright, the libraries' dim, the first own one picked, each with its language's icon with Nerd Font icons; the place opened lights up and a `↗` rises from it before the box closes. `Ctrl+Enter` does what `O` does where the terminal tells it from `Enter`. Agents get `open_in_editor`, which asks you first.

### Changed
- The command palette puts a command that holds what you typed as it is first: `seed` finds "Run task: Seed the database" before a label that only has its letters spread out.

## [1.97.0] - 2026-11-19

### Added
- The audit (`A`) scans **the rest of the solution** too: the projects of the repo's solution files that no app builds - services the profile doesn't run, tools, test projects. A CI pipeline restores them all and fails on their vulnerable packages, while the audit only looked at what each app reaches, so such a failure came as a surprise. The entry comes after the apps when there's a `.sln` or `.slnx` (up to three folders down); `R` scans it with them, `r` on its own. Its vulnerable packages only, each saying which projects it's in (`direct in Tracking.csproj, Tracking.Domain.csproj`); its fix is a `dotnet add <project> package` in each, from the repo. A solution whose projects the apps or another solution already cover isn't scanned again. `get_audit` lists it, each package with its `projects`.

### Fixed
- The database screen kept to a narrow table in the top left, cutting `database @ server` off at 34 cells however wide the screen. Each column is as wide as what it holds, the names get what the screen has (cut with `…` only when it hasn't), the gaps widen with what's left, and the picked row is lit across the screen.
- Following an agent, the tests view it opened for a test run closed again at its next look at the status, so the run was never seen. A look at the status leaves the tests view open while tests run (and the migrations view while they're checked or applied); a test run on its own is picked in its suite, and a filter or search that would hide the suite is set aside.

## [1.96.4] - 2026-11-16

### Fixed
- When the startup doctor installed an update, lazyrunner reopened with the doctor's closing outline still on screen: the last frame before the reopen drew it, and the new lazyrunner never drew over it. The outline doesn't show while lazyrunner reopens or quits.
- How long ago something was, and spans that can run long, counted in minutes only (`last start 10068m15s ago`). Past an hour they go up to hours, days, weeks and years (`6d 23h ago`): a stopped column's last start and build, the stack map's boxes, Problems, crashes, marks, Health's alerts and About's up time.

## [1.96.3] - 2026-11-16

### Fixed
- A fault on the stack map pushed the rest of its edge's row one cell left - into the box it points at, its border out of line - in a terminal that draws `⚡` one cell wide. Faults are marked `↯` now, on the map and in the log, as the spark running along a faulted edge already was.

### Changed
- With Nerd Font icons (`, i`): a fault is a bolt, on its edge and in the faults box's title; the stack screen's tabs (map, code, health) and the requests view's (requests, endpoints, spec) lead with their icons, each in its own colour while unlit; the sections of Problems' details, Health's slowest endpoints and a failed test's likely cause have theirs; and an app's actions menu has its app's icon in its title.

## [1.96.2] - 2026-11-16

### Fixed
- Running one test, or a few, that the suite's last full run didn't have - one written since - said `(0 tests again)`, and a new test that passed didn't show at all. It counts now, and joins the suite's results whether it passes or fails.
- After a restart, a suite showed its last full run's results, as if the tests run on their own since never had. Their results are kept until it runs whole again.

## [1.96.1] - 2026-11-16

### Fixed
- Faults on a frontend's calls did nothing when the browser made them - and a frontend's API calls mostly come from the browser, not its dev server, where lazyrunner's hook was. Now the .NET app they go to applies the fault as they arrive: the hook loads there too (it starts again once) and puts a first middleware in its pipeline for the calls whose `Origin` or `Referer` is the frontend's port; a failed or mocked answer carries the CORS headers the browser needs to see its status. The faults box says where a frontend's faults apply.
- Of several faults on the same calls - the chaos preset sets two - only the first was ever tried, so chaos never failed a call; each one now rolls its own share.

### Changed
- The README's recording shows more: the stack map with the calls moving, a fault and the failures it brings, a search, the Problems screen, the code map and the Health tab, the timeline, the requests view, the durations and the palette. New screenshots of the screens it didn't show.

## [1.96.0] - 2026-11-13

### Added
- Problems (`E`): `m` mutes a problem for the session - off the list and the chip, the header counting them, `u` shows them dim - and `a` groups them by app. Each row has a sparkline of when and a red or amber edge; the details say when it was first seen soon after its app (re)started (`↳ first seen 3s after Orders restarted`). A new one drops in with a flash, and a `fixed?` one sorts last and dims over a second.
- Repeat: a count before `.` repeats a test run that many times, one after another (`3.`); `Alt+.` picks one of the last 5 repeatable actions. The `.` hint pulses when what it would repeat changes.
- Crashes: `Alt+x` shows the focused app's crashes this session - a timeline, then each one's time, exit code and the last error it printed (`y` copies it, `u` starts a held app). A held app's border pulses red once and the status line says so, with its last error; the wait before a restart drains along the title's rule.
- Log levels (`Alt+l`): each category's lines a minute, the loudest categories under them, and the levels drawn as a slider whose knob snaps (and the title flashes) as `Enter` sets one.
- Branch changes (`Alt+g`): `d` shows a settings file's keys that changed (`+` `-` `~`, values masked), each kind has its icon, and a change whose fix ran is ticked off once done (`✓ 2 of 3 fixed`). The status line's chip slides in and glows amber a moment.
- The spec tab: `Y` copies an endpoint as a `.http` request; a form remembers the values last sent (`◆` marks the endpoint); after `Enter` the answer shows under the list - its status, time and body - and `l` opens its request in the requests tab. Methods are pills, and a `↗` rises from the form as it's sent.
- Tunnels: `Alt+q` shows the shared URL as a QR code, for a phone. The title says how many requests came since it was shared, spins while the tool connects, and a shimmer runs along the host as it's copied.
- Faults: presets - a slow network (1-3 s), flaky (20% fail with 503), offline, and 30 s of chaos - and `Ctrl+S` keeps the faults beyond this session. A `↯` runs along a faulted edge on the map, which turns red once its faults answered 10 calls.
- Session: `[` `]` on the checklist's session row pick among the last 3 sessions kept; the resumed apps show as chips while they come up; a resumed column's title types itself in; a handover (an update reopening lazyrunner) keeps where each column was scrolled. The checklist's outline shrinks into the status line as it closes.
- The database screen's rows come in one after another and each server's answer flashes as it arrives; switching screens slides with a little spring.
- Agents: `add_database` adds a connection string to secrets.json as `n` on the database screen does - a copy of one there with another database, not in use yet, or (`switch`, after `confirm`) the one in use. Following an agent, the database screen opens on the connection string it adds or switches to, its row pressed as a click would; installing packages, applying migrations, killing a port's holder and running a task go to their views too, and when the agent asks you first the screen already shows what it asks about. Its instructions tell it to work through lazyrunner's tools rather than by hand, so you see it.

## [1.95.0] - 2026-11-13

### Added
- Faults on the calls between apps: `f` on a stack map box sets a fault on that app's calls to another app (or a host) - a delay, a status it fails with, a dropped connection, or a mock answering with a file's body - for a share of the calls, on a route's prefix. The edge is dashed in amber and says it (`⚡ 500 · 30% /api`); `F` takes them all away. npm apps get them through lazyrunner's call hook, live; .NET apps through a startup hook lazyrunner builds with `dotnet` the first time (a running one starts again once to load it), so no code changes. A failed or mocked call is answered by lazyrunner's fault server (#105).

### Fixed
- A flaky test: its stand-in server answered before it read a request's body.

## [1.94.0] - 2026-11-13

### Added
- `Alt+s` shares the focused app through a tunnel - `devtunnel` or `ngrok`, whichever is installed (`"tunnelTool"` picks one) - run beside it on its port: its public URL is copied as it comes and shows in its title (`⇄ k3x9-47201.euw.devtunnels.ms`). `Alt+S` lets anyone with the link in; `Alt+s` keeps the tool's login required. Again stops it, as does the app being down 10 s, or lazyrunner closing; requests that came through it show `⇄` in `H` (#102).

## [1.93.0] - 2026-11-13

### Added
- A spec tab in `H`: each running .NET app's endpoints from its OpenAPI document (the profile's `swagger` path, `/swagger/v1/swagger.json` or `/openapi/v1.json`), by tag, each saying whether it was called this session and its p95 - and what the app's log has that the document doesn't. `Enter` fills one in - its path, query and header parameters and a JSON body made from its schema - and `Enter` again sends it, any method with its body; the request shows in the requests tab. `y` copies it as curl, `r` reads the documents again (#100).

## [1.92.0] - 2026-11-13

### Added
- What changed for running when the branch changes: of what git says changed, the profile, an app's `appsettings*.json` (the keys whose values changed, never the values), launch settings and project file, an npm app's packages, migrations added or removed and `.env` files. The log sums it up (`main → feature/x: Orders appsettings (2 keys), web package-lock, 1 migration`), the status line says `· 3 changed`, and `Alt+g` (or a click on the branch) lists them with their fixes - `Enter` runs `npm ci`, opens `M` or reloads the profile. The startup checklist's Branch row says what changed since the branch the last session was on; `get_status` has it for agents (#104).

## [1.91.0] - 2026-11-13

### Added
- `Alt+l` on a .NET app: its log levels - the default, EF Core's SQL, HttpClient's calls, ASP.NET Core and its own namespace, each at Trace, Debug, Information or Warning. Picking one restarts the app with it (after lazyrunner's own `--Logging` arguments, so it wins), for this session unless kept with `s`; `x` gives a category back to the app's settings, `r` all of them. The column's title says `Debug` while it differs (#101).

## [1.90.0] - 2026-11-13

### Added
- An app whose profile says `"restart": "onCrash"` starts again by itself after a crash, after a wait that doubles each time (1 s, 2 s, 4 s, at most 30 s), its title counting it down (`↻ 2 · 3s ▰▰▱▱`, `s` cancels it). A crash loop - 3 crashes within 2 minutes - is held until `u`, with a line in the log and a desktop notification; once the app has stayed up a minute its crashes are forgotten. A stop you asked for, a restart, a branch change or a clean exit never counts. `get_status` says `restarting in 4s (2 of 3)` / `held after 3 crashes` (#99).

## [1.89.0] - 2026-11-13

### Added
- `.` repeats the last action that changed something, as in vim: a start, stop, restart or build on the apps it acted on then (not on what has the focus now), `npm ci` or install, a task, a test run (the same suites or test), a request sent again, applying the pending migrations (asking again). The panel's hints say what it would do (`. restart Orders`), the palette lists it first (`Repeat: restart Orders`), and with nothing to repeat it shakes the hints (#103).

### Fixed
- The About box's session time counts from the frame's clock, as the rest of the screen does.

## [1.88.0] - 2026-11-13

### Added
- A Problems screen (`E`, in the bar of screens): every app's errors and warnings, grouped - entries alike but for their ids, times and numbers are one problem, with how many times (rolling up, pulsing as it rises), in which apps (`Orders ×38 · Billing ×1`), when last, and `new` since its app's last run or `fixed?` since it started again. The picked one shows its message, a chart of when it happened this session and an occurrence's lines with their links; `Enter` jumps to it in its column, `n` `N` step through the occurrences, `s` sorts, `/` filters, `v` errors only, `y` copies it as Markdown. A new problem while it's closed puts an `E` chip in the panel (#98).

## [1.87.0] - 2026-11-13

### Added
- Pick up where you left off: when lazyrunner closes it keeps the session for the branch - the apps that were running, the focused and zoomed column, the open screen on the app it looked at with its filters, each column's search and `Alt+d` mode - and the next start offers it in the startup checklist (`Session · 2 h ago · 3 apps were running`, its age coloured, not after a week). With auto-start on it starts those apps instead of all of them (`U` still starts everything), a bar filling along the doctor's edge as they come up; with it off `f` starts them; `i` or `lazyrunner --fresh` starts afresh. The screen comes back once the checklist closes, the resumed columns fading in one after another. `restoreSession` (`,` then `k`) turns it off (#85).

## [1.86.1] - 2026-11-12

### Fixed
- The changelog's long lines were cut off (`…`) since its rail of versions came in: they wrap beside it again.

## [1.86.0] - 2026-11-12

### Added
- The database picker is a screen of its own (`d`, in the bar of screens): each connection string with whether its server answers (checked as it opens, the dot breathing meanwhile) and how fast, the apps on it, its pending migrations and when you last switched to it.
- A stopped column says the app's last start and build (against its usual) and its port - free, or who holds it - and its state breathes faintly.
- The migrations view says what the picked migration (else the next pending one) does, from its file - `CreateTable Invoices`, `AddColumn Orders.Currency` - a drop or delete in red.
- The About box counts this session up: builds (and failed), apps up, crashes, requests, test runs.
- Audit's header ends with a severity bar for the whole stack and the outdated packages by major, minor and patch.
- Marks show the lines around the picked one; the changelog has a rail of versions, what's new since you last opened it lit; the key reference filters (`/`), colours keys by group and lists the ones you use most.

### Changed
- Motion: a screen slides in from its side of the bar, the one it left lit a moment; figures (CPU, memory, the Health readings, the About counts) roll to their new values, a big change tinted green or red; a key that does nothing shakes the hints. None of it with reduced motion.

## [1.85.0] - 2026-11-12

### Added
- The rest of a request's timeline: `]` `[` pick a bar - its log line lit - and `Enter` jumps to that line in its column; `u` edits the URL before the request is sent again, the replay becoming the selection with the baseline kept; a playhead sweeps the timeline as it opens, the bars appearing in the order they ran and the exception's mark pulsing as it passes; the requests running right now are listed on top, their timelines growing until they finish; and `Enter` on a request's rule in the timeline (`~`) opens it in `H`. With `"openTelemetry"` on (`,` then `t`), lazyrunner receives the .NET apps' OpenTelemetry spans (OTLP over HTTP on localhost, `OTEL_EXPORTER_OTLP_ENDPOINT` set as they start) and an instrumented app's request timelines come from its traces - nested, exact, with SQL and URLs, the critical path lit; `get_request` says which (closes #97)

## [1.84.0] - 2026-11-12

### Changed
- A fuller Health tab, after #35's sketch: the header counts the healthy, warning and failing apps and says the stack's last minute (p95, requests a second, 5xx); bars show the stack's share of the machine's memory and CPU, a segment per app; each card says its probe (`● up 12 ms`), its readings against its targets (`△` near, `▲` over) with requests a second, and charts its last minute as a filled braille area with the target dotted across - `v` switches what every card charts - its border red when failing and amber when warning; the picked app's panel shows its targets against its readings, its slowest endpoints with their errors, its alerts and its last profile; and a log of recent alerts and recoveries sits at the bottom. The pointer on a chart says that moment's reading; `,` edits an app's targets right there, kept on this machine (`"healthTargets"`); `s` orders the cards (the profile's order, worst first, CPU, memory, p95) (#35)

## [1.83.0] - 2026-11-12

### Added
- Profiling: `Alt+p` (or `p` on a Health card or a Map box, or `f` on a request in `H` - whose timeline says so when much of its time was in the app) samples a running app's CPU for 10 s (`+` `-` in the chart, `"profileSeconds"`) - a .NET app with dotnet-trace, an npm app with Node's own inspector through lazyrunner's hook (its frames with their file and line) - the process holding its port, while it keeps serving, its title saying `◉ profiling` as a bar fills, `Alt+p` again stopping it. The capture opens as a drill-down of `K`: a flame chart of every thread's time on the CPU, frames coloured by namespace and the hot ones marked, the split by namespace above it and the top frames by self time beside it; `h j k l` move, `Enter` / `Backspace` zoom, `/` finds, `o` opens a frame's file, `y` copies the top frames; it blooms upward as it opens, hot frames tinted warm pulse once, zooming glides with a breadcrumb. The last 10 captures of each app are kept: `[` `]` step through them and `c` compares one with the one before (`▲ +180 ms`). The startup checklist says when dotnet-trace is missing and `f` installs it; an agent profiles with `profile_app` (`wait` for `profile_done`) and reads `get_profile` (closes #83)

## [1.82.0] - 2026-11-12

### Added
- Where a request's time went: its details in `H` draw its timeline from its log lines and when each arrived - the request as a bar (`✗` where it logged an exception), each EF Core command and outbound HttpClient call where it ran with its SQL or URL, a query run over and over as one comb, the time no line accounts for hatched as `in the app`, the longest bar amber, the endpoint's p95 dotted across, an axis of milliseconds. `m` marks a request as the baseline (`★`): another's details compare the two row against row - what differs amber, a digest like `4 rows differ · +180 ms · DB commands 6 → 8` - and draw the baseline's bars as ghosts behind its own. `get_request` gains the waterfall and a `baseline` to compare with (closes #38)

## [1.81.0] - 2026-11-12

### Added
- A Health tab on the Stack screen (`K`, beside Map and Code; `K` opens on the tab used last): a card per app with its p95 latency and 5xx rate over the last minute, its memory and CPU against its targets - braille sparklines with the target dotted across - and the slowest endpoints of the last five minutes as bars, `Enter` opening one in `H`. A reading over its target for a minute is an alert: logged, notified, the app's title flashed and its border red, `! K 1 alert` in the panel, the tab's progress red; `a` acknowledges it (amber) until the app recovers, which the log says with how long it lasted. Memory that keeps growing is an alert too. Targets per app in the profile - `"health": { "p95Ms", "errorRate", "memoryMb", "cpuPercent" }`, else 1000 ms, 5%, 2048 MB, 90% - and `"path"` / `"expectedStatus"` make the response-time probe ask the app's own health endpoint instead of the Swagger page. An agent reads it with `get_health`, and the alerts are in `get_status` (closes #35)

## [1.80.0] - 2026-11-12

### Added
- A Java preset: `"preset": "java"` builds, installs and runs a Maven or Gradle project by its wrapper (`./mvnw`, `./gradlew` - their `.cmd` and `.bat` on Windows) or else `mvn` / `gradle`, its run Spring Boot's (`spring-boot:run`, `bootRun`) or Quarkus' dev mode (`quarkus:dev`, `quarkusDev`) by the plugin its build file names. It's up at Spring's or Quarkus' started line or a server's `started on port`, else its port; `src/**/*.java` and `*.kt` are its code (Quarkus reloads by itself); an exception's line, `ERROR` and Maven's `[ERROR]` lines are its errors; a frame (`at com.shop.Pricing.quote(Pricing.java:42)`) links to its file by its package, the JDK's and the frameworks' frames dimmed. Kotlin services too. The checklist shows `java`, `mvn` or `gradle` and how to get them; a Java app has Java's icon (`jv` without Nerd Font icons); `profile init` adds one for a Spring Boot or Quarkus project, and `profile check` suggests it. Presets' options can now hold by what a file says (`anyFileContains`), and a tool's version is found past a banner or on stderr (closes #92)
- A bar of screens over every screen - Stack, Requests, Migrations, Audit, Tests, Ports, Durations, Timeline - naming them all with their keys, the open one lit: another screen's key, or a click on its name, goes there on the app the open one is looking at (the Map's picked box, the requests' app, the migrations' context, the audited app, the picked suite or port), its column focused; `M` on the Map shows the picked app's migrations, `H` its requests alone. The Map's boxes say what waits on each app in the other screens: migrations to apply `(M)`, failing tests `(T)`, its worst vulnerability `(A)`, 5xx `(H)` (closes #96)
- The build map follows the build: `w` keeps the picked box - and the view - on a project compiling now, moving on to the next one compiling as each is done, and back to the box picked before once the build is over; a running build opens followed, and moving by hand stops it. `B` shows the build's projects alone - built, building and still to build, with their links - without what it doesn't build.

### Changed
- A map's edge that has to go around boxes now runs through the nearest gap between them, not under the whole map, so on a big map you can see where it goes.

## [1.79.0] - 2026-11-10

### Added
- The build as a map (`Alt+b`; `b` on the code map's Code tab; `Enter` on a build in `D`): a .NET app's build over the code map's projects - the running one, else its last. Each project the build compiles is queued, building (spinning), done with its own time (from when what it references was done), failed, or not built; the critical path - the chain of references that decided how long the build took - is in the accent colour, and a row under the keys says `Orders built in 52s · critical path 38s of 52s` or how far a running build is. The picked project says its time against its usual and whether it's on the critical path. It reads the project references and MSBuild's `Project -> output.dll` lines as they arrive, nothing new to install. Each project's own time goes into the durations (`D`, Projects built), and an app's last build is kept for the next session. Agents read it with `get_build`, and following one shows it (closes #82)

## [1.78.1] - 2026-11-10

### Fixed
- A view's keys - the stack and code maps', and every other full-screen view's - no longer scroll sideways when they don't fit: they wrap onto rows of their own between keys, so each key stays in one place and all of them show at a glance. The code map's notes and the lines under it (what the picked part uses, what uses it, its rules) wrap the same way instead of scrolling (#90, thanks @ognjen004028)

## [1.78.0] - 2026-11-10

### Added
- An agent can read every screen: new MCP tools `get_durations` (each build's, start's, install's, suite's and task's last runs and usual time), `get_timeline` (every app's output in the order it came, narrowed by app, words or errors), `get_start_sheet` (an app's command line and environment, secrets masked), `get_checks` (the startup checks, or `rerun` them), `get_marks` (the lines you marked for it) and `get_changelog`. Following an agent, each screen it reads opens - the stack map, the code map, the ports, the audit, the durations, the timeline, an app's start sheet, your marks and the changelog besides the columns, requests, tests and migrations - and `F` after taking the keys back follows again on the screen the agent is at
- `followAgent` is on by default: an agent's call starts follow mode (`, F` turns it off). While the terminal is in the background - minimized, or behind another window - a desktop notification says an agent is at work and what it did, once until you've been back

## [1.77.0] - 2026-11-10

### Added
- A command app (`"type": "command"`): any long-running command - a Python, Go or Rust service, a queue emulator, a script - as a column, with what .NET and npm apps get, each optional. `run` is text or a list of arguments (no shell; its program found on PATH or by its path from `cwd`, a `.ps1` run by PowerShell), and `{port}` in it and in `env` is its `port`, which the ports view and port conflicts see. `build` runs before a start and on `b`, skipped when nothing in its folder changed since its last good build; `install` is what `i` runs. `ready` says when it's up: a port, a line of its output, or a 2xx from a path. `watch` globs name its code, and with restart on code change saving one restarts it. `errors`, `warnings` and `frames` colour and count its lines and make its stack frames links; Go's and Rust's `file.go:42` and `src/main.rs:42:5` are links anyway. Stopping takes its whole process tree down, and the startup checklist says whether its programs are found. The profile check and schema know the new fields, and agents start, build and install command apps through the same tools (#56)
- Presets for command apps, and the first: Python. `"preset": "python"` fills in each field a command app leaves out by what's in its folder - `uv sync` with a `uv.lock`, else `pip install -r requirements.txt` for `i`; a run for Django, `main.py` or `app.py`; its `.venv` first on PATH with `VIRTUAL_ENV` set (no activation script) and `PYTHONUNBUFFERED=1`; `*.py` as its code; tracebacks and `ERROR` lines as errors and their frames as links; its Python's version (and uv's) in the startup checklist. Anything set by hand wins. Presets are data (`projects/presets`): a `presets` folder beside your profiles or a profile's own `"presets"` adds or replaces them, each with `options` for what depends on the folder. `profile init` adds a command app with its preset for a Python folder, and `profile check` suggests it for one without. Command apps also get `path` (folders first on PATH), `tools` (versions in the checklist) and `{cwd}` (#61)
- A Go preset for command apps: `"preset": "go"` installs with `go mod download` (`i`), builds with `go build ./...` (before a start, skipped when nothing changed) and runs `go run .` where there's a `main.go`. `*.go`, `go.mod` and `go.sum` are its code; `panic:`, `fatal error:` and `level=error` lines (slog's text or JSON) are errors, and its frames (`handler.go:42`) links. The startup checklist shows `go version` - a tool's version falls back to `<tool> version` when `--version` isn't one. `profile init` adds one for a folder with a `go.mod` and a `main.go` (#61)
- A Rust preset for command apps: `"preset": "rust"` builds with `cargo build` (before a start, skipped when nothing changed) and runs `cargo run` where there's a `src/main.rs`, with `RUST_BACKTRACE=1` so a panic says where. `*.rs` and its `Cargo.toml`s are its code - not `Cargo.lock`, which a build may rewrite. `error[E…]:`, `panicked at` and `ERROR` lines are errors, `warning:` lines warnings, and its frames (`src/main.rs:42:5`) links; `cargo --version` is in the startup checklist. `profile init` adds one for a crate with a `src/main.rs` (#61)
- Tasks: one-off commands beside the apps - seed the database, regenerate a client - in the profile's `"tasks"` (`key`, `name`, `run`, and `cwd` and `env` when they need them). `:` then its name runs one in the background, the palette saying beside it how its last run went (`✓ 12s`, `✗ 3s · its error`) or how long it has run. Its output goes to the panel's log between a rule with its name and its result - how long it took against its usual time, or its first error line - and the header shows it while it runs. One that took over 10 seconds says when it's done with a notification, and the durations (`D`) keep its times. Agents run one with `run_task` and wait for `task_done`; `get_status` lists them; hooks get `task.passed` and `task.failed` (#56)
- A compose app (`"type": "compose"`): Docker Compose services - the database, a cache, a queue - as one app. Starting it runs `docker compose up` for its `services` (all without them) in its `cwd`, with Docker's own compose file or the one `file` names; its column shows their output, errors coloured and counted, and its title each service's state (`● db` up, `◌` starting, `✗` down, `✓` a one-off that did its job). It is up once each runs, healthy when it has a healthcheck, and a service that changes state says so in the column. Stopping it - or quitting - stops its services (`docker compose stop`), a start waiting for that. The startup checklist says whether Docker is running, `profile check` whether the compose file is there, `profile init` adds one for a folder with a compose file, and agents see the services' states and ports in `get_status`. Compose's `db-1 |` prefix becomes a thin gutter in the service's colour, its name where the service changes; a starting service's dot breathes. On the stack map a compose app's box lists its services, and a database service (postgres, SQL Server, MySQL...) is the database box, Enter on it going to the app it runs in (closes #56)
- A task running shows in the header with a spinner and, once it has passed before, a bar against its usual time (`▰▰▱▱ ⧗ 12s`) - the terminal tab's and taskbar's progress too. One that passes glints green and its output folds away (the log file keeps it); one that fails pulses red and stays in the header with its first error line until it's clicked away. The palette's tasks have an icon of their own
- A command app's line that made it up is outlined green for a few seconds, and its icon is its language's by the program it runs (Python, Go, Rust, Node.js) - Docker's for a compose app
- A command app's install: `setup` runs before it while none of its `path` folders is there (Python's pip options make the project's `.venv` first, so packages never land in the global Python), and `installFrom` names the files it installs from (`uv.lock`, `requirements.txt`, `go.mod`) - when they change since lazyrunner's last install, the startup checklist's packages row (its `.venv` in it) and the panel say it's due. `ready` takes `"orPort": true` with a line: up at the line or once the port listens, whichever comes first - Python's preset is up at uvicorn's, Flask's or Django's line, else its port. `path` takes `~/` folders, and Rust's looks for `cargo` in `~/.cargo/bin` (#61)
- Command apps by their language: a library's stack frames (site-packages, Python's and Go's own sources, Go's module cache, the cargo registry) are dimmed so the app's own stand out, and a Python traceback counts once, at its exception line. A `cargo build` moves its bar with its `Compiling` lines. The startup checklist shows tools as capsules (`python 3.12.1 · uv 0.5.1`), says how to get a missing one (`winget install astral-sh.uv`), and gives a command app's row its language's icon - without Nerd Font icons a `py`/`go`/`rs`/`js` chip, in its title too. A preset `profile check` would suggest shows in the start sheet, dimmed, until it's set (closes #61)
- A compose app's published ports (from `docker compose config`) are in the ports view and port conflicts - a port Docker itself holds is its own services, never killed - and the start sheet's env overrides reach `docker compose ps` and `stop` as they do `up`. Desktop notifications come only while the terminal doesn't have the focus, when it says (#56)

## [1.76.0] - 2026-11-09

### Added
- A code map, the stack view's Code tab (`K` then `Tab`; on the Map, `c` opens it on the picked app's projects): what depends on what in the code, both sides of the stack. It opens on the apps, linked when one's code uses another's and dashed with how many projects two share; `Enter` shows an app's projects - the .NET projects linked by their project references, each with what it is, its framework, files and packages; the TypeScript projects - an Nx workspace's, or the app - linked by their imports through the `tsconfig` paths, a lazy route dashed - and `a` all of them. `Enter` goes inside a project (a .NET project's namespaces linked by their usings, a TypeScript project's folders by their imports) and inside a folder (its NgModules and components, linked by their `imports: [...]`), what a level uses from elsewhere dashed with where it is; `Backspace` back out. In an Nx workspace, `nx graph` adds the dependencies only Nx knows of, dashed in blue. Cycles are red and `c` steps through them; a link a rule doesn't allow is yellow - the profile's new `layers` (`mustNotReference`) or Nx's module boundaries (`depConstraints`). For a big map: `/` searches every level and the source files by name, and `Enter` (or `g` on the picked box) shows its graph - all it depends on and all that depends on it; an edge another way already implies is hidden (`r` shows them); `f` keeps the picked box's neighbourhood with its own lines (on by itself for a big level); `z` zooms out to compact boxes, then just the names with the picked box's lines, `Z` back in; `t` hides the test projects; crossing lines hop each other and the picked box's are drawn on top; a minimap shows where you are. Under the map, what the picked box depends on and what uses it, by name, what a change to it affects, its tags and the rules it breaks. With motion on, a level zooms in or out, its edges draw in outwards from the picked box, and focus dims what it hides before it goes. Each file is read again only when it changed, the rest kept in the state folder. The MCP's `get_dependencies` gives an agent the same: the apps (and what they share), projects, cycles and rule breaks, or what one part - or a source file's - depends on and what uses it, with the way to each (#89)

## [1.75.0] - 2026-11-09

### Added
- A stack map (`K`): which app calls which, and how those calls go. The apps are boxes in columns by who calls whom, with the database after the apps that use it (their projects reference EF Core or a SQL client, or their requests ran commands). The edges come from the calls the .NET apps really make - lazyrunner turns on HttpClient's log for the apps it starts and maps each call's port to the app listening there - and the npm apps lazyrunner starts, through a small Node hook (`NODE_OPTIONS=--require`) that writes a line for each call their dev server's proxy makes. Until an npm app's calls are seen, its own config naming another app's port (`proxy.conf.json`, `environment.ts`, `.env`) or the profile's new `dependsOn` declares them. Each box says as much as fits - how long the app has run, its CPU and memory, its requests or proxied calls a minute with their p95 and failures, its errors and warnings, its slowest endpoint and last build or its npm script; the database its commands, the slowest and possible N+1s - and with many apps just the name and state, so nothing overlaps. A box says what its app is doing, building included. Each edge is cyan with calls, red with a failure in the last minute, and says how many it carries; under the map, every edge's calls, p95 and failures. `h` `j` `k` `l` choose an app, `Enter` goes to its column. With motion on, the edges draw in, a dot travels along each one that carries anything (yellow on a failing one, cyan to the database) and a new failure pulses its edge twice. The MCP's `get_stack` gives an agent the same map, with each edge's last minute and the newest failed calls (#51)

## [1.74.0] - 2026-11-09

### Added
- A failure's likely cause. Each test run keeps what it ran on, so a failed test that passed in an earlier run says what changed in between - git's diff between the two runs' commits, and the files that differed on top of them. Under the failure (and the picked test, `l`), `LIKELY CAUSE · changed since it last passed (09:41)` lists the changed sources as links: those its stack goes through first, then those of its project and the ones it references (`Orders.Tests ← Orders.Core`, the look of the affected suites' why), then the rest. It's left out rather than guessed when the test never passed in the runs kept or a commit is gone. `y` copies it with the failure, and the MCP's `get_test_results` gives each failure its `likely_cause` (#34)

## [1.73.1] - 2026-11-06

### Fixed
- Picking a test in the tests view (`l`): a test name too long for the list scrolls sideways instead of losing its start to `…`, and so does the line above it (the suite's name and how many tests it has) when the pane is narrow

## [1.73.0] - 2026-11-06

### Added
- Run what a change affects. Every whole run of a suite keeps what it ran on, so the tests view can tell which suites what changed since affects: a .NET suite through its own project and the ones it references, directly or not (a build file no project owns, such as `Directory.Build.props`, affects all of them), an npm or Nx suite through its own folder. `v` has a fourth list, affected, that keeps every suite but dims the others, ends each affected row with a `●` (an amber `?` where it can't be told, which runs with them), and says `affected 2 of 6` or `nothing changed since the last runs`; `Alt+r` runs the affected suites. A suite's details say why under its run cells - `AFFECTED BECAUSE`, `Orders.Tests ← Orders.Api ← Orders.Core`, then the changed file, a link - and the MCP's `list_tests` marks `affected` with its why, `run_tests` takes `affected: true`. With motion on, the why assembles hop by hop, the left-out rows fade as the list switches, and a suite that becomes affected while the view is open gets a sweep before its `●` lands (#78)

## [1.72.1] - 2026-11-05

### Fixed
- The clock that marks what's queued (tests, migrations) showed as a solid disc in Cascadia Code NF and Cascadia Mono NF, whose Font Awesome clock is drawn filled: it's the Octicons clock now, which both Nerd Fonts draw as a clock

## [1.72.0] - 2026-11-05

### Fixed
- The audit view's scans no longer slow the whole machine down. Each `dotnet list package` starts an MSBuild worker per core, and with several apps and both commands at once they took every core and gigabytes of memory - their workers lingering for minutes after. Now the scans run below normal priority (what they start inherits it), MSBuild's workers end with them, a .NET app's two commands run one after the other, and two apps are scanned at once by default instead of three (`+` raises it) (#79)

### Changed
- A column's title moves as its app changes state (not with reduced motion): coming up fills its chip green from the left, stopping drains the colour it had from the right, a crash pulses it twice
- An empty column says what its app is - `not started yet`, `stopped · started 10:42`, `exited · code 1`, `couldn't start` - and the focused one what starts it, as before
- The panel's log keeps each line's mark (`✓` `×` `!` `▸`) in a column of its own, the newest line slides in from the right, and a line too long for the panel scrolls sideways instead of being cut
- The settings (`,`) are switches - a green `●` on, a dim `○` off - grouped under Startup, Running, Display and Integrations when the terminal has room
- The palette's Settings entry has the settings icon (it had Help's `?`)

## [1.71.0] - 2026-11-05

### Added
- The panel's header has an `A` chip for what an audit scan found since the audit view was last open (`A 3 new findings · 1 critical`), and while the audit or the migrations view is closed, a chip for what it does in the background (`A ⠋ scanning 2 of 5`, `M ⠋ checking · 2 left`); a click opens the view
- `e` in the audit view puts each vulnerable package's advisory on a line under it: `└ title · fixed in 13.0.4 · +2 more`

### Changed
- Durations (`D`) is full screen like the other views: `j` `k` pick an item, and its details show its runs as a taller chart that grows in as it's picked and each run listed - when, how long, failed or not; the header names the item that slowed down most
- Every full-screen view starts the same way: its name in a chip, its keys on the row under it - the timeline's keys moved up from the bottom - and keys that don't fit scroll sideways instead of being cut off at the edge
- A column's title that doesn't fit leaves out the app's port before its state is cut
- A long output line wraps at a space or punctuation when one is near the edge, so words and paths stay whole

### Fixed
- The requests view's header said `1 errors`

## [1.70.0] - 2026-11-05

### Changed
- The audit view (`A`) scans three apps at once, and an app's two commands side by side; the header names those scanning and counts them off (`2 of 5 done`). `+` and `-` change how many (1 to 8, saved as `auditParallelism`) (#79)
- The migrations view (`M`) checks three DbContexts at once - a migration that's applied or reverted still runs alone; `+` and `-` change how many (1 to 8, `migrationParallelism`)
- A scan or a check that fails beside others goes again on its own once the rest are done, before it counts - a feed or a database may refuse a burst it would answer one at a time; a scan that fails for good keeps the one before, and its time

## [1.69.2] - 2026-11-05

### Changed
- The port map (`P`) shows its keys under its header, as the other views do, and its status line under the occupancy strip; `!`'s question takes the keys' row while it asks (#81)

## [1.69.1] - 2026-11-05

### Fixed
- The audit view's `new` chip sits after a finding's severity now (`▕HIGH▏ new`), so a package's name keeps its whole column instead of losing it to the chip (#79)

## [1.69.0] - 2026-11-05

### Added
- `P` opens the port map, full screen: every port the apps want and who really holds it. Its header counts the conflicts, an occupancy strip gives every port at a glance, and the table - the conflicts first - has the port, its app, the process holding it (PID and command line), its state (`●` free, `◐` its app, `×` held by other, `∅` reserved by Windows), for how long, who held it over the last minute (on a wide terminal) and what to do (`! stop it · since 09:39:58`). The ranges Windows reserved are listed under it, and a status line says what's wrong (#81)
- In it `!` stops what holds the picked port (after a yes; its row dims and spins until the port is free), `Enter` goes to its app's column, `w` opens it, `r` reads the ports again and `y` copies what frees the reserved ranges (#81)
- While it's closed, a stopped app's port that something else has taken puts `! 5001 taken` in the panel's header, lighting up once; a click opens `P` on it (#81)
- It moves (not with reduced motion): the strip fills and the rows come in as it opens, a port that changes flashes, a new conflict slides in with a red edge that pulses twice (and while `!` asks about it), and a freed port wipes out what held it while `● freed` draws in, then flashes green (#81)
- The MCP's `get_ports` gives an agent the same table (#81)
- `I` in the audit view installs many fixes together, after asking which - `c` the critical ones, `h` high and up, `m` moderate and up, `a` all; the question says how many each takes and how many are a new major. The app stops once, an npm app's fixes go in one `npm install` (#79)

### Changed
- The audit view moved from `O` to `A`, for Audit (#81)
- With no port in the way, `!` opens the port map instead of doing nothing (#81)
- The key reference says what capitals are: all apps, or a tool (#81)

### Fixed
- In the audit view a long package name no longer runs under its `new` chip or into its version: it ends in `…` before them (#79)

## [1.68.1] - 2026-11-05

### Changed
- The audit view (`O`) follows its concept more closely: a vulnerable row has an edge in its severity's colour and its severity framed (`▕HIGH▏`), an outdated-only row is dimmed, the packages' title says `/ filter`, the apps' list notes how packages are counted, and a `R` that scanned several apps ends with one line in the log - `▸ Audit finished in 3.8s · 12 packages · 3 high · 1 critical` (#79)
- And it moves more (not with reduced motion): the selection glides between the packages, the header counts the apps off while `R` scans (and pulses a count a scan adds to), a resolved row fills green from the left, a `new` chip blinks once, a fix being installed spins in its row and one that failed pulses it red, `y` lights the command it copied, `/` lights what it matched, and the last scan's age turns amber after a week and red after a month (#79)

### Fixed
- The audit view's details no longer cut off a long row beside the table - the folder `i` runs in, the major-version warning, another advisory's title: they wrap at their words (#79)

## [1.68.0] - 2026-11-04

### Added
- `O` opens the audit view: each app's outdated and vulnerable packages, the worst first, with their advisories and the command that fixes each (`y` copies it, `i` installs it after a yes, `o` opens the advisory). `r` scans the selected app, `R` every app - `dotnet list package` for a .NET app, `npm audit` and `npm outdated` for an npm one - in the background, and only when asked; the last scan is kept and the view opens on it, says what it fixed since the one before and marks what's `new` (#79)
- A column's title says `⚠ 2 high` while its app's last audit found something high or critical, the startup checklist has a Vulnerabilities row from the kept scans (`f` opens `O`), and the MCP's `get_audit` gives an agent the scans with their fixes (#79)

## [1.67.2] - 2026-11-03

### Changed
- The migrations view (`M`) opens on the DbContext with the newest pending migration, else the one with the newest migration, instead of the first

### Fixed
- In the start sheet, the picked variable's value scrolls sideways when it's longer than its room (a revealed secret, a long connection string), as the other lists' rows do

## [1.67.1] - 2026-11-03

### Fixed
- In the tests view, a suite's counts read `✓12 ×13 ≈1` again without spaces, in marks narrower than a cell: with Nerd Font icons the check ran into the number, and `✗` and `↻` weren't in every Nerd Font

## [1.67.0] - 2026-11-03

### Added
- Environment overrides, from the start sheet (`e`): what an app gets on this machine on top of what it's started with, kept in lazyrunner's state and never in a shared file. `a` adds one, `Enter` overrides the picked variable (a user secret through its variable), `d` drops one, `b` keeps one to this branch, `s` moves one that looks like a secret into the user secrets; `v` shows only the overrides and `V` copies them as what they change. A .NET app gets them as `dotnet run -e`, which beats its launch profile; an npm app in its environment. The column's title says `env*`, and `get_status` lists them (#80)

### Changed
- The start sheet lists the app's environment as one list, each variable with where it comes from (`launch`, `profile`, `secrets`, `override`) and what it hides; a secret's value wipes in when `Space` shows it (#80)

### Fixed
- The start sheet showed the profile's `env` as if it applied where the launch profile sets the same variable; `dotnet run` gives the launch profile's precedence, and the sheet now says so (#80)
- In the tests view, a suite's counts put a space after each mark (`✓ 12  ✗ 13  ↻ 1`): with Nerd Font icons the check ran into the number

## [1.66.0] - 2026-11-03

### Changed
- The startup checklist is laid out as the concept in #37 has it: a header with the project, a bar of the checks done, the counts, how long they took and the slowest; the groups Environment (with lazyrunner's version), Project (the profile, the ports, the branch), Database, Packages and Update, each under a header line with its worst result and time, all open unless the terminal is too short; `FIX` tags; the picked check's details beside the list (under it when narrow); a legend and the keys (#77)

### Fixed
- The startup checklist's selection starts on the first row, and `j` / `k` follow the rows as they're drawn instead of the order the checks ran in (#77)

### Added
- In the startup checklist, `n` / `N` jump to the next and previous problem, `f` fixes the picked check or the first problem, and `i` ignores a problem for this run (#77)
- The startup checklist moves (not with reduced motion): the selection bar glides between the rows and flashes going round the end, the header's counts tick up a check at a time and pulse when they change, each check's mark lands bright as it finishes, and a bar with an hourglass drains with the countdown to the start (#77)
- In the startup checklist a click picks a check, and a click on its `FIX` tag runs the fix; a click inside it no longer continues (one outside it still does) (#77)

## [1.65.0] - 2026-11-02

### Added
- A suite's last runs as a row of cells with its times as a braille line two rows high under them, the usual dotted across, amber where a run was slower than the usual; `[` / `]` pick a run - when it finished, its counts, whether it ran on the same code, the tests that failed in it (#32)
- Each suite's row in the list shows its last time and a line of its last times; the failures start with `FAILURES 13` and a `NEW 3` badge (#32)
- Backend, Frontend or an app shows its suites' runs as a grid, the newest on the right, their lines on one scale; the project's run history (time, passed, failed, how long) is under the list (#32)
- `/` in the tests view narrows the list by name, `Alt+f` runs the flaky tests again, and a run just finished glints in (#32)

## [1.64.0] - 2026-11-02

### Added
- Test history: each suite's last 20 runs, test by test, with the code they ran on. A failure is new or known, a test that failed and passed on the same code is flaky, one passing again after a failure is fixed; the tests view says `✓214 ✗13 ↻1` and `3 new`, splits the failures `(3 new · 10 known)` with the new ones first, and lists the fixed and the flaky tests (#32)
- Every test shows its last runs as a strip, two runs a cell, the newest on the right - in the details and beside each test to pick (#32)
- `v` in the tests view lists all the suites, those with failures, or those with flaky tests; the panel's chip counts the new failures, and `get_test_results` marks each failure `new` and `flaky` (#32)

## [1.63.0] - 2026-11-02

### Added
- `c` in the startup checklist copies it as a Markdown report for an issue: lazyrunner's version, the project and its apps with their ports and folders, each check's result and time, and what fixes the problems, secrets masked as in the diagnostics zip (#37)

## [1.62.0] - 2026-11-02

### Added
- The startup checklist fixes what it finds: `j` / `k` pick a check, `f` runs its fix - `npm ci` for missing or stale packages, stopping what holds a port, the database picker, checking again, or copying `net stop winnat; net start winnat` for a port Windows reserved - and `a` runs every safe one in turn (#37)
- Its checks are grouped and timed, each with a bar of its time against the slowest; a group that passed folds while another has a problem, a failed check has a red edge and a warning an amber one, and a fix that worked flashes green while one that didn't pulses red (#37)
- At startup a failed check holds the start until it's fixed or `Enter` starts anyway; once nothing blocks it, it counts down to the start (`Esc` holds it) (#37)

## [1.61.0] - 2026-11-02

### Added
- With `Alt+d` on, `Enter` lists what was fixed: the last run's errors and warnings that didn't come back, with their links (#54)
- A run with new errors puts a chip in the panel's header, `1 Orders +2 new errors`: the column's number or a click shows them with `Alt+d`, on the first one (#54)
- A good build says how its warnings changed since the last good build - `12 warnings (+3)` - and lists the new ones in its column; each warning counts once (#54)

## [1.60.0] - 2026-11-02

### Added
- `Alt+d`: what's new since an app's last run, in the focused column. The lines the last run printed too dim - times, durations, ports and ids left out of the comparison - and new ones keep their colour, `▲` before a new error or warning, `●` before any other new line; the top row counts them (`+2 new errors · 3 fixed · 41 new lines`, `fixed?` until the app is up) and `n` / `N` step through them. The rail marks only what's new and sends its ember only for a new error; the last run is kept in the state folder, so the first run after lazyrunner opens again compares too (#54)

## [1.59.0] - 2026-11-02

### Changed
- lazyrunner's MCP answers are compact JSON, and `get_logs` and `get_request` give their log lines as one text, each line after its number, instead of an object per line - the same answers for far fewer tokens. Anything that read `lines[].seq` reads `text` now (#76, #75, thanks @ognjen004028)
- The requests view and `get_requests` sum up paths with a user's name in them (`/api/users/image/jo@contoso`) as one endpoint, `{id}` (#76, #75, thanks @ognjen004028)

## [1.58.0] - 2026-11-02

### Added
- The migrations rail starts each month with a `┼ Apr 2026` tick - after a gap, how many months on - and each migration shows its day beside it (#39)
- After a failed migration, the rest of the way to the target stays cracked (`⠅`, red) (#39)
- A history the database couldn't be read for is drawn dashed, with `◌` nodes and no bead, instead of a bead above the oldest migration (#39)
- The status bar shows `○ 3` beside the database while migrations are pending on it (#39)

## [1.57.0] - 2026-11-02

### Added
- Migrations as a timeline (`M`): a context's migrations on a rail, oldest at the top - `●` applied, `○` pending, dates from their ids with a gap where months pass, the older ones folded - and the database as a bead, **database is here**. Choosing a target lights the path to it: green flowing down to apply, amber flowing up to revert, `⚠` on what reverting likely loses (named in the confirmation too). While `dotnet ef` works the bead travels a node a hop as each migration is done - in turn, catching up when several finish at once - and breathes between them; nodes fill or empty with a glint, the list shows a `▰▰▱▱ 2/4` bar, a shimmer runs along the stretch once done, and a failure pulses red with its reason on the node (#39)

## [1.56.1] - 2026-11-02

### Fixed
- Holding ↓ or ↑ in the command palette moves the selection smoothly: the bar keeps a row behind the key instead of stalling and then jumping (#74, thanks @ognjen004028)

## [1.56.0] - 2026-11-02

### Added
- The timeline's activity strip: down its right edge, one lane per app over the whole stretch kept - oldest at the top - each cell shaded by how many lines the app logged then, red where one was an error, and an edge beside the time the rows on screen cover (dim while following, cyan when scrolled back). It follows the search and the level filter, so `level:error` shows where errors cluster (#53)

## [1.55.0] - 2026-11-02

### Added
- The timeline brackets a request's lines: a faint rule above its first line with its method, path, status and time, `│` down its lines and `╰` on its last, `┆` beside other apps' lines that came while it ran. Its own lines by RequestId, or the lines it logged while it ran when no other request ran with it (#53)

## [1.54.0] - 2026-11-02

### Added
- The timeline searches and filters: `/` narrows it to lines holding some words, `app:orders` to an app's lines, `level:warn` to warnings and up - together as you like; `f` cycles the levels as in the columns, and the header says how many lines of all are shown. `Esc` shows every line again (#53)

## [1.53.0] - 2026-11-02

### Added
- The timeline (`~`, or the palette): every app's output in one list, in the order it came - each line tagged with its app and coloured by its level, a quiet stretch of more than 3 s shown as a dim `· 4.2 s ·` row so bursts stand apart. `j` `k` scroll, `G` follows new output, `Enter` jumps to the picked line in its own column (#53)

## [1.52.0] - 2026-11-02

### Added
- A request's log lines are exactly its own: lazyrunner starts the .NET apps with their console log's scopes on (`--Logging:Console:IncludeScopes=true`) and matches each line to its request by `RequestId`, so overlapping requests no longer mix and the details panel drops "possibly mixed" for them. The scope lines stay out of the columns; an app that logs no scopes keeps the time-window match (#21)

### Fixed
- The self-update tests' local server closes each connection gracefully, so a download can't be cut short on a busy Windows runner

### Changed
- The demo workflow uses `actions/setup-dotnet@v6` and `actions/setup-node@v7` (#72, #73)

## [1.51.0] - 2026-11-02

### Added
- Test watch runs only the .NET test projects a save affects: the saved file's project is theirs or one they reference, directly or not; the log says why - `Orders.Tests (references Orders.Core, which changed)`. A file no project owns (`Directory.Build.props`) still runs them all (#40)

## [1.50.0] - 2026-10-30

### Added
- Test watch shows its countdown: while a save waits for the quiet, a capsule beside `◉ WATCH` (the tests view's header, the panel) drains over the real 400 ms and fills again on the next save; a suite the watch queues gets one sweep across its row. With reduced motion, `rerun in 0.3s` and no sweep (#40)

## [1.49.0] - 2026-10-30

### Added
- A watched suite (or its pinned test) that turns red, or green again, gets a desktop notification: `Cart.Tests fails now` / `adds_the_new_item in Cart.Tests passes again`. A run that stays the same colour notifies nothing, and a red suite whose failed tests pass is only green once all of it has run (#40)

## [1.48.0] - 2026-10-30

### Added
- Pin-watching one test: in the test picker (`l`), `a` watches only the picked test - a save runs just it, the tight loop for a new test. The suite's row and the header say `pinned: <test>`; `a` on it again stops, `a` on the suite (or `A`) watches all of it again, and a pinned test that's gone after a rename stops being watched (#40)

## [1.47.0] - 2026-10-30

### Added
- Test watch: `a` in the tests view watches the selected suites, `A` all of them. A watched suite (`◉`) runs again when its code is saved, once saving is quiet for 400 ms - a green one whole, a red one its failed tests, then, if they pass, whole. .NET suites follow the profile's watch folder, npm and Nx ones their own. A running suite is never cancelled (a save during its run runs it again after); one log line per batch of saves; `◉ WATCH 2` in the tests view and the panel. For this session only; an agent sees what's watched in `get_status` (#40)

## [1.46.0] - 2026-10-30

### Added
- `p` (the `x` menu, the palette): run the focused app on another launch profile - a .NET app's, with their URLs - or npm variant. `Enter` restarts it on the one picked, remembered for this branch in lazyrunner's state (not the shared profile); its column's title says so (`Orders · Orders-Https`), its port follows, and picking the profile's own forgets the choice (#50)

## [1.45.0] - 2026-10-30

### Added
- The rail shows how fast the app logged each stretch: its ordinary rows, dim ticks until now, are braille - a dotted line at the app's usual pace, fuller where it logged twice as fast or more, brighter where a burst came (eight times or more, a compiler's report, say). Errors, warnings, matches and marks keep their colours (#69)

## [1.44.1] - 2026-10-30

### Fixed
- `G`'s shimmer on the rail starts from where the view was as the view glides home, runs down the map to where the bracket starts, then down the bracket to its `▼`; it started only once the glide had ended, from next to the `▼`, so a long log showed just its last row (#69)

## [1.44.0] - 2026-10-30

### Added
- The rail's top end dims while an app's buffer drops its oldest lines, so the rescaling map reads as that end moving; it clears a moment after the last one (not with reduced motion)

### Fixed
- A rail showing for the first time no longer counts what the column had before as new: no ember for an old error, no dimming for lines dropped earlier (#69)

## [1.43.0] - 2026-10-30

### Added
- The rail moves: a new error that lands off-screen, while a column is scrolled back, sends an ember from the bracket to its mark - the mark waits, dim, until the ember eases into it, then settles in (a burst sends one, at most one every 750 ms, its tail longer for each error it carries); as `G` snaps the view back to live, a shimmer runs down the map from where the view was and hands over to the bracket's `▼`; a search's jump pulses its row once, bright then fading. In the theme's focus colour, so light themes show it too; none of it with reduced motion (#69)

## [1.42.0] - 2026-10-30

### Added
- The rail previews and drags: the pointer on a row of a column's rail shows the line a click there brings into view, over the column in the line's own colour, and a drag along the rail scrolls the column as it goes (#69)

## [1.41.2] - 2026-10-30

### Fixed
- A label too long for its place scrolls sideways to show the rest, as a selected row does, instead of being cut with … - the update check's line in the About box, the startup checklist's details, the panel's notice line, and a column's title and its info line. Several scroll at once; what names the line (a check's name, an app's chip) stays put (#71, thanks @ognjen004028)

## [1.41.1] - 2026-10-30

### Fixed
- A spinner of your own spins while an app starts too (`starting`, `compiling` in its title), where lazyrunner's blinking dot was (#70, thanks @ognjen004028)

## [1.41.0] - 2026-10-29

### Added
- The start sheet (`e`, in the `x` menu and the palette): what the focused app is started with - the command line and its folder, the launch profile (its URL and variables) or npm script, the profile's `args` and `env`, and the user secrets with their values masked (`Space` shows one for 5 s; a connection string reads `database @ server`). A part that changed since the app started says so, and `r` restarts it; `y` copies the sheet, secrets masked
- `"env"` in a profile's app: environment variables the app gets on top of lazyrunner's own (#55)

## [1.40.0] - 2026-10-29

### Added
- Hooks: your own commands, run when something happens - `"hooks": [{ "on": "tests.red", "run": "..." }]` in `lazyrunner.config.json`. The events: an app up or crashed, a build passed or failed, tests green or red, migrations applied, an update installed (`"app"` narrows one to an app). A hook runs in the background with what happened in `LAZYRUNNER_*` variables; one that fails or runs past 60 s says so in the log. `lazyrunner hook test <event>` tries them (#57)

## [1.39.0] - 2026-10-29

### Added
- A rail in place of the scrollbar: a map of all a column's lines - errors red, warnings yellow, search matches cyan, marks magenta, the rest dim ticks - with a bracket on the lines on screen (`▼` while it follows new output). A click on it jumps there. A narrow column gets the map alone (#31)

## [1.38.0] - 2026-10-29

### Added
- A spinner of your own, as lazygit's: `"spinner": { "frames": ["◐", "◓", "◑", "◒"], "rate": 120 }` in `lazyrunner.config.json`, for every project or in a project's section for that one. It spins wherever lazyrunner's would; one that can't be used says why in the log, and lazyrunner's own spins (#64, thanks @ognjen004028)

## [1.37.0] - 2026-10-29

### Added
- Your own themes (`themes/` in the settings folder) are listed apart in the theme picker, after the built-in ones: Custom dark, then Custom light. A theme of yours with a built-in one's id is listed as yours (#65, thanks @ognjen004028)

## [1.36.0] - 2026-10-29

### Added
- The diagnostics zip's path in the log is a link: Alt+click on it (a click, with `, l` off) shows the zip in its folder - selected in Explorer (#66, thanks @ognjen004028)

## [1.35.2] - 2026-10-29

### Fixed
- A held key acted over and over - a held `f` in the settings flicked reduced motion on and off. It acts once now; moving and scrolling (`j` `k`, the arrows, `PgUp` `PgDn`…) still repeat, and so does typing in a prompt (#67, thanks @ognjen004028)

## [1.35.1] - 2026-10-29

### Changed
- The bug report zip is now the diagnostics zip, and moved from the settings to the About box, under Report a bug (`,` `A` then `z`, or the palette), so the two bug reports aren't mistaken for each other. It goes into the state folder's `diagnostics` (#68, thanks @ognjen004028)

## [1.35.0] - 2026-10-29

### Added
- A bug report (`,` then `b`, or the palette): a zip with lazyrunner's and the tools' versions, the apps and their states, the settings and the profile with their secrets masked, each app's recent output and lazyrunner's log, and the screen as a picture - ready to attach to an issue (#22)

## [1.34.0] - 2026-10-29

### Added
- "New since you looked" chips in the panel's header: `H 3 new errors`, `T 2 suites done · 1 red`, `M 1 pending` - what happened in the requests, tests and migrations views since each was last open. The view's key or a click on the chip opens it on the first new thing; having it open clears the chip. A chip pops in once, then stays still (#49)

## [1.33.0] - 2026-10-29

### Added
- MCP for everything the keys do: `list_actions` names every action and setting, `run_action` runs any action by its key, `press_keys` presses keys for what no tool covers (answering with the screen; it waits while you type in a prompt), and `switch_database`, `install_packages`, `apply_migrations`, `kill_port_holder`, `set_setting` do those by name. What can't be undone or takes something from you needs `"confirm": true` (#62)

## [1.32.1] - 2026-10-29

### Fixed
- An empty column's hints (`u starts it`, `b builds it`, `U starts all`) start in one column, the block centred, instead of each line centred on its own

## [1.32.0] - 2026-10-29

### Added
- Follow mode (`F`): the screen follows an agent working over MCP - the column whose output it reads, scrolled to the lines it read; the requests view with its filters; the tests view on its suite; the migrations view - and outlines what it read for a few seconds. Your keys rest meanwhile (all but `F` and `Ctrl+C`), the header says whom you follow and the keys row tells its last calls. `F` again gives you the keys back and the screen as it was; where the agent took you stays in the jump list. `followAgent` (`, F`) starts it when an agent calls (#63)

## [1.31.0] - 2026-10-29

### Added
- A jump list: `Ctrl+O` or `Alt+←` goes back to where you were before a jump, `Alt+→` forward again. A view opened (`H` `T` `M`), `gg` / `G`, a search match, a mark or a scroll of more than half a page is a jump; where you land flashes, and the header shows `↶ 3/12` while there's somewhere to go back to. Also in the palette (#48)

## [1.30.0] - 2026-10-29

### Added
- Notes on marks: `a` in the marks box (`'`) writes one for the selected mark, shown in the box and in the log when `[` / `]` jump to it; `y` there copies every mark, oldest first, as a timeline (time, app, note, line) for a ticket or a chat. The box lists the marks oldest first across the apps; notes go with their marks (#58)

## [1.29.0] - 2026-10-29

### Added
- Empty places say what fills them: a stopped app's empty column its keys (`u` starts it, `b` builds it, `U` starts all), a column whose filter or search hides every line what hides them and how to show them again, and the marks box (`'`) opens with no marks to say how to make one (#60)

## [1.28.0] - 2026-10-29

### Added
- More Nerd Font icons: a column's state (up, watching, stopped, exited) and its warnings, level filter and search chips; the header's "all up" and "stopped"; an icon in every box's title; one for each startup check; sun and moon on the theme picker's groups and a pin on the project's own theme; one for each way to copy a request; the durations' trend arrows. Plain symbols (`, i`) and the terminal tab's title stay as they were

## [1.27.0] - 2026-10-29

### Added
- The command palette remembers what you ran: with nothing typed, the last five come first under Recent, and of two equally good matches the one run lately wins. Kept per project (#59)

## [1.26.0] - 2026-10-29

### Added
- `Alt+j` / `Alt+k` move the selection in the command palette and the theme picker, where a plain `j` or `k` types; `Ctrl+J` / `Ctrl+K` too, in terminals that send them as such (#47)

## [1.25.1] - 2026-10-28

### Fixed
- `r` in the startup checklist stays the checklist's: pressed again while a retry runs it does nothing, and with nothing to retry it only closes the checklist - it no longer goes on to restart the focused app (#46)

## [1.25.0] - 2026-10-28

### Added
- Marks: `m` marks the line at the bottom of the focused column (or the search match it is on; again unmarks), `[` / `]` jump to the older / newer mark, and `'` lists every column's marks - Enter jumps to one, `d` unmarks it. Marked lines show a `▌` in the margin; an app's marks go when it starts again (#30)

## [1.24.0] - 2026-10-28

### Added
- Search filters, and takes a regex: while typing, `Tab` shows only the matching lines (a dimmed line either side as context; the column's top row says what it hides), `Alt+r` takes the query as a regular expression (one that doesn't compile is searched as plain text, and the prompt says why), `Alt+c` minds case. The prompt counts the matches as you type, and `/` again brings the column's last search back (#29)

### Fixed
- `n` / `N` step only through the lines a column shows, so with a level filter (`f`) they no longer jump to a hidden line

## [1.23.0] - 2026-10-28

### Added
- `f` filters the focused column by level: errors only, warnings and errors, info and up, then all lines again. An entry's level counts for its indented lines too (an exception's stack stays with it), the column's top row says how many lines it hides, its title shows the filter, and the app keeps it between runs (#28)

## [1.22.1] - 2026-10-28

### Fixed
- A selected row too long for the terminal no longer scrolls whole: its key, icon and label stay put, and only its hint scrolls, in the room they leave (all after the key when the label doesn't fit either) - in the menus, the palette, the About box and the other boxes (#45, thanks @ognjen004028)

## [1.22.0] - 2026-10-28

### Added
- `y` in the requests view asks what to copy the selected request as: the row (`y` again, as before), curl for bash, PowerShell's `Invoke-WebRequest`, `curl.exe` for cmd, an `.http` request (VS Code REST Client, Rider, Visual Studio), JavaScript's `fetch`, or just the URL. ASP.NET's log keeps no bodies, so a POST comes with its content type and an empty body, and the log says so (#19)
- `p` sends the selected GET, HEAD or OPTIONS request again, right from lazyrunner: it shows as the newest request, and the log says how it went

## [1.21.0] - 2026-10-28

### Changed
- Long rows aren't cut off any more: the `,` and `x` menus, the command palette, the About box and the install box grow to fit their longest row (up to the terminal's width), and a selected row that still doesn't fit scrolls sideways, resting at both ends, to show the rest - cut with … with reduced motion (#41, thanks @ognjen004028)

## [1.20.0] - 2026-10-28

### Changed
- The theme picker lists the dark themes, then the light ones under their own heading, and a light theme recolours the terminal's background only once you stay on it a moment - passing by (or wrapping from the top of the list) never flashes the whole terminal white. A theme of your own can say `"light": true`; without it lazyrunner goes by its terminal background (#42, thanks @ognjen004028)
- Keeping a theme (`Enter` or `Tab` in the picker) ripples it out over the screen from where you picked it: a ring in the new theme's own colours, sparkles twinkling on it, the screen ahead dimmed until the wave gets there and the new theme glowing behind it. Previews stay instant; none with reduced motion

## [1.19.0] - 2026-10-28

### Changed
- Menus and lists wrap around: `↑` (or `k`) on the first item goes to the last, `↓` (or `j`) on the last to the first - the `,` and `x` menus, the palette, the About box, the theme, database and branch pickers, the tests, migrations and requests views. A page (`PgUp` / `PgDn`), `Home` and `End` still stop at the ends; the logs and the changelog scroll as before (#44, thanks @ognjen004028)

## [1.18.1] - 2026-10-28

### Fixed
- `Tab` in the theme picker undoes itself: on this project's own theme it gives the project back the shared one. The log says where a project's own theme is kept - your `lazyrunner.config.json`, not the project's `.lazyrunner.json` (#43, thanks @ognjen004028)
- The theme picker listed One Dark twice: the built-in `dark` theme (One Dark's colours, the terminal background left as it is) is now called Dark. Two themes with the same name - one of your own beside a built-in one - show their ids

## [1.18.0] - 2026-10-28

### Changed
- `u` in the About box checks for an update right there instead of opening the startup checklist: what it is doing, then how it ended, shows under its link, and an update it finds is installed as the checklist would (#9, thanks @ognjen004028)

## [1.17.1] - 2026-10-28

### Changed
- `S` cancels a running build from inside the `,` and `x` menus too, and the menu stays open: an action a build blocks (`,` then `r`, the startup checklist) runs right after, without closing the menu and opening it again (#8, thanks @ognjen004028)

## [1.17.0] - 2026-10-28

### Added
- A project can have its own theme: in the theme picker (`t`) `Tab` keeps the selected theme for this project alone (`Enter` still keeps it for every project, and gives this one back the shared theme). It's `"theme"` in the project's section of `lazyrunner.config.json` (#26, thanks @ognjen004028)
- Twelve more themes, the favourites of VS Code and Neovim: One Dark, GitHub Dark and Light, Monokai Pro, Kanagawa, Rosé Pine, Everforest, Ayu Mirage, Night Owl, Shades of Purple, Catppuccin Latte and Solarized Dark
- And four anime ones: Evangelion (Unit-01's purple and green), Zero Two, Rem and Hatsune Miku

## [1.16.1] - 2026-10-28

### Fixed
- The startup checklist no longer closes under you while `r` can retry something: opened by hand (`,` then `r`), or once `r` was pressed, it waits for a key. When it does move on by itself, the time left drains along its bottom edge (#25, thanks @ognjen004028)

## [1.16.0] - 2026-10-27

### Changed
- Links in the output - URLs, and places in files that open in your editor - open on Alt+click, so a click that focuses a column never opens one by accident; a plain click on a link says so once. Ctrl+click works too where the terminal leaves it alone (Windows Terminal takes it for the URLs it finds, cut where they wrap). `,` then `l` (`linksOnAltClick`) brings back the plain click (#11, thanks @ognjen004028)

### Fixed
- A file link in an app's output is looked for in that app's folder first: an Angular app's `libs/...` paths open, also in a repo too big to search through

## [1.15.1] - 2026-10-27

### Added
- `,` then `P` (or the palette) opens the project profile - the `.lazyrunner.json` lazyrunner runs, or your own - in your editor (`"editor"`), as log links open files (#10, thanks @ognjen004028)

## [1.15.0] - 2026-10-27

### Added
- `l` (or →) on an endpoint in the requests view lists its requests, the filter in the header; `h` (or ←, Tab, Esc) goes back to its row. `get_requests` takes an `endpoint` (and `method`) for the same (#20)

## [1.14.0] - 2026-10-27

### Added
- N+1 warnings: a request that runs the same query 10 times or more (its parameters aside) says `N+1` in the requests view; its details show the query, how often and how long it ran, and the usual fix, and an endpoint's details how many of its requests do it. `get_request` has the query (`repeated`), `get_requests` marks them (#18)

### Changed
- A request's database commands are summed up as it finishes, so its details (and get_request) keep them after the app's log lines scroll away

## [1.13.0] - 2026-10-27

### Added
- Requests over MCP: `get_requests` lists what the .NET apps served - newest or slowest first, only the new ones (`since`), one app, errors only, a path - or sums it up per endpoint (count, errors, avg, p50, p95, max); `get_request` has one in full: what it sent and returned, its endpoint's times, the log lines its app wrote while it ran and its EF Core database commands. An agent can now find a slow or failing endpoint and see why on its own (#17)

## [1.12.0] - 2026-10-27

### Added
- An app whose port Windows reserved (Hyper-V, WSL and Docker take blocks of 49152-65535 at boot) doesn't start - it couldn't listen there - and the log says so and how to free the port; the other apps start. The startup checklist's ports check fails for it, next to the ports another process holds (#16)

## [1.11.1] - 2026-10-27

### Fixed
- An npm app whose package.json lists no packages - a script that needs only Node - starts: npm ci makes no node_modules for it, and lazyrunner no longer waits for one
- The startup checklist's database check doesn't warn when the APIs keep no user secrets: there is nothing to check

## [1.11.0] - 2026-10-27

### Added
- `r` in the startup checklist runs the checks that failed or warned again - a failed update, a busy port - without closing it; the footer says which (#6, thanks @ognjen004028)

## [1.10.3] - 2026-10-27

### Security
- HTTPS to GitHub - the self-update and the contributors list - no longer accepts certificates that chain through the distrusted emSign intermediates, whose private keys are public (rustls-webpki 0.103.16, RUSTSEC-2026-0382)

### Fixed
- `y` copies with clipboard-win 5.4.3: 5.4.1 was yanked

## [1.10.2] - 2026-10-26

### Fixed
- `L` with `"gitBeside"` on opens the git tool beside lazyrunner once: more presses while its pane starts are ignored, and while it runs in the project - its folder or its repo's top one, beside lazyrunner or in another window - the log says so instead of opening another (#13, #14, thanks @ognjen004028)

## [1.10.1] - 2026-10-26

### Changed
- `contributors.json` no longer counts commits: they changed with every push, so the list (and `main`) changed almost daily for nothing the About box shows. Code counts by merged pull requests

## [1.10.0] - 2026-10-26

### Added
- The About box's contributors come from the repo: who wrote code (merged pull requests, commits) and who reported bugs and ideas, with what each did ("1 PR · 2 bug reports · 7 ideas"). A GitHub workflow keeps `contributors.json` up to date; lazyrunner fetches it at most once a day as it checks for updates and keeps the one built in for offline
- `p` in the About box opens everyone who contributed, on GitHub

## [1.9.1] - 2026-10-26

### Fixed
- A link's letter in the About box highlights that link before opening it, like the `,` and `x` menus, so `Enter` and `j` / `k` go on from it (#7, #12, thanks @ognjen004028)

## [1.9.0] - 2026-10-26

### Added
- Details beside the requests view (`H`): `Enter` or `Space` (or a double click) shows and hides them, `Esc` hides them. A request's: status, time, protocol, what it sent and returned, how it compares with its endpoint (p50, p95), and what the app logged while it ran - errors, EF Core database commands (count, total, share of the request, slowest) and the lines themselves, marked possibly mixed when other requests ran at the same time
- An endpoint's details: average, p50, p95 and slowest, a sparkline of its latest times, its statuses, its slowest and latest failing requests
- `o` in the requests view opens the selected row's app log

### Changed
- In the requests view `Enter` and a double click show a row's details; `w` opens a GET request in the browser, as before

## [1.8.0] - 2026-10-26

### Added
- `"args"` in a .NET app's profile: arguments `dotnet run` passes the app besides lazyrunner's own (configuration for local runs, say); the column's start line shows them
- The requests view, while it's empty, names the .NET apps that are up but print no ASP.NET log to the console - they log somewhere else (Serilog to Seq, say), so their requests can't show - and how `"args"` can switch that off

## [1.7.0] - 2026-10-23

### Changed
- The command palette as keycaps: every command and setting with its keys as keycap pills, grouped under headers (Run, Tools, View, Help, Settings) until something is typed, then ranked with the typed letters lit; what acts on the focused app names it and shows its icon ("Start Orders"); a coloured selection bar slides to the chosen row a row at a time (40 ms a row, a jump of more than 3 rows cut), and Enter runs the command at once, shows its keycap pressed for a frame and wipes the palette away in 60 ms
- The panel's key line shows the keys that matter now, as keycaps: what the focused app can do in its state (start / build, restart / stop / open, cancel, copy / log after a crash), search, start or stop all and the alerts, with commands, the x menu, keys, settings and quit on the right - those give way first in a narrow terminal
- The settings are no longer listed in the panel (they're in the , menu): the columns get the rows back

## [1.6.1] - 2026-10-23

### Fixed
- The About box's "Report a bug" and "Suggest a feature" open the repository's bug and feature forms (the bug form's version and operating system filled in), not a blank issue (#5, thanks @ognjen004028)

### Changed
- A letter in the , menu (and the x menu) highlights the item it runs, so a toggled setting is the one in view (#4, thanks @ognjen004028)
- The About box thanks the people whose bug reports and ideas shaped lazyrunner

## [1.6.0] - 2026-10-23

### Added
- Motion that answers input, never waited for: the hint of the key pressed and the column it acts on flash (every column for an action on all), the column that gets the focus pulses, boxes and views open from their middle, a setting flashes as it flips (in the , menu and the panel), copied lines light up in their column, the search's match flashes as it jumps there, column widths and scrolling glide, and what the pointer is over lights up everywhere (a click shows pressed)
- With restartOnCodeChange, a saved change counts down to the rebuild on the running APIs' columns
- Reloading the profile or switching to an update keeps lazyrunner's screen: the logo shows while the next lazyrunner starts, which opens from the middle - the shell's screen no longer flashes in between

### Changed
- A key during the startup checklist ends it and does what it does at once (Esc, Enter and Space only end it); a key or a click during the Ctrl+R show ends it and acts. The checklist's spinners show for 80 ms at least (150 before)

## [1.5.1] - 2026-10-23

### Changed
- Smoother and snappier: 60 frames a second while something moves (30 before); the light across the startup checklist's logo, the About box's rainbow and a progress bar's glint now flow every frame instead of jumping every 100 ms, and progress bars glide to their value faster

## [1.5.0] - 2026-10-23

### Added
- `lazyrunner mcp`: an MCP server for an agent such as Claude Code (`claude mcp add --scope user lazyrunner -- lazyrunner mcp`). It reads and drives the open lazyrunner - status, numbered logs, the last error with its stack, the screen, start / stop / restart / build, wait for ready / a build / the tests / the migrations check, the tests and the migrations - and each of its actions shows in the log with the agent's name. It acts only in the checkout lazyrunner runs

### Fixed
- The migrations view's snapshot test depended on the day it ran

## [1.4.0] - 2026-10-22

### Added
- The migrations view keeps its checks between runs, per database: after lazyrunner opens again, or the database is switched back, each context shows its last check there and when it was made (the day too once it isn't today)

## [1.3.0] - 2026-10-22

### Added
- The migrations view (M) finds the migrations by itself: the EF Core model snapshots in each .NET app's project and the projects it builds, and their DbContexts - a profile's `"migrations"` is only needed when they're elsewhere (and without `contexts`, its model snapshots name them before dotnet ef is asked)
- `R` in the migrations view finds the contexts again and checks them all; `r` checks the selected one
- `checkMigrationsOnOpen` (`, o`, off by default): M checks every context against the database when it opens

### Changed
- M no longer checks against the database each time it opens, nor after a database or branch switch (the contexts then say "not checked") - unless `checkMigrationsOnOpen` is on

## [1.2.0] - 2026-10-22

### Added
- About lazyrunner (`,` then `A`, or `:` about): the version, its release date and the OS, the core contributors, and links to the README, the changelog, the releases, the license, a bug report (the version and OS filled in), a feature request, the source and an update check - with a rainbow logo, a sparkling title and a beating heart

### Fixed
- Ctrl+R in Windows Terminal: lazyrunner drew in part of the window afterwards, over what was there - it now takes a fresh alternate screen of the window's size

### Changed
- The reload window's show is snappier: under a second instead of about a second and a half

## [1.1.0] - 2026-10-22

### Changed
- Nerd Font icons are on by default (`, i` turns them off), and with them every app's title bar has one: the .NET logo, or for an npm app its framework's (Angular, React, Vue, by its package.json) else Node.js's - an app's own `"icon"` is now its plain one

### Added
- `"nerdIcon"` in a profile's app: its title-bar icon with Nerd Font icons on (`"\uf0ac"` a globe, `"\uf085"` cogs)
- Nerd Font marks in the tests view (passed, failed, errors, skipped, queued, cancelled), the migrations view, the startup checklist, a column's error count and the reload window

## [1.0.0] - 2026-10-22

lazyrunner 1.0: everything the PowerShell lazybms did, in Rust, for any project a profile describes - builds, runs and watches its .NET and npm apps, with tests, requests, migrations, durations, lazygit and the database picker beside them.

### Added
- Nerd Font icons (`, i`, `"nerdIcons"`): .NET and Node.js for apps without an icon of their own, a git branch and a database on the status line, a flask, an exchange and a database for the tests, requests and migrations views, and pause and chart marks in a column's numbers - for a terminal whose font is a Nerd Font (a "Mono" one). Off by default

## [0.20.0] - 2026-10-22

### Added
- Reload window (`Ctrl+R`), like VS Code's: reads the settings and themes again, sets the terminal up again (screen, mouse, tab, colours) and repaints, while the apps keep running. It plays a little CRT show - the screen powers off into a glowing line and a sparkle, the logo shimmers in rainbow colours over twinkling stars with a progress bar, then the fresh UI powers on from the middle - and with reduced motion just reloads

## [0.19.0] - 2026-10-22

### Added
- Migrations (`M`): each DbContext of the .NET apps with `"migrations"` in the profile, and its EF Core migrations - applied, pending, the current one - on the database the app uses. `u` applies what's pending (`U` everywhere), `m` moves a context to the chosen migration, forward or back; each asks first, naming the database. dotnet ef runs with the app's project as the startup project, its Development settings and its last build, one job at a time, waiting while an app builds; without `contexts`, `dotnet ef dbcontext list` finds them

### Fixed
- Self-update takes the highest released version, not the one GitHub marks "Latest": that is only the release published last, and when several tags were pushed at once their builds could finish out of order (0.15.0 became "Latest" after 0.18.0 was out). The version comes from the release feed, with GitHub's "Latest" as the fallback

## [0.18.0] - 2026-10-22

### Added
- `y` asks what to copy from the focused app's output, with how much there is of each: `y` the last error with its stack trace (so `y y` is what `y` was), `e` every error, `w` every warning, `a` errors and warnings in order, `s` the search match, `o` all of it. An entry the output repeats (a dev server rebuilding) is copied once
- The tests on the panel's status line: `⚗ ✓438 ✗13 !1` after a run (red when something failed or didn't run, green when all passed), `⚗ testing 6 +10 queued` while they run; a click on it opens the tests view

## [0.17.0] - 2026-10-22

### Added
- npm install next to npm ci: `i` asks which - `c` npm ci (a clean install of exactly what package-lock.json says) or `n` npm install (adds and updates packages to match package.json) - and the `x` menu and the command palette offer both. npm install runs like npm ci: in the background, the dev server stopped meanwhile and started again after, its folder's test suites paused, its time in `D` on its own
- `<` and `>` go to the first and last, as in lazygit: the oldest output and following new output in a column, the first and last item in the tests and requests views, menus, the database picker, durations and the changelog. Widening and narrowing a column moves to `+` and `-`
- In the tests view `1`-`9` jump to the apps' sections, numbered in the list

### Changed
- A box opened from the tests or requests view - `,` settings, `?` the key reference, `d` the database picker… - goes back to the view when it closes, not to the columns
- A test suite that leaves no results says why when its output does ("Test environment jest-environment-jsdom cannot be found") instead of only its exit code

## [0.16.0] - 2026-10-22

### Added
- The tests view groups its suites: Backend and Frontend, and in each the profile's apps with their suites. A .NET test project belongs to the app whose project it references, an npm or Nx suite to the npm app whose folder it runs in; an app's new `"tests"` in the profile names its suites when that guess is wrong. `r` on Backend, Frontend or an app runs all of its suites, and so does a click - the mouse pointer on one says so

### Fixed
- In the tests and requests views the keys they don't use work as they do on the columns again: `,` opens the settings, `?` the key reference, `:` the command palette, `d` the database picker, and so on
- Nx test suites run with Nx 16 and later (lazyrunner looked for Nx's script where older versions kept it, said "run npm ci first" though the packages were there, and didn't stop the Nx daemon before npm ci)
- Only real test files (`*.spec.ts`, `*.test.js`, ...) make an Nx project a suite - not its `tsconfig.spec.json`; projects with a test target but no test files show as one dim line, with nothing to run
- Suites whose packages are missing say "needs packages" and stay as they were, with one line in the log per folder instead of a red "didn't start" for each suite

## [0.15.0] - 2026-10-22

### Added
- Requests (`H`): the HTTP requests the .NET apps served - time, app, method, status, milliseconds and path, newest or slowest first - and, on `Tab`, summed up per endpoint (count, errors, average, 95th percentile, slowest). `e` errors only, `a` one app, `/` a path filter; `y` copies a row, `w` opens a GET request. lazyrunner turns on ASP.NET's request log for the apps it starts (Serilog's request lines count too) and keeps those lines out of the columns

## [0.14.0] - 2026-10-22

### Added
- One test at a time: in the tests view `l` opens the selected suite's tests (failed first) to pick one - its message and stack on the right - and `r` runs just that test; its result joins the suite's. `y` copies it, `h` goes back; a click picks a test, a double click runs it

## [0.13.0] - 2026-10-22

### Added
- Tests (`T`): the project's test suites - .NET test projects (`dotnet test`: NUnit, xUnit, MSTest), npm apps whose test script runs jest or vitest, and an Nx workspace's projects with tests. `r` runs the selected suite, `R` all of them, `f` / `F` their failed tests again; up to `"testParallelism"` at once (half the cores by default), in the background while the apps keep running. The .NET suites build together first, in one MSBuild run. The view shows a running suite's output, then its failures with their message and own stack frames (clickable), or its slowest tests; `y` copies the failures, `o` opens the log. The last results are kept across restarts, and each suite's time shows in `D`

## [0.12.0] - 2026-10-22

### Added
- Stacked layout: in a terminal narrower than 120 cells (a Windows Terminal pane, a laptop screen) the apps stack top to bottom, each the full width, sharing the height as columns share the width (`>` and `<` make the focused one taller or shorter). `|` switches between auto, columns side by side and stacked top to bottom, saved as `"layout"`. When not every app fits, the focused one stays on screen

## [0.11.0] - 2026-10-22

### Added
- Clickable links: URLs and places in files in the columns' output (a build error's `Orders.cs(12,5)`, a .NET stack frame's `in …\Checkout.cs:line 42`, a node or jest frame's `src/cart.ts:12:5`) are underlined, and a click opens a URL in the browser or the file at its line in your editor - VS Code, else Rider, else the default app, or what `"editor"` says. A bare file name is looked for in the project, outside build output and packages

## [0.10.0] - 2026-10-22

### Added
- `L`: lazygit without leaving lazyrunner. It takes over this terminal in the project's folder and `q` brings lazyrunner back; the apps keep running and being watched meanwhile, and quitting or an update waits until you're back. With `,` then `g` in Windows Terminal it opens in a pane beside lazyrunner instead. `"gitTool"` picks another tool

## [0.9.3] - 2026-10-22

### Changed
- The license (lazyrunner License 1.1) allows using lazyrunner at work, including for a company - not only personally and for non-profits - and covers earlier versions too. Redistributing it, selling it or offering it as a product or service still needs written permission

## [0.9.2] - 2026-10-21

### Added
- Screenshots in the README: lazyrunner's real screens for a made-up shop project, drawn by `cargo run -p lazyrunner-ui --example screenshots` (run it after visible changes)

### Fixed
- The settings entry in the command palette and the key reference no longer lists only some of the toggles' letters

## [0.9.1] - 2026-10-21

### Changed
- A build's percentage shows in the header and the terminal tab title whether reduced motion is on or not (`building WebAPI 56%`): they have no progress bar. The column title keeps its bar and project count in both modes, so reduced motion only takes the motion away

## [0.9.0] - 2026-10-21

### Added
- Reduced motion (`,` then `f`, off by default; issue #2): nothing blinks, spins, glides or fades - the busy header, spinners, pulsing dots, progress-bar shimmer, the error flash, the checklist's light sweep and sparkles, the blinking text cursor and new output's white flash all hold still, and the screen only redraws when something changes. Builds show how far they are as a percentage instead (`23/41 ( 56%)`, and in the header and the terminal tab title)

## [0.8.0] - 2026-10-21

### Added
- The mouse (on by default; `,` then `m` turns it off so the terminal selects text again): a click focuses a column and a double click on its title zooms it, the wheel scrolls the column under the pointer (the focus stays), a click picks an item in a list (the menus, the command palette, the database and theme pickers) and a double click runs it, a click outside a box closes it, and a setting in the panel toggles on a click. A moving pointer costs nothing: only clicks and the wheel redraw
- Scrollbars: a column with more output than fits shows where its visible lines are, bright while it is scrolled back

## [0.7.2] - 2026-10-21

### Changed
- Groundwork for the next features, with nothing to see in use: the look-and-feel prototype is gone (the hidden `spike` and `emit` commands with it, about 2,300 lines), the two largest source files are split up, the on/off settings are one typed list, and keys, the command line and the control channel now share one set of commands (the control channel also takes them directly - start, stop, restart, build, npm ci, kill a port's holder, a setting - e.g. `{"command": {"restart": "orders"}}`), ready for the mouse and an agent channel
- Builds, failed builds, build only, restarts and port waits are now tested with quick scripts in place of dotnet and npm, and a clock the tests move by hand

## [0.7.1] - 2026-10-21

### Changed
- The startup checklist runs its checks side by side and moves on sooner when everything is fine, so the apps start seconds earlier. When only the update check is left (offline it can take 20 s), the apps start anyway after 2 s and the check goes on in the background; a version it installs takes the running apps over as soon as nothing is in the way
- An update only replaces lazyrunner once the new binary has shown it runs (`--version`): a damaged or blocked download leaves the installed one as it was

### Fixed
- Restarting no longer freezes the screen while the old servers let go of their ports, and `!` no longer pauses before starting
- `!` only kills what still holds the port, never a process that has since taken the old one's PID
- A panic in a background task no longer tears down the screen while lazyrunner carries on; it is reported in the log instead
- If the running apps can't be handed over (for example the disk is full), the next lazyrunner starts them again and says why, instead of leaving them stopped
- A column's log is only moved to `.prev.log` when it has something in it, so opening lazyrunner twice in a row (after an update) keeps the last real run's log; one that can't be moved is added to rather than wiped. Column logs start over past 32 MB, and `lazyrunner.log` past 8 MB
- A cancelled or failed `npm ci` no longer counts as installed, and a port snapshot that never comes back no longer stops readiness for good
- Output no longer redraws the screen more often than 30 times a second

## [0.7.0] - 2026-10-20

### Changed
- `b` / `B` build the focused app / every app that builds (a full build, never skipped) and leave them **stopped**, instead of rebuilding and restarting them. A running app is stopped first, since it locks its own build output. `u` / `U` then start them without building again. For the old one-key rebuild and restart, press `b` then `u` (or `r` / `R`, which rebuild what changed). npm apps have no separate build step

### Fixed
- The bars in `D` no longer run into the next row's: the tallest is ▇ instead of a full block, so each row stands on its own

## [0.6.0] - 2026-10-20

### Added
- Durations (`D`): every build, app start and `npm ci` is timed (the last 40 of each, in `history.json` in the project's state folder). `D` shows them grouped, with a bar per run, the last run, the usual one (median of the earlier successful runs) and whether the last was notably slower or faster. A run that finishes 15% or more off its usual says so in its log line

### Fixed
- The key reference (`?`) paired `d` with any uppercase `D` as if it were "all"; only keys for the focused app pair up with their uppercase twin

## [0.5.0] - 2026-10-20

### Added
- The running apps carry on when lazyrunner reopens on the same project (Windows): after an update and with `,` then `p` (reload the profile), the new lazyrunner takes them over - same processes, same ports, their output and state - instead of stopping and starting them. Only an app whose entry in the profile changed starts again. While a build or `npm ci` runs, lazyrunner waits for it

### Changed
- An update installed while apps run switches to the new version on its own as soon as nothing is building, a menu is open or a search is being typed (it used to wait for `,` then `p`); the apps keep running

## [0.4.0] - 2026-10-20

### Changed
- `t` opens a theme picker instead of switching to the next theme: a narrow panel on the right, so the columns show each theme as you move through the list (the terminal's background too). Typing filters by name, Enter keeps and saves the theme, Esc puts back the one you had. Each theme has a swatch of its own colours, and the saved one is marked

## [0.3.0] - 2026-10-20

### Added
- `y` copies the focused app's last error with its stack trace, ready to paste into a ticket or a chat; after a failed build, its errors with their full paths. With a search match (`/`), it copies that line and the indented lines that belong to it
- `y` in the database picker copies the highlighted line as it is in secrets.json, password included

## [0.2.0] - 2026-10-20

lazyrunner is now one native binary for Windows, Linux and macOS, with the same profiles, keys and screen.

### Added
- Linux and macOS: apps run in process groups, and nothing lazyrunner started outlives it, even when it crashes
- Install with one command in PowerShell (`irm …lazyrunner-installer.ps1 | iex`); on Linux and macOS, `cargo install` builds it
- Smoother and lighter: 60 frames a second under heavy output at a fraction of the CPU and memory, and nothing redrawn while nothing changes
- The startup checklist shows the update's download progress; any key skips the checks still running

### Changed
- Updates come from GitHub Releases: the binary for your platform, checked against its SHA-256, replaces the running one, and lazyrunner reopens on it
- Settings and your profiles live in the OS's settings folder (`%APPDATA%\lazyrunner`, `~/.config/lazyrunner`, `~/Library/Application Support/lazyrunner`), with `themes` for your own themes; the built-in themes and the changelog are part of the binary
- `updateRepoUrl` takes a GitHub repo; `updateBranch` is gone

## [0.1.0] - 2026-10-15

The first release.

### Added
- Runs a project's .NET APIs and npm frontends side by side in one terminal: builds (one at a time, skipped when nothing changed), ports from launch profiles, readiness, response times, CPU and memory, logs in columns you can scroll, search and zoom
- Project profiles: `.lazyrunner.json` in a repo (trusted once, asked again when it changes), your own in `%APPDATA%\lazyrunner\projects`, or bundled; `extends` for a team's changes; settings and state per project
- npm apps with variants: the first whose script `package.json` has runs, so branches can differ (a dev server, or a watch build a .NET app serves)
- `lazyrunner profile init` proposes a profile for a repo; `lazyrunner profile check` checks one against the repo; `projects/README.md` is a guide for people and LLMs
- Database picker for the .NET apps' user secrets, `npm ci` in the background, startup checklist, themes, command palette, key reference
- Self-update: a higher `VERSION` on the release branch is installed when lazyrunner opens, then it reopens and shows what's new; `lazyrunner update`, `lazyrunner version`, `,` then `v` turns it off, `,` then `c` shows this changelog
