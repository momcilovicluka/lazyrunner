<p align="center"><img src="docs/screenshots/banner.svg" alt="lazyrunner" width="760"></p>

<p align="center">
  <a href="https://github.com/momcilovicluka/lazyrunner/actions/workflows/rust.yml"><img src="https://github.com/momcilovicluka/lazyrunner/actions/workflows/rust.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/momcilovicluka/lazyrunner/releases/latest"><img src="https://img.shields.io/github/v/release/momcilovicluka/lazyrunner" alt="Latest release"></a>
  <a href="https://github.com/momcilovicluka/lazyrunner/releases"><img src="https://img.shields.io/github/downloads/momcilovicluka/lazyrunner/total" alt="Downloads"></a>
  <a href="https://github.com/momcilovicluka/lazyrunner/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-lazyrunner%20License-lightgrey" alt="License"></a>
  <a href="https://github.com/momcilovicluka/lazyrunner/releases"><img src="https://img.shields.io/badge/platform-Windows%20release%20%7C%20Linux%2FmacOS%20source-blue" alt="Platform"></a>
  <a href="https://ko-fi.com/L4L2NNFN1"><img src="https://ko-fi.com/img/githubbutton_sm.svg" alt="Support lazyrunner on Ko-fi" height="20"></a>
</p>

**Run your entire local development stack from one terminal.**

lazyrunner is a Rust terminal UI for running .NET APIs, npm frontends, Python, Go, Rust and Java services and any
other command - a queue emulator, a script - side by side. It builds what changed, starts
everything on the right ports, tells you when each app is up, and keeps live logs in columns you can scroll, search
and zoom.

Inspired by lazygit: one command instead of a row of terminal tabs.

<p align="center"><img src="https://github.com/momcilovicluka/lazyrunner/releases/download/demo/demo.gif" alt="One command, lazyrunner, starting the demo shop: two .NET APIs, a Python service and a frontend, up side by side in columns; then the stack map with the calls moving, a fault set on them and the failures it brings, a search, the Problems screen, the requests view and a request's details, and the command palette" width="100%"></p>

## Install

**Windows**, in PowerShell:

```powershell
powershell -ExecutionPolicy Bypass -c "irm https://github.com/momcilovicluka/lazyrunner/releases/latest/download/lazyrunner-installer.ps1 | iex"
```

It puts `lazyrunner.exe` in `%USERPROFILE%\.local\bin` and adds that to your PATH. Rather not pipe a script? Take the zip
from the [latest release](https://github.com/momcilovicluka/lazyrunner/releases/latest), check it against the `.sha256` beside
it, and put the exe on your PATH.

**Linux and macOS** have no download yet: build it with [Rust](https://rustup.rs).

```sh
cargo install --locked --git https://github.com/momcilovicluka/lazyrunner lazyrunner
```

Then open a new terminal and run `lazyrunner` in your repo ([Quick start](#quick-start)), or try it on the demo first.

## Try it on the demo shop

Two .NET APIs, a Python service and a frontend, with a few things broken on purpose. It needs the .NET 10 SDK, Node.js and
Python 3.10 or later:

```sh
git clone https://github.com/momcilovicluka/lazyrunner
cd lazyrunner/examples/demo
lazyrunner
```

It shows what it would run and asks you to trust it, then builds and starts everything. Then try:

| Key | What you see |
|---|---|
| `K` | The stack map: which app calls which, live |
| `H` | The requests the APIs served; `Enter` on a failed one shows its log lines and database commands |
| `T`, then `R` | Runs every test suite; one test fails |
| `i` on Pricing | Its Python packages get installed; then `M` and `u` make its database |
| `?` | Every key |
| `q` | Quits, and stops everything it started |

[examples/demo](examples/demo/README.md) says what's broken and why.

## Good to know

- **Free to use, not open source.** Use it for anything, also at work. You can read the code and send pull requests, but not
  redistribute it, sell it or publish changed versions without written permission: the [lazyrunner License](LICENSE).
- **Built by AI.** The author decides what lazyrunner does and how it should work; coding agents, mostly Claude Code, write
  the code. Every release has to pass the full test suite first.
- **No telemetry.** lazyrunner sends nobody anything about you or your code. On its own it only asks GitHub for a newer
  version and the contributors list, and `"autoUpdate": false` turns both off. Anything else that goes online - a package audit,
  your pull requests, a tunnel - does so when you use it.

## More recordings

<details>
<summary>More: the code - tests, a migration, ESLint, a build on the code map, the packages' audit and the worktrees</summary>
<p align="center"><img src="https://github.com/momcilovicluka/lazyrunner/releases/download/demo/code.gif" alt="lazyrunner running the demo shop's tests and showing the one that fails, applying a Python service's Alembic migration, what ESLint found by project and by rule, the code map with a build filling its box, the packages' audit, and the repo's worktrees and branches" width="100%"></p>
</details>
<details>
<summary>More: the apps as they run - the timeline, health, a CPU profile, the endpoints, a burst, the events, hidden lines, log levels and ports</summary>
<p align="center"><img src="https://github.com/momcilovicluka/lazyrunner/releases/download/demo/runtime.gif" alt="lazyrunner's timeline of every app's output, the Health tab with each app's last run behind this one, a CPU profile as a flame chart, the requests by endpoint, beside the OpenAPI documents and as a heatmap, a burst of one request, the structured events, the parsed log with lines like one hidden, the log levels, the ports and the durations" width="100%"></p>
</details>
<details>
<summary>More: an agent at work - lazyrunner follows what it looks at</summary>
<p align="center"><img src="https://github.com/momcilovicluka/lazyrunner/releases/download/demo/agent.gif" alt="lazyrunner following an agent (a script here, connected through lazyrunner mcp): the failed requests and one in full, the structured events, a Python exception, a test run, the migrations, a burst and the stack map; then F takes the keys back" width="100%"></p>
</details>
<details>
<summary>More: making it yours - themes, layouts, the start sheet, the settings and the keys</summary>
<p align="center"><img src="https://github.com/momcilovicluka/lazyrunner/releases/download/demo/yours.gif" alt="lazyrunner's theme picker previewing themes, the column layouts and the zoom, the focused app's menu and start sheet, the settings, the key reference and the changelog" width="100%"></p>
</details>

## Features

- **One terminal for your stack** — run backend and frontend apps side by side.
- **Smart builds** — .NET builds run one at a time and skip unchanged work.
- **Live logs** — follow, search, and zoom each app's output.
- **Process management** — start/stop/restart apps while cleaning up child processes.
- **Project profiles** — keep stack setup in a shareable `.lazyrunner.json`.
- **Keyboard-first workflow** — fast controls inspired by lazygit.
- **Agent-ready** — `lazyrunner mcp` lets Claude Code read and drive the lazyrunner you watch.

## Quick start

Install lazyrunner, open a repository with your apps, then:

```sh
lazyrunner profile init --save
lazyrunner
```

Review the generated profile before the first run. See [Set up a project](#set-up-a-project) for profile details.

Windows binaries are published on the [releases page](https://github.com/momcilovicluka/lazyrunner/releases). Linux
and macOS currently build from source.

## Preview

![lazyrunner running a shop project: two .NET APIs and three npm apps in columns, each with its port, response time,
CPU and memory; below them the panel with the branch, the database, the keys that matter now and the log](docs/screenshots/overview.svg)

<table>
  <tr>
    <td><img src="docs/screenshots/palette.svg" alt="The command palette, filtered by typing 'start': keycaps, the matched letters lit, the selection bar"></td>
    <td><img src="docs/screenshots/durations.svg" alt="The durations box: builds, starts and npm ci over their last runs, with the usual time and the trend"></td>
  </tr>
  <tr>
    <td align="center"><code>:</code> the command palette</td>
    <td align="center"><code>D</code> how long builds and starts took</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/themes.svg" alt="The theme picker beside the columns, previewing Catppuccin Mocha"></td>
    <td><img src="docs/screenshots/stacked.svg" alt="The same five apps stacked top to bottom in a narrow terminal, the focused one taking the spare rows"></td>
  </tr>
  <tr>
    <td align="center"><code>t</code> themes, previewed live</td>
    <td align="center"><code>|</code> a narrow terminal stacks the apps</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/tests.svg" alt="The tests view: the backend's and the frontend's suites, a failed test with its message and stack"></td>
    <td><img src="docs/screenshots/migrations.svg" alt="The migrations view: two DbContexts, their migrations applied and pending on the database the apps use"></td>
  </tr>
  <tr>
    <td align="center"><code>T</code> the tests, run and read</td>
    <td align="center"><code>M</code> the migrations, applied and pending</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/python-tests.svg" alt="The tests view on a Python app: pytest's suite beside the .NET and frontend ones, its failed test with the assertion and where it was"></td>
    <td><img src="docs/screenshots/python-migrations.svg" alt="The migrations view on a Python app's Alembic revisions, four applied and one pending, beside two DbContexts"></td>
  </tr>
  <tr>
    <td align="center"><code>T</code> a Python app's tests: pytest, beside the others</td>
    <td align="center"><code>M</code> a Python app's migrations: Alembic or Django</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/requests.svg" alt="The requests view: what the APIs served, newest first, a slow and a failed one among them"></td>
    <td><img src="docs/screenshots/heatmap.svg" alt="The heatmap: every endpoint over the last ten minutes, slower since a rebuild marked on the time axis, and one failing until its alert"></td>
  </tr>
  <tr>
    <td align="center"><code>H</code> the requests the APIs served</td>
    <td align="center"><code>H Tab Tab Tab</code> every endpoint over time</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/compare.svg" alt="A request compared with the main worktree: both answers' times as bars, then each value that differs, side by side, the ignored one dimmed"></td>
    <td><img src="docs/screenshots/burst.svg" alt="A burst of 200 requests that's over: how its answers' times spread with p50, p95 and p99 marked, 43% faster than the baseline"></td>
  </tr>
  <tr>
    <td align="center"><code>C</code> on a request: compared with another worktree</td>
    <td align="center"><code>b</code> on a request: a burst of it, against the last</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/events.svg" alt="The events screen: two APIs' structured log events, newest first, a failed one picked with its properties and its exception"></td>
    <td><img src="docs/screenshots/agent.svg" alt="lazyrunner following an agent: a failed request it opened, with what the app logged and queried, the agents' chips and what this one did so far"></td>
  </tr>
  <tr>
    <td align="center"><code>V</code> the apps' structured log events</td>
    <td align="center">an agent at work, followed on screen (<code>F</code>)</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/stack.svg" alt="The stack map: the shop's apps as boxes, the calls between them per minute, one edge dashed amber with a fault on it, and the calls' p95 and failures under the map"></td>
    <td><img src="docs/screenshots/faults.svg" alt="The faults box over the map: the chaos preset picked for the shop's calls to Orders, and a 500 for 30% of its calls to Billing already set"></td>
  </tr>
  <tr>
    <td align="center"><code>K</code> the stack map: who calls whom</td>
    <td align="center"><code>f</code> on the map: faults on an app's calls</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/health.svg" alt="The Health tab: a card per app against its targets, Orders red for its memory over 2 GB for a minute and a half, each app's last run dotted behind this one, Orders' targets, slowest endpoints and the alert"></td>
    <td><img src="docs/screenshots/codemap.svg" alt="The code map: the .NET and TypeScript projects and what each depends on, a cycle and a broken layer rule marked"></td>
  </tr>
  <tr>
    <td align="center"><code>K Tab Tab</code> the stack's health</td>
    <td align="center"><code>K Tab</code> the code map</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/problems.svg" alt="The Problems screen: every app's errors and warnings grouped, each with its count, apps and a sparkline, and the picked exception's stack"></td>
    <td><img src="docs/screenshots/timeline.svg" alt="The timeline: every app's output in the order it came, each line with its app, quiet stretches folded"></td>
  </tr>
  <tr>
    <td align="center"><code>E</code> every app's problems, grouped</td>
    <td align="center"><code>~</code> every app's output, in order</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/spec.svg" alt="The spec tab: the APIs' endpoints from their OpenAPI documents by tag, how often each was called and its p95, and what the log has that the document doesn't"></td>
    <td><img src="docs/screenshots/database.svg" alt="The database screen: the connection strings in the user secrets, the one in use, whether each server answers and when it was last switched to"></td>
  </tr>
  <tr>
    <td align="center"><code>H Tab Tab</code> the endpoints from the spec</td>
    <td align="center"><code>d</code> the databases, switched in a key</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/lint.svg" alt="The Lint view: what ESLint found in four projects, each with its errors, warnings and how many are fixable"></td>
    <td><img src="docs/screenshots/findings.svg" alt="One project's lint findings: the file and line, the rule and what it says, the fixable ones marked"></td>
  </tr>
  <tr>
    <td align="center"><code>I</code> what ESLint found, per project</td>
    <td align="center"><code>I Enter</code> a project's findings</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/audit.svg" alt="The audit: each app's outdated and vulnerable packages, with the current and latest versions and the severity"></td>
    <td><img src="docs/screenshots/flame.svg" alt="A CPU profile as a flame chart, with the functions that took the most time beside it"></td>
  </tr>
  <tr>
    <td align="center"><code>A</code> outdated and vulnerable packages</td>
    <td align="center"><code>Alt+p</code> an app's CPU profile</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/jobs.svg" alt="The background jobs: Hangfire's recurring jobs with their next and last runs, and the running and failed ones"></td>
    <td><img src="docs/screenshots/worktrees.svg" alt="The worktrees box: the repo's checkouts with their branches, the one in use marked"></td>
  </tr>
  <tr>
    <td align="center"><code>Alt+j</code> Hangfire's background jobs</td>
    <td align="center"><code>Alt+w</code> the repo's worktrees</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/ports.svg" alt="The ports screen: who really holds each app's port, a conflict among them"></td>
    <td><img src="docs/screenshots/levels.svg" alt="The log levels box: an API's logging categories, each with its level on a slider"></td>
  </tr>
  <tr>
    <td align="center"><code>P</code> who holds each port</td>
    <td align="center"><code>Alt+l</code> log levels, changed as it runs</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/settings.svg" alt="The settings screen: lazyrunner's display settings, each with its value and what it does, the changed ones marked"></td>
    <td><img src="docs/screenshots/keys.svg" alt="The key reference: every key, in groups"></td>
  </tr>
  <tr>
    <td align="center"><code>, Tab</code> the settings, edited in place</td>
    <td align="center"><code>?</code> every key</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/building.svg" alt="A build under way over the code map: four of seven .NET projects done, one filling against its usual time, one over it in amber, the API queued"></td>
    <td><img src="docs/screenshots/build.svg" alt="The last build over the code map: seven .NET projects, how long each took, and the critical path from the API to the shared kernel lit"></td>
  </tr>
  <tr>
    <td align="center"><code>Alt+b</code> a build, filling as its projects build</td>
    <td align="center"><code>Alt+b</code> the last build, over the code map</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/waiting.svg" alt="The stack map as everything starts: Dev services with Postgres still starting, Redis and Seq up, two APIs waiting for them and two frontends waiting for the APIs"></td>
    <td><img src="docs/screenshots/about.svg" alt="The About box: the version, the contributors and links to the README, the license and the issue forms"></td>
  </tr>
  <tr>
    <td align="center"><code>K</code> as it starts: who waits for whom</td>
    <td align="center"><code>, A</code> about lazyrunner</td>
  </tr>
</table>

![The startup doctor: the tools, the project, the database, the packages and the update checked as lazyrunner opens,
grouped, with how long each took; a warning picked, with what it blocks and the key that fixes it](docs/screenshots/doctor.svg)

![Beside the .NET and npm apps a Python app - a traceback with its library frames dimmed and its own ones bright - and
Docker Compose services in one column, each service with a gutter of its own colour and its state in the
title](docs/screenshots/languages.svg)

- **.NET apps** are built with `dotnet build` (one at a time, skipped when nothing changed) and run with their launch
  profile; the port comes from `launchSettings.json`.
- **npm apps** run their dev server or watch build; which script runs can differ per branch.
- Every app runs as a process tree lazyrunner owns (a job object on Windows, a process group on Linux and macOS): `q`,
  or even closing the terminal, leaves nothing running.
- What a project runs is described in a small JSON **profile** - in the repo (`.lazyrunner.json`) or in your own
  folder. `lazyrunner profile init` writes a first one for you.

## Updating and requirements

**Updating:** lazyrunner updates itself. When it opens, its startup checklist (or a quiet check when the checklist is
off, in the background) asks the GitHub releases for the latest version, installs a higher one, reopens on it and shows
what's new; `lazyrunner update` does the same on demand. With apps running, the new version takes them over when it
opens (Windows): they keep running, on the same ports, with their output. Downloads come over HTTPS only, the release's SHA-256
catches a broken download, and the new binary has to run before it replaces the old one. `,` then `v` (or `"autoUpdate": false`) turns it
off; `lazyrunner version` shows the version and where updates come from.

**Requirements:** git; the .NET SDK for .NET apps and Node.js / npm for npm apps (nvm works). Any terminal works;
Windows Terminal is best (tab colours and progress).

A shorter name: add an alias of your own
(`Set-Alias lr lazyrunner` in your PowerShell profile, `alias lr=lazyrunner` in your shell's).

## Set up a project

lazyrunner needs a profile that says what your project runs. In your repo:

```sh
lazyrunner profile init          # prints a first profile from what it finds: .NET projects with a launch profile, npm dev scripts
lazyrunner profile init --save   # writes it to .lazyrunner.json
lazyrunner profile check         # checks it against the repo: projects, launch profiles, scripts, ports
```

A small one looks like this:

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

Or open lazyrunner in the repo: with no profile yet it shows what `profile init` found in the settings editor (All
settings, under Keys), the apps as a checklist and their fields to edit, and `Ctrl+S` writes it.

Commit `.lazyrunner.json` to share it with your team, or keep it in your own profiles folder (`projects` in the
settings folder, below) for yourself. The first time lazyrunner meets a repo's profile (and whenever it changes) it
shows what it would run and asks you to trust it. [projects/README.md](projects/README.md) is the full guide: where
lazyrunner looks, every field, recipes (watch builds served by an API, per-branch variants, a team's changes to a
profile), and how to write a profile for any repo - written so an LLM can follow it too.

## Example stacks

- **.NET API + React/Vite frontend**: one `dotnet` app and one `npm` app variant (`dev`, `port`).
- **Multi-service backend**: multiple `dotnet` apps in one profile, each with its own launch profile and port.
- **Frontend watch build served by API**: an `npm` watch variant with `servedBy` and `ready.file`.
- **Python, Go, Rust or Java service**: an app of that type (`"type": "python"`), its `cwd`, and a `run` when its folder
  doesn't say it (below).
- **Anything else**: a `command` app - a queue emulator, a script - with its `run`, and as much of `port`, `build`,
  `install`, `ready` and `watch` as it needs (below).

See [projects/README.md](projects/README.md) for full examples and recipes.

## Commands

```
lazyrunner            open lazyrunner in this terminal and start everything (unless auto-start is off)
lazyrunner start      the same, but always starts; if lazyrunner is open on this checkout in another terminal, starts what is stopped there
lazyrunner --fresh    either of them, without resuming the last session (below)
lazyrunner stop       stop everything in the lazyrunner open for this folder (also cancels a running build)
lazyrunner restart    stop, rebuild if anything changed, run again
lazyrunner do [action]  run one of the open lazyrunner's actions, for a script or a button (Scripts, below)
lazyrunner release [dir]  end the headless lazyrunner an agent got for this folder: it stops its apps and quits (Agents, below)
lazyrunner profile …  init / check a project profile (above)
lazyrunner settings [field]  the settings editor on a field - a setting (frameRate) or a profile field (apps[0].launchProfile)
lazyrunner update     update lazyrunner now (also when auto-update is off)
lazyrunner version    the installed version, where updates come from, and what's new in it
lazyrunner mcp        an MCP server for an agent such as Claude Code (below)
lazyrunner help
```

`lazyrunner start` in another checkout of the same project while lazyrunner is open switches it there; in another
project's checkout it reopens there, with that project's apps and settings.

## Keys

The keys follow vim and lazygit. Letters are case-sensitive: **lowercase acts on the focused column, uppercase on
every app**. `?` shows them all, and `:` (or `Ctrl+P`) finds any command by name.

The line under the header shows the keys that matter now, as keycaps: on the left what the focused app can do as it
is - start or build it stopped, restart, stop or open it running, cancel what it's busy with, look at what went wrong
when it crashed - with search and start or stop all, and the alerts (a port in use, a changed package-lock.json); on
the right `:` commands, `x` the focused app's menu, `?` keys, `,` settings and `q` quit, which give way first in a
narrow terminal. On a full screen the ones whose letter means something else there (`r` runs the tests, `s` takes a
snapshot on the database screen, `q` closes a screen...) give way to the screen's own keys, listed under its header.

The command palette lists every command and setting with its keys as keycaps, grouped (Run, Tools, View, Help,
Settings) until you type; then the best matches come first with the typed letters lit. What acts on the focused app
names it and shows its icon ("Start Orders"). The selection bar slides to the chosen row, and Enter runs the command
at once while the palette wipes away.

**Run**

| Key | Action |
|-----|--------|
| `space` | Start or stop the focused app, whichever it isn't |
| `u` / `U` | Start the focused app / start everything (builds first if the code changed) |
| `s` / `S` | Stop the focused app (or cancel its build or `npm ci`) / stop everything, cancelling a running build - `S` also cancels it from inside the `,` and `x` menus, which stay open |
| `r` / `R` | Restart the focused app / everything (rebuild if anything changed) |
| `.` | Repeat the last action that changed something, as in vim: a start, stop, restart or build (on the apps it acted on then, not on what has the focus now), `npm ci` or install, a task, a test run (the same suites or test), a request sent again (`p` in `H`), applying the pending migrations (asking again). Not views, scrolling, searches or settings. The hints say what it would do (`. restart Orders`) and the palette lists it first; with nothing to repeat it shakes the hints. A count first repeats a test run that many times, one after another (`3.`) |
| `Alt+.` | Pick one of the **last 5 repeatable actions** to do again (it's then what `.` repeats) |
| `b` / `B` | Build the focused app / every app that builds (but the ones `S` leaves running): a full build, never skipped, that leaves them **stopped** (a running one is stopped first - it locks its build output). `u` / `U` then start them without building again. npm apps have no separate build step |
| `a` | **Adopt** an app already running outside lazyrunner - debugged in Visual Studio, started in a terminal - that holds its own port (offered instead of a kill when the process runs from this repo; below) |
| `!` | Kill whatever holds a port the apps need (offered when a port is taken); with no port in the way, the port map (`P`) |
| `q` / `Ctrl+C` | Quit: stop everything, back to the prompt |

**Tools**

| Key | Action |
|-----|--------|
| `d` | **Database**: the connection strings in the .NET apps' user secrets, whether each server answers, and switching the active one (below) |
| `i` | Install an npm app's packages in the background: `c` `npm ci`, `n` `npm install` (it stops the app first and starts it again after) |
| `w` / `W` | Open the focused app in the browser (Swagger for an API) / open everything |
| `o` | Open the focused app's full log file (or the failed build's log) |
| `O` | **Open in your editor**: the focused app's last error at its own frame - and in the views, what they show (below) |
| `p` | Run the focused app on another launch profile (a .NET app's, from its `launchSettings.json`, with their URLs) or npm variant: `Enter` restarts it on the one picked (`●` marks the one it runs), remembered for this branch in lazyrunner's state, not the shared profile. Its column's title says so (`Orders · Orders-Https`); picking the profile's own forgets the choice |
| `Alt+o` | **Open Seq** in the browser, on what you're looking at: the request picked in `H`, the focused app from its column, anywhere else its events page (below, "Opening Seq") |
| `Alt+l` | A .NET app's **log levels**: the default, EF Core's SQL (`Microsoft.EntityFrameworkCore.Database.Command`), HttpClient's calls, ASP.NET Core and its own namespace, each at Trace, Debug, Information or Warning. `j` `k` pick a category, `h` `l` a level, `Enter` sets it - restarting the app when it runs - `x` gives the category back to its own settings, `r` all of them, `s` keeps them on this machine (else they're for this session). They go after lazyrunner's own `--Logging` arguments, so they win; the column's title says `Debug` (or `log*`) while they differ. Each category says how many lines it logged the last minute, the loudest ones show under them, and the levels are a slider whose knob snaps as `Enter` sets one. `t` sets the picked level live instead, for 10 minutes and without a restart, as an agent's `set_log_level` does |
| `Alt+g` | **What changed for running** on the last branch switch (or a click on the branch in the status line): of what git says changed, what makes the apps run differently rather than their code - the profile, an app's `appsettings*.json` (the keys whose values changed, never the values), `launchSettings.json` and project file, an npm app's `package.json` / lock, migrations added or removed, `.env` files. Each with its fix - `Enter` runs `npm ci`, opens `M` or reloads the profile. On a switch the log sums it up (`main → feature/x: Orders appsettings (2 keys), web package-lock, 1 migration`) and the status line says `· 3 changed`; opened on another branch than the session it closed on, the checklist's Branch row says what changed since. `d` shows a settings file's keys that changed (`+` `-` `~`, never their values); a change whose fix ran is ticked off once it's done |
| `Alt+w` | **Worktrees**: the repo's checkouts - branch, changed files, ahead/behind, last commit, size - switching lazyrunner to another, `n` a new one, `Del` removing one; `Tab` for the **branches** - ahead/behind the default branch, pull requests and their checks, `Enter` switching this checkout to one (below) |
| `Alt+j` | **Background jobs**: the Hangfire jobs of the apps that run it - the recurring ones with their schedule and next run, those running, failed and scheduled, the queues, the servers and their heartbeats; `t` triggers a recurring job and `r` requeues a failed one, through the app's own dashboard (below) |
| `Alt+s` / `Alt+S` | **Share the focused app through a tunnel** - `devtunnel` (Microsoft Dev Tunnels) or `ngrok`, whichever is installed (`"tunnelTool"` picks one) - for a phone, a webhook or a teammate. lazyrunner runs the tool beside the app on its port and copies its public URL as it comes; the column's title shows it (`⇄ k3x9-47201.euw.devtunnels.ms`). `Alt+s` keeps the tool's own login required (devtunnel's default), `Alt+S` lets anyone with the link in (ngrok is public either way). Again stops it; it stops too when the app has been down 10 s (a restart keeps it) and with lazyrunner. Requests that came through it show `⇄` in `H`. The title spins while the tool connects, then says how many requests came since (`⇄ k3x9-47201.euw.devtunnels.ms · 12 requests`) |
| `Alt+q` | The shared app's public URL as a **QR code**, for a phone; `y` copies it |
| `Alt+x` | The focused app's **crashes** this session: a timeline, then each one's time, exit code and the last error it printed. `y` copies that error, `u` starts a held app |
| `e` | The start sheet: what the focused app is started with - the command line and its folder, the launch profile (its URL) or npm script, the profile's `args`, its environment and the user secrets with their values masked (`Space` shows the picked one for 5 s; a connection string reads `database @ server`). Each variable says where it comes from - `launch`, `profile`, `secrets` or `override` - the one that wins with what it hides under it (a launch profile's variable wins over the profile's `env`, as `dotnet run` has it). **Overrides** are what the app gets on this machine on top, kept in lazyrunner's state and never in a shared file: `a` adds one (`NAME=value`), `Enter` overrides the picked variable (a user secret through its `Section__Key` variable), `d` drops one, `b` keeps one to this branch or gives it back to every branch, and `s` moves one that looks like a secret into the app's user secrets (a value that looks like one is masked, and the log says it's kept in plain text). A .NET app gets them as `dotnet run -e`, which beats its launch profile; an npm app in its environment. They apply from its next start, and its title says `env*` while it has any. `v` shows only the overrides, `V` copies them as what they change. A part that changed since the app started says so, and `r` restarts it; `y` copies the sheet, secrets masked |
| `y` | Copy from the focused app's output - it asks what: `y` the last error with its stack trace (a failed build's errors with full paths), `e` every error, `w` every warning, `a` both in order (repeats once), `s` the search match, `o` all of it |
| `D` | **Durations**: how long each build, app start, `npm ci` and test suite took over its last runs (below) |
| `E` | **Problems**: every app's errors and warnings, grouped - how often, where, since when (below) |
| `M` | **Migrations**: the EF Core migrations, applied and pending, per DbContext, and a Python app's Alembic or Django ones; apply or roll back (below) |
| `A` | **Audit**: outdated and vulnerable packages, per app, and what fixes each (below) |
| `P` | **Ports**: every port the apps want, who holds it, and what to do (below) |
| `I` | **Lint**: what ESLint and `dotnet format` found in each project and per rule; `Enter` the findings, `o` one in the editor (below) |
| `K` | **Stack**: which app calls which, and how those calls go; `Tab` the **code map**: what depends on what in the code; `Tab` again its **health**: each app against its targets, a .NET app's runtime, its alerts (below). `K` opens on the tab used last |
| `H` | **Requests**: the HTTP requests the apps served, per endpoint too, and as a heatmap over time (below) |
| `V` | **Events**: the structured logs the apps sent, by level, property and request - with `"logs": "lazyrunner"` in the profile (below) |
| `T` | **Tests**: the project's test suites - run them in the background, see what failed, run one test (below) |
| `L` | **lazygit** (or your `gitTool`) without leaving lazyrunner (below) |
| `x` | Menu of everything you can do with the focused app |
| `,` | **Settings** menu (below) |

**Moving around and view**

| Key | Action |
|-----|--------|
| `h` / `l`, `Tab` / `Shift+Tab`, `←` `→` | Focus the previous / next column |
| `1`-`9` | Jump to a column |
| `j` / `k`, `↓` `↑` | Scroll the focused column one line |
| `Ctrl+d` / `Ctrl+u`, `Ctrl+f` / `Ctrl+b`, `PgDn` `PgUp` | Scroll half a page / a page |
| `gg` / `G` (`Home` / `End`) | Oldest output / follow new output again |
| `Ctrl+O` or `Alt+←` / `Alt+→` | Jump back to where you were before a jump, / forward again - as an editor's jump list. A view opened (`H` `T` `M`), `gg` / `G`, a search match, a mark or a scroll of more than half a page is a jump; the place you land on flashes, and the header shows `↶ 3/12` while there's somewhere to go back to (at most 50 places; one whose line is gone is skipped) |
| `/`, `n` / `N`, `Esc` | Search the focused column (matches highlighted), older / newer match, clear. While typing: `Tab` shows only the matching lines (a line either side), `Alt+r` takes it as a regex, `Alt+c` minds case; the prompt counts the matches. `/` again brings the column's last search back |
| `z` | Zoom: only the focused column |
| `~` | The timeline: every app's output in one list, in the order it came - each line tagged with its app and coloured by its level, a quiet stretch of more than 3 s as a dim `· 4.2 s ·` row. `j` `k` scroll (the bottom row is the picked one), `G` follows new output, `Enter` jumps to the picked line in its own column. `/` narrows it to lines holding some words, `app:orders` to an app's lines, `level:warn` to warnings and up; `f` cycles the levels as in the columns; `y` copies the picked line; `Esc` shows every line again. A request's lines are bracketed by a faint rule with its method, path and status. A strip down the right edge has a lane per app over the whole stretch kept, shaded by how busy it was, red where it logged an error, with an edge beside the time on screen |
| the rail | A column with more lines than rows has a rail at its right edge in place of a scrollbar: a map of all its lines - errors red, warnings yellow, search matches cyan, marks magenta, bookmarks in the accent, the rest dim ticks - with a bracket on the lines on screen (`▼` while it follows new output). The rest is dotted by how fast the app logged it: a dotted line at its usual pace, fuller where it logged faster, brighter where a burst came. A click on the rail jumps there, a drag along it scrolls, and the pointer on a row previews the line it jumps to, over the column. A new error that lands off-screen sends an ember down the rail to its mark, which waits for it and then settles in; `G` sends a shimmer down the map from where the view was, then down the bracket to its `▼`, a search's jump pulses its row, and the rail's top end dims while the oldest lines drop out of the buffer (not with reduced motion) |
| `H` `T` `M` `A` chips | What's new since a view was last open, in the panel's header: `H 3 new errors` (requests that failed since), `T 2 suites done · 1 red`, `M 1 pending` (a migration that appeared), `A 3 new findings · 1 critical` (what an audit scan found). The view's key or a click on the chip opens it on the first new thing; having it open clears the chip. While the audit or the migrations view is closed, what it does in the background has a chip too: `A ⠋ scanning 2 of 5`, `M ⠋ checking · 2 left` |
| `,` `A` then `v` | **Snapshot of this run**, to hand a teammate or an agent: one HTML file - each app's state, port, errors and last error (its own frames bright), the last 5 minutes' requests and slowest endpoints, the tests' failures and likely causes, Health's alerts, the stack map, what's on screen and the screen as a picture, with its secrets masked (passwords in connection strings, URL credentials and bearer tokens). Read-only - a picture, not a remote - and it never updates itself. In the project's state folder (`snapshots`, the last 5 kept), its path copied; the JSON in it is what `get_view` answers for `snapshot` |
| `,` `A` then `z` | **Diagnostics**, in the About box under Report a bug: `g` writes a new diagnostics zip in the background, and the ones written before are listed, newest first, with the lazyrunner that wrote each and its size. `Enter` looks inside one right there (`h` `l` go through its files, `j` `k` scroll), `o` shows it in its folder, `y` copies its path, `d` deletes it after a y/n. The last 5 are kept. `c` cleans up: older zips and the logs from before the current ones, picked with `Space` and gone after one y/n that says how much it frees; logs being written now, and everything else lazyrunner keeps, are never touched. What a zip is: what to attach to a bug report - lazyrunner's and the tools' versions, what lazyrunner was doing (an update it waits to switch to and what for, the screen open, the other lazyrunners open), each app's kind and state, and lazyrunner's log. Issues are public, so nothing of the project is in it: its names, paths, queries and addresses are taken out of the log, the settings and the profile keep only their shape, and the apps' output and the picture of the screen stay out. In the project's state folder (`diagnostics`); the log says where, and Alt+click on its path there (a click with `l` off) shows it in its folder. Look over its log before you share it (`Enter`) |
| `m`, `[` / `]`, `'` | Mark the line at the bottom of the focused column (or the search match it is on; `m` again unmarks), jump to its older / newer mark, list every column's marks, oldest first (`Enter` jumps, `a` writes a note, `y` copies them all as a timeline - time, app, note, line - `d` unmarks). Marked lines show a `▌`, and the list shows the picked mark's lines around it; marks and their notes go when the app starts again |
| `b` in `'` | Keep the picked mark as a **bookmark**: it asks for a name (the mark's note comes along) and keeps the line, the two lines either side, its app, when and on which branch in the project's state folder (`bookmarks.json`). The list shows the bookmarks above this run's marks. After a restart a bookmark finds its line again when its app prints one of the same shape - as `Alt+d` compares, times, ids and ports don't count - and the line is marked again: in the accent on the rail and in the column (marks stay magenta), `[` `]` jump to it, and the panel shows a bookmark chip with how many have their line (a click opens the list). Until then it says `from an earlier run` and `Enter` shows the lines it kept; one that hasn't found its line in 30 days says so, dimmed. `e` exports the bookmarks to Markdown (`bookmarks.md` in the state folder, its path copied) - name, app, time, branch, note and lines - `y` copies them with the marks as a timeline, `a` writes a note, `d` deletes one. Keeping a mark dissolves its edge into the accent, a bookmark finding its line sends the rail's ember to it and flashes the line once, and the name's input slides up from the box's bottom (not with reduced motion) |
| `f` | Filter the focused column by level: errors only → warnings and errors → info and up → all lines again. Its top row says how many lines it hides; kept for the app between runs |
| `Alt+h` | **Hide lines like this** in the focused column: a box lists its kinds of lines, the loudest first, on the one at the column's bottom (or the search match). `Enter` hides every line like it and closes, `Space` hides or shows and stays, `a` shows them all again. Times, durations, ports and ids don't tell lines apart; the whole entry goes, header and all. Errors, exceptions and answers that failed (`responded 503`) always show. The column's top row says how many kinds and lines it leaves out - a click on it opens the box; kept for the app between runs. Only the column leaves them out: they stay in the log file, the counts and the timeline (`~`), and agents still read them |
| `v` | The focused column raw (what the app printed) or parsed: a row per log entry, by level (below, "What it shows"). `Enter` unfolds the selected entry - the search's match, else the newest one on screen that folds - and folds it again; a click on an entry's fold or category does too. Kept for the app between runs (`columnViews`); `columnView` picks the view a new column starts with |
| `Alt+p` | Profile the focused .NET or npm app's CPU for 10 s, then its flame chart (below, "Profiling"); `Alt+p` again stops it. On an app that isn't running, its last captures |
| `Alt+b` | The build as a map: the Code tab's projects with the running build, else the last one, over them - each project's state and own time, the critical path in the accent colour; `w` follows what's compiling, `B` shows the build's projects alone (below, "The build map"). .NET, Rust and Java apps |
| `Alt+d` | What's new since the app's last run, in the focused column: the lines the last run printed too dim (times, durations, ports and ids don't count as a change), new ones keep their colour - `▲` before a new error or warning, `●` before any other new line - and the top row counts them: `+2 new errors · 3 fixed · 41 new lines` (`fixed?` until the app is up). `n` / `N` step through the new errors and warnings (the new lines when there are none); the rail marks only what's new and sends its ember only for a new error. The last run is kept when lazyrunner quits, so the first run after it compares too. `Enter` lists what was fixed: the last run's errors and warnings that didn't come back. A run with new errors shows them in its column (and `E` lists them); the column's number opens it this way, on the first of them. A good build says how its warnings changed since the last good one - `12 warnings (+3)` - and lists the new ones under it. `Alt+d` again shows all |
| `+` / `-` / `=` | Widen / narrow the focused column (taller / shorter when stacked) / make all equal (saved) |
| `<` / `>` | The first / last: the oldest output and following new output again in a column, the first and last item in a list or box (as in lazygit) |
| `\|` | Layout: auto (stacked below 120 cells) → columns side by side → stacked top to bottom (saved) |
| `Ctrl+L` | Clear all columns and the panel log |
| `Ctrl+R` | **Reload window**, like VS Code's: reads the settings and themes again, sets the terminal up again (screen, mouse, tab, colours) and repaints - with a little CRT show (none with reduced motion). The apps keep running. Handy after editing a setting or a theme by hand, or when the terminal got garbled |
| `t` | Theme picker: preview each theme live, `Enter` keeps one (saved), `Esc` undoes; see [Themes](#themes) |
| `?` | Key reference: each group in its own colour, the keys you use most first; from a full screen, that screen's own keys first; `/` filters it - across every screen's keys too; `j` `k` and the wheel scroll it when it's longer than the screen |
| `:` / `Ctrl+P` | Command palette: fuzzy-find any action or setting; `↑` `↓` (or `Alt+j` / `Alt+k`) choose. With nothing typed, the five you ran last come first (Recent) |

**Settings (`,` then a letter)**, saved in `lazyrunner.config.json` (the letter highlights the setting it flips):

| Key | Setting |
|-----|---------|
| `a` | Auto-restart when the git branch changes |
| `u` | Auto-start when lazyrunner opens |
| `s` | Stop/Restart all include the npm apps (off: `S` / `R` leave them running) |
| `e` | Restart the .NET apps when code changes: once saving in the watched folder has been quiet for 2 s, rebuild and restart the running ones (npm apps have their own watchers) |
| `w` | Startup checklist when lazyrunner opens |
| `r` | Run the startup checklist now (and check for an update) |
| `p` | Reload the project profile (reopens lazyrunner; on Windows the running apps carry on, unless their entry changed) |
| `P` | Open the project profile in your editor (`"editor"`): the `.lazyrunner.json` lazyrunner runs, or your own |
| `v` | Auto-update lazyrunner when it opens |
| `m` | The mouse (below); off, the terminal selects text again |
| `f` | Reduced motion: nothing blinks, spins, glides or fades |
| `g` | `L` opens the git tool beside lazyrunner, in a Windows Terminal pane |
| `i` | Nerd Font icons (on by default): the title bars, the status line, the views' headers and marks |
| `o` | `M` checks the migrations against the database when it opens (off: `r` / `R` in it) |
| `l` | Links in the output open on Alt+click (on by default; off: on a plain click) |
| `c` | What's new: the changelog, with a rail of versions - the ones since you last opened it lit |
| `A` | About lazyrunner (below) |
| `K` | Keys: rebind any action, pick a preset (below, "Your own keys") |
| `Tab` | **All settings…** (the last row, `Enter` on it too): the settings editor (below) |

**All settings** (`,` then `Tab`): every setting and the profile, edited in lazyrunner - no JSON by hand. It grows
out of the `,` menu into the whole screen. Three tabs (`Tab` between them): **lazyrunner** - this machine's settings,
for every project and for this one - **Project** - the profile - and **Keys** (below). Sections on the left (`j` `k`, `l` or `Enter` into
one), the section's fields on the right, made from the same descriptions as the profile's schema and the table under
Configuration, so every field is there, and each new one with it. A switch flips with `Enter` or `Space`, a choice
opens as a short list, a number steps with `←` `→` (or `-` `+`) within its range or is typed, text is typed - a path
completes with `Tab` and shows `✓` or `✗`, and where the repo knows the answer it offers it as `profile init` finds it:
a .NET app's project, its launch profiles, an npm app's scripts, the apps' keys. Lists add (`a`), remove (`Del`) and
reorder (`Alt+j` / `Alt+k`); an app, a variant or a database source opens into its own fields. A value is checked as
it's typed, the profile with the same checks as `lazyrunner profile check`: an error says why under its field, its
section and tab show a red count, and the profile can't be saved with one. `●` marks a value that isn't its default,
the default dimmed beside it; `r` puts the default back, `u` undoes (every change, one at a time - a move's two sides
in one), `/` searches every field of both tabs by name and meaning - each app's, variant's, source's and task's too -
and `Enter` goes there with its item open, `y` copies one. Each field shows where its value comes from - the default,
the profile (the team's), this project or every project - and what it overrides: `2 (profile: 3)`. A field set in two
places pairs them: `keepPulled`, `migrateAfterPull`, `databaseSources`, and an app's own `enabled`, `launchProfile` and
`restart` on this machine (`projects.<id>.apps.<key>`) over its profile's - they apply when lazyrunner next opens;
`m` moves a value between the team and only you (or every project and this one). The mouse works throughout: a
click picks a tab, a section or a field (twice: as `Enter`), flips a switch, takes a picker's choice or a search
result, and the pending bar's diff, save and drop; the wheel moves through the fields. This machine's settings save at once; the profile's
changes wait in a bar - `3 changes to .lazyrunner.json`, `c` shows them as a diff, `Ctrl+S` writes them, `Esc` asks
before it drops them - and only the changed keys are written, the file's order, indentation and line endings kept.
lazyrunner trusts the profile it wrote (a change from outside still asks); when the file changes on disk while you
edit, it's read in under your changes and a field changed in both places is named. What a change needs is said and
offered - `R` restarts what it needs, `p` reloads the profile - and nothing restarts by itself. A field never holds a
password: a connection string pasted with `Password=` is split, the password to the credential store (as the
database's sources keep theirs), the rest to its fields. Opened in a repo with no profile yet, lazyrunner shows the
editor with what `profile init` found - the apps as a checklist (`Space`), their fields editable - and `Ctrl+S` saves
it to the repo (`.lazyrunner.json`, for the team) or to your own profiles folder (only you). A field's name in the
log or in the startup doctor's Profile row (`keepPulled`, `apps[0] (orders).project`) is a link to it - a click, or
`Enter` on the doctor's row - and `lazyrunner settings <field>` opens it from a shell (in the open lazyrunner if there
is one), as `lazyrunner profile check` suggests for its first problem. Screen keys still go to their screens unless
you're typing. It grows out of the `,` menu, its group titles gliding to become the sections; going back to the
sections slides the fields out, going in slides them in. With reduced motion nothing in it moves.

### Your own keys

Any action's key can be yours. `keys.json`, beside `lazyrunner.config.json` in the settings folder, maps an action's id
to a key or a list of keys, on top of a preset:

```json
{
  "preset": "vim",
  "start": "a",
  "jump-back": ["Ctrl+O", "Alt+←"],
  "open-log": [],
  "task:seed": "Alt+1",
  "acknowledged": ["Ctrl+P"]
}
```

Ids are the actions' names in `list_actions` (`start`, `restart-all`, `palette`, `search`, `jump-back`...), a task's
`task:<key>` and a `,` switch's `setting:<key>`. Keys are written as in the editor - `Ctrl+R`, `Alt+t`, `Ctrl+Shift+T`,
`A` (Shift with a letter is its capital), `Alt+Left` or `Alt+←`, `F5`, `Space` - and case matters as it does on the
main screen. A key you give one action is taken from the one that had it by default; `[]` leaves an action without a
key, in the palette. A key pressed after another (`i` `c`, `,` `A`) follows its first key. `h` `j` `k` `l`, the arrows,
`Tab`, `Esc`, `Enter`, the column numbers and the scroll keys stay as they are, and text typed into a prompt, a
filter or a search is never a key. An action or key lazyrunner doesn't know is said once in the log and kept in the
file. `Ctrl+R` reads the file again.

| Preset | What it changes |
|--------|-----------------|
| `default` | Nothing: the keys in this README |
| `vim` | `Ctrl+O` / `Alt+i` jump back and forward, `:` the palette, `Ctrl+W` the layouts, `Alt+t` the timeline |
| `lazygit` | `e` opens the focused app in your editor (`Alt+e` the start sheet) - the rest already follow lazygit |
| `minimal` | Only the everyday actions keep a key, all in the left hand's reach (`a` start, `A` start all, `c` copy, `f` search, `#` keys, `` ` `` settings...); the rest are in the palette |

**The key editor** (`,` then `K`, the settings editor's **Keys** tab, or `:` keys): every action with its keys, `●`
yours and `◦` the preset's, the preset on the right of the header. `j` `k` move, `/` filters, `Enter` or `Space`
listens for the action's new key (`press a key…`, 5 s; `Esc` gives up), `a` adds a second key, `Del` unbinds it, `r`
puts the preset's back, `R` all of them, `u` undoes and `p` previews the next preset - how many keys change, which of
yours it keeps, which of its keys are taken here, each change `before → after` - and `Enter` takes it. A key another
action has says `conflicts with …`: `Enter` swaps the two, `Esc` cancels. A key the terminal or the OS takes before
lazyrunner sees it - Windows Terminal's, VS Code's, tmux's prefix, Zellij's modes, the word jumps of iTerm and Apple's
Terminal, `Alt+Tab`, `Alt+F4`, any `Win` key - says so first (`Ctrl+P is Zellij's pane mode here - it may never reach
lazyrunner`): `Enter` keeps it anyway and it isn't asked about again, `Esc` listens for another. One taken by a
terminal you aren't in shows `elsewhere`. `?` marks a default key that's taken here and names the one that does the
same. Every change saves at once. The listening keycap breathes, a conflicting row nudges, a saved row flashes green
and a new preset's keys roll in row by row; with reduced motion nothing moves.

**About lazyrunner** (`,` then `A`, or `:` about): the version and when it was released, who makes lazyrunner, and
its links - a letter (or `j` `k` and Enter, or a double click) opens the README, the changelog, the releases, the
license, a bug report with the version and OS already filled in, the diagnostics zips to attach to it (`z`), a
feature request or the source, or checks for an
update right there (`u`: what the check is doing, then how it ended, under its link; an update it finds is installed,
as the startup checklist does). Its logo shimmers in rainbow colours over a flowing rule (still with reduced motion), with Nerd Font icons
when they're on. On a tall enough terminal it counts this session up too: how long it has run, the builds (and how
many failed), the apps started, the crashes, the requests and the test runs.

Every full-screen view - requests, tests, migrations, audit, ports, the stack and code maps, the timeline, durations -
starts the same way: its name in a chip, then its keys under it, on as many rows as they need - wrapped between keys,
so each key stays in one place, all of them there at a glance. The code map's lines under the map (what the picked
part uses and what uses it) wrap the same way. A
column's title that doesn't fit leaves out the app's port before its state, and a long output line wraps at a space or
punctuation when one is near the edge, so words and paths stay whole.

### Mouse

A click focuses a column; a double click on its title zooms it (again: back). A link in the output - a URL, or a
place in a file, which opens in your editor (`"editor"`) at its line - opens on Alt+click, so a click to focus a column
never opens one by accident; `,` then `l` makes a plain click open them. Ctrl+click works too where the terminal leaves
it alone: Windows Terminal opens the URLs it finds itself on Ctrl+click, row by row, so a wrapped one comes out cut. A
file's path may be relative to its app's folder (an Angular app's `libs/...`) or to the repo. The wheel scrolls the column under the
pointer, whichever has the focus. In the menus, the command palette and the database and theme pickers a click picks
an item and a double click runs it; a click outside a box closes it. What the
pointer is over lights up, and what you click shows pressed for a moment.

**A drag over a column's text copies it** as you let go: just that text, without the borders, the columns beside it or
the gutter, and a wrapped line in one piece. The column holds still while you select, however fast it prints, and
follows its newest line again after; a drag past its top or bottom scrolls it (so does the wheel), and `Esc` lets go
without copying. In a parsed column you get the log's own lines, folded stack frames too, and a repeated entry (`×12`)
once. Elsewhere on the screen, or for the terminal's own selection, `,` then `m` turns the mouse off (in Windows
Terminal, Shift + drag selects either way).

### Motion

lazyrunner answers what you do at once, and shows it: the hint of the key you pressed and the column it acts on
flash, the column that gets the focus pulses, a box opens from its middle, a setting flashes as it flips, copied lines
light up in their column, the line the search jumps to flashes, and column widths and scrolling glide. Long work moves
for as long as it lasts: builds, starts, npm, tests and migrations have a spinner and a bar against the usual time,
and with `restartOnCodeChange` a saved change counts down to the rebuild. None of it holds you up - a key acts at once,
also during the startup checklist or the reload show, which it ends. Boxes grow to fit their longest row, and when
a selected row is still too long for the terminal its hint scrolls sideways to show the rest, its key and label staying
put. A screen slides in from its side of the bar, figures (CPU, memory, Health's readings, About's counts) roll to
their new values - a big change tinted green or red a moment - a stopped app's state breathes, and a key that does
nothing shakes the hints. `, f` (reduced motion) turns it all
off.

A column's title moves as its app changes: coming up fills its chip green from the left, stopping drains the colour it
had from the right, and a crash pulses it twice - a glance across the titles says what just happened where. An empty
column says what its app is (`not started yet`, `stopped · started 10:42`, `exited · code 1`) - a stopped one also its
last start and build (against its usual) and whether its port is free or who holds it - the focused one what starts it
too. An app with nothing to show yet - not started this session, no output, no last start or build to say - is a slim
strip instead of a whole column: its icon, its name down the strip, its state and its port (focused, `u` to start it),
and the width it frees goes to the others; it glides out to a whole column once it starts or prints anything (at once
with reduced motion). When no app has anything to show yet, they all keep whole columns; stacked top to bottom, a slim
app is its title row alone. A click on a strip focuses it, as `h` `l` `Tab` and its number do. The panel's log keeps each line's mark (`✓` `×` `!` `▸`) in a column of its own, the newest line slides
in from the right, and a line too long for the panel scrolls sideways, its time and mark staying put. The settings
(`,`) show as switches - a green `●` on, a dim `○` off - grouped under Startup, Running, Display and Integrations when
there's room.

### During a build

.NET builds run one at a time; `R`, `B`, `r`, `b`, `U` and `!` wait for the current one (`S` cancels it). Everything
else keeps working: the database screen, `npm ci` next to the build, starting an npm app, `s` to cancel just the
focused app's build or take it out of the queue, and `q`.

## What it shows

- **Each column's title:** a spinner and progress bar while building or starting, with an estimate from previous runs
  (`23s / ~41s`); a pulsing dot until the app is up; then its URL, response time (`12 ms`, `slow 1.4s`, `not
  responding`) and how long it took to start. The response time comes from requesting the app's own health endpoint
  (`"health": { "path": "/healthz", "expectedStatus": 200 }`), else its Swagger page (`/` otherwise), every 5 s.
- **The layout:** the apps side by side, or top to bottom when the terminal is narrower than 120 cells (a Windows
  Terminal pane, a laptop screen); `|` picks one for good.
- **Each column's info line:** CPU and memory of the app's whole process tree with sparklines, requests per second for
  .NET apps, and error / warning counters.
- **Builds** show real progress: projects done out of those in the dependency graph (`23/41`), warnings counted
  instead of flooding the column.
- **Log lines** are coloured by level, and every app's full output is saved to `<project>/logs/<app>.log` in the
  state folder (below), so `o` lets you search all of it.
- **The parsed view** (`v`, per column): a row per log entry instead of a line per line - ASP.NET's console entries
  (`info: Category[id]` and the indented lines under it), Serilog's `[10:00:00 INF] …` and plain lines each become one.
  A row is the level in a filled capsule (`▐INF▌`, `▐WRN▌`, `▐ERR▌`, `DBG` dimmed), the time it came (the one the line
  says, for Serilog), its category trimmed to its last parts (`EFCore.Command`, `Hosting.Lifetime` - a thin `│` under
  the same one; the pointer on it, or the panel's notice line for the selected entry, says it in full) and its message,
  the whole row in its level's colour. An exception folds to its message, the exception's line and its first frame in
  the app's own code (a link), with `▸ +18 frames` under it; `Enter` unfolds it downwards, the count running down as its
  lines wipe in, a `╭ │ ╰` bracket beside it in its level's colour. An EF Core command is one row - `SQL 12 ms`, a
  small bar against the slowest command of the endpoint that ran it, and its SQL. A line that comes again and again -
  `npm verbose …`, `webpack compiled` - is one row with its count, `×12`, lit for a moment as the count rises. Angular
  and Vite print no levels: their errors and warnings are by the colours the raw view gives them, the rest `INF`.
  Search, `f`, marks, `y`, links, `O` and the rail work on the entries - the rail counts them, its ember lands on the
  entry. `v` keeps the entry at the bottom where it was, the column opening from its middle, and its title says what
  it did for a moment: `parsed · 1,204 lines → 312 entries`. The entries are built as the lines arrive and kept with
  them; the raw lines are still all there (`v`, `o`).
- **Links** in output are underlined: URLs, and places in files - a build error's `Orders.cs(12,5)`, a .NET stack
  frame's `in …\Checkout.cs:line 42`, a node or jest frame's `src/cart.ts:12:5`. A click opens a URL in the browser
  and a file at its line in your editor (`"editor"`); a bare file name is looked for in the project, outside build
  output and `node_modules`.
- **A scrollbar** on the right of a column with more output than fits shows where the lines on screen are; it is
  bright while the column is scrolled back (`G` follows new output again).
- **The terminal tab** title and progress show the overall state; **desktop notifications** cover a failed build, a
  crash, and a slow start finishing - while you're elsewhere: a terminal that says it has the focus gets none. `,` then
  `n` turns them off (or on again).
- **An app that crashes starts again by itself** when its profile says `"restart": "onCrash"`: after a wait that
  doubles each time (1 s, 2 s, 4 s, at most 30 s), its title counting it down (`↻ 2 · 3s`) while the wait drains along
  the title's rule - `s` cancels it. After 3 crashes within 2 minutes it's held (`↻ held`, its border pulsing red once,
  a notification, and the status line with its last error) until `u` starts it; once it has stayed up a minute its
  crashes are forgotten. A stop you asked for, a restart or a branch change never counts, nor a clean exit. `Alt+x`
  shows its crashes.
- **After "Ready"**, the log shows a startup timeline per app.
- **The screens** - Stack `K`, Problems `E`, Requests `H`, Migrations `M`, Audit `A`, Lint `I`, Tests `T`, Ports `P`, Durations `D`, Timeline
  `~`, Database `d` - each start with a bar naming them all with their keys, the open one lit (just the keys when the names don't
  fit). Another screen's key, or a click on its name, goes there on the app the open one is looking at - the Map's
  picked box, the requests' app, the migrations' context, the audited app, the project linted, the picked suite or port - with its column
  focused: `M` on the Map shows the picked app's migrations, `H` its requests alone. A screen's own key still closes
  it, and no screen keeps another's key for itself: they go to their screen from every screen (the tests watch with
  `w` / `W`, the database screen pulls again with `.` and links with `Ctrl+L`, a source changes with `c`). A screen
  with nothing to show yet says why and leaves you where you were. A card or a y/n box over the database screen keeps
  the screen keys until it's closed, so what you typed or picked in it isn't lost.
- **Alike on every screen**: a key a screen doesn't use does what it does on the columns (`?` keys, `:` commands, `,`
  settings, `L` lazygit...); every screen with rows filters them with `/` (`Esc` drops the filter, then closes) and
  copies the picked one with `y` - the stack map, code map, health cards and flame graph have no rows, and keep their
  own `/` search and `y` copy (a path, the top frames) or the columns' copy box; `v` shows errors (or the vulnerable
  packages) only, `p` profiles the picked app, `.` does the picked thing again (sends a request again, pulls again),
  `O` opens the picked thing in your editor, and `r` reads again (on the tests `r` runs, on the code map it shows the
  implied edges, on the database screen it rewinds - there `u` counts the changes again).

## Startup checklist

When lazyrunner opens, a short splash checks for a lazyrunner update, git, the .NET SDK and Node.js / npm, whether the
apps' ports are free, whether the active database's server answers, each npm app's packages against its
`package-lock.json`, and which project and branch it runs - and, with `coverage` on, whether every test suite can
collect its code coverage. The checks run side by side. The apps don't wait long for
the update check: once everything else is done it gets 2 s more, then goes on in the background. An update it installs
is switched to when nothing is in the way: a build, tests, a box or something being typed is, and the log says what it
waits for; a full-screen view isn't once you've pressed nothing for 3 s, and it opens again after. Problems also go to the panel log. Once every check is done, `r` runs the
ones that failed or warned again - a failed update, a port that was busy - without closing it; any other key closes it.
At startup it moves on by itself after a few seconds, the time left draining along its bottom edge. Opened by hand
(`,` then `r`), or once you've pressed `r`, it stays up while there is something to retry, until a key closes it -
unless it installed an update: then lazyrunner reopens on it by itself.
Turn it off with `,` then `w`.

It's laid out as a doctor: a header with the project, a bar of the checks done (`7 / 10 checks`), how many passed,
warned, are blocked and were skipped, how long they took and the slowest; then the checks under their groups' headers:
Environment (lazyrunner, git, the .NET SDK, Node.js / npm), Project (the profile, the ports, the branch, the session), Database,
Packages and Update - each header with its group's worst result and time, every group open unless the terminal is too
short for them all. Each check shows how long it took with a bar of that against the slowest, and a `FIX` tag when it
has one; a failed check has a red edge and a warning an amber one, a skipped one is dimmed. Beside the list (under the
picked check, on a terminal narrower than 118 cells) are the picked check's details: what it found, what its problem
holds up, the keys that fix it, and the other problems. A legend and the keys close it. Unless reduced motion is on it
moves too: the counts tick up as the checks finish and pulse as they change, each check's mark lands bright, the
selection bar glides between the rows (and flashes going round the end), and once nothing blocks the start a bar with
an hourglass drains with the countdown to it.

`j` / `k` (or a click) move through the checks as they're drawn, from the first; `n` / `N` jump to the next and
previous problem; a click on a check's `FIX` tag runs its fix.
It fixes what it can: `f` runs the picked check's fix (or the first problem's when it has none), `a` every safe one in
turn, and `i` ignores a problem for this run - it holds nothing and counts as skipped:

| Problem | `f` | With `a` |
|---------|-----|----------|
| An npm app's packages missing, or `package-lock.json` changed | `npm ci` for it, its last line on the check's | yes |
| A port another process holds | stops that process (only one that still holds it, never the system's) | no |
| A port Windows reserved | copies `net stop winnat; net start winnat` for an elevated terminal | no |
| The database server doesn't answer | the database screen, once the checklist closes | no |
| The update check failed | checks again | yes |
| A suite can't collect coverage (`coverage` on): a .NET test project without `coverlet.collector`, a vitest one without a coverage provider | `dotnet add <project> package coverlet.collector`, `npm install -D @vitest/coverage-v8` in the vitest app's folder - each command in the check's details | no |

A fix that worked turns its edge green with a flash; one that didn't pulses red. At startup a failed check holds the
start until it's fixed or `Enter` starts anyway, and once nothing blocks it any more it counts down - `starting in 3 s`
- to the start; `Esc` holds it there. `c` copies it all as a Markdown report for an issue - lazyrunner's version, the
project and its apps with their ports and folders, each check's result and time, and what fixes the problems, with
secrets masked - the names stay, so look it over before you paste it.

## Session

When lazyrunner closes it keeps the session for this branch, in the project's state folder: the apps that were
running, the focused and zoomed column, the open screen (`K` `H` `M` `A` `I` `T` `P` `D` `~`) on the app it was looking
at - the requests' filter, errors only, endpoint and tab, the tests' filter, the audit's filter - and each column's
search and `Alt+d` mode. Scroll positions and the jump list aren't kept: the output is new - but a handover (an update
reopening lazyrunner, the apps' lines carried over) scrolls each column back to where it was.

The next time it opens, the startup checklist offers it in the Project group: `Session · 2 h ago · 3 apps were
running`, the age green within the hour, in the accent within the day, amber when older - and after a week it isn't
offered. A session from another branch says so (`· from main`). With auto-start on, the start **starts the apps that
were running** instead of all of them (`U` still starts everything): a bar fills along the doctor's bottom edge as they
come up, then it closes. With auto-start off, `f` on the row starts them. `i` on the row starts afresh, the session
kept as it was (`i` again offers it again); `lazyrunner --fresh` does that from the command line. The last 3 sessions
are kept: `[` `]` on the row pick another (`· 2 of 3`). While the resumed apps come up each has a chip - amber while it
starts, green once up, red if it stopped. Once the checklist closes - its outline shrinking into the status line - the
screen comes back as it was, and the resumed columns fade in from the background one after another as their apps
start, each title typing itself in (not with reduced motion). An app the session names that the profile no longer has is left out, with a
line in the log. `restoreSession` (`,` then `k`) turns it off.

## Database (`d`)

.NET apps that use user secrets read their connection strings from `secrets.json` in the user secrets folder
(`%APPDATA%\Microsoft\UserSecrets\<id>\` on Windows, `~/.microsoft/usersecrets/<id>/` elsewhere). lazyrunner lists
every SQL connection string there as `database @ server`, never showing passwords. Choosing one makes that line active
and comments out (`//`) the others with the same key, checks the file is still valid JSON, keeps the previous version
as `secrets.json.lazyrunner-backup`, and restarts the running .NET apps (no build needed). `n` adds an entry: a copy
of the selected one with another database name; `y` copies the highlighted line as it is in the file,
password included. Databases on the highlighted one's server that no connection string names are listed under the
table (`+ 2 more on localhost not in secrets.json`, SQL Server's own left out): while you type the name after `n` they
narrow to what matches, and `Tab` fills one in.

`a` puts every server the connection strings name next to `secrets.json`, in a box: under each server that answers,
its databases - `●` in a connection string too, `+` in none, `✗` in one but gone from the server - and a server that
doesn't answer (an old name of this machine) in red with its connection strings. `Enter` acts on the picked row (adds
a `+`, takes a `✗` out, goes to a `●`; on a server it folds its databases, as `Space` and a click do, `z` every server), `+` adds every `+`, `-` takes every `✗` out, and `r` does both: `secrets.json`
made to match the servers. The one in use is never taken out, and nothing on a server is touched. What changes moves
(not with reduced motion): a row taken out strikes through, then folds away; a row added slides in, its `+` turning
into a green `●`; the counts roll to their new numbers - whoever made the change, you or an agent (`database` op
`sync`).

It's a screen in the bar like the others, a row per connection string: whether its server answers - each is tried as
the screen opens, `◌ checking` breathing meanwhile, then `● 12 ms` or `✗ no answer` (`– local` for LocalDB or a
pipe), or `✗ no database` when the server answers but no longer has it - the apps on the active one, how many migrations are pending on that database, and when you last switched to
it. `/` filters, `h` `l` pick another key when there are several.

### Save points

To check the same case again - a bug that needs the data in one state, which the action under test changes - make a
save point first and rewind to it after each try. Under the databases, the highlighted one's save points are a rail:

```text
 SAVE POINTS · Shop                               SINCE "before approval" · 10:42            3 tables changed
  ⡗ ◉  now  ◂ you are here                                      removed │ added
  ⡇    +12 −2 rows in 2 tables, ~1 changed         AuditLog             │▰▰▰▰▰▰▰▰▰▰   +12     88 020 → 88 032
  ⡇ ◆  before approval  10:42  snapshot            Drafts             ▰▰│              −2         47 → 45
  ⡇                                                Approvals            ◆            ~ changed        412
  ⡇ ◇  after import  09:15  backup
```

| Key | Does |
|-----|------|
| `s` | A save point of the highlighted database: a SQL Server database snapshot, made in a moment whatever its size (copy-on-write, beside its data files) |
| `S` | A save point that's a `COPY_ONLY` backup, in the server's own backup folder: slower, but as many as you like |
| `r` | Rewinds the database to the picked save point, after a yes that says what's lost |
| `R` | Pins the picked save point (again: unpins it): a restart rewinds to it first |
| `u` | Counts the rows again |
| `Tab` | Gives the rail the keys: `j` `k` pick a save point, `F2` renames it, `Del` drops it (a snapshot is dropped on the server; a backup's file stays), `Esc` goes back to the databases |

A save point is named `before 10:42` and keeps each table's row count - and a checksum of the tables with at most
50 000 rows, so rows changed in place show too. Beside the rail, what changed since the picked one: rows added grow
right in green, removed left in red, a table whose rows changed though their count didn't is an amber `◆`, the
biggest change first. They're counted as the screen opens and with `u`.

Rewinding stops the .NET apps on the database, takes it for itself (`SET SINGLE_USER WITH ROLLBACK IMMEDIATE`),
restores it (`RESTORE DATABASE … FROM DATABASE_SNAPSHOT`, or from the backup's file) and gives it back
(`SET MULTI_USER`, after a failure too), then starts the apps again. The yes it asks for names what's lost: what
changed since, the other sessions connected to it (a SQL client) - they're cut off - and the database's other snapshot
save points: SQL Server reverts only from a database's one snapshot, and restores over one with none, so they're
dropped first. A snapshot dropped outside lazyrunner shows as gone.

While a save point is pinned (`R`), a restart you ask for - `r` or `R` on the columns, `lazyrunner restart`, an agent's
`restart_apps` - rewinds to it first and the apps start once it's done; with `"rewindPinned": "everyRestart"` the
restarts after a code change rewind too. A start of an app on the database waits while a rewind runs. The status bar
says so: `⟲ before approval`.

The SQL runs through `sqlcmd` (`winget install Microsoft.Sqlcmd`; the ODBC one or go-sqlcmd), with the server,
database and login of the connection string; a SQL login's password goes to it in `SQLCMDPASSWORD`, never on its
command line, and never shows in the log or to an agent. The save points are kept in the project's state folder
(`save-points.json`); the snapshots and backups are the server's. SQL Server only: snapshots need 2016 SP1 or later
(Express and LocalDB included).

An agent can read a database too (`query_database`; SQL Server 2017 or later), never write it: lazyrunner refuses
anything but one `SELECT` (or `WITH ... SELECT`) before it runs - `INSERT`, `UPDATE`, `DELETE`, `MERGE`, `EXEC`, DDL,
`SELECT ... INTO`, `SET`, `DECLARE`, `WAITFOR`, transactions, `OPENROWSET` and the like, `sp_` and `xp_` procedures,
`NEXT VALUE FOR` and a second statement after `;`, wherever they stand outside strings, `[names]` and comments. What
passes runs in a transaction that's always rolled back, waits 5 s at most for a lock and 30 s for its rows, and stops
after `max_rows` rows (100 by default, 1000 at most); a value over 500 characters is cut, and the answer says so. The
log says what it reads - `▸ claude-code · shop: queries Shop (read-only): SELECT TOP 5 ...` - and never the connection string.

### Copies, backups, exports and imports

Each row says how big its database is - `2.4 GB` and a bar beside it, as a share of the biggest one listed - and the
keys there make files of it, or a new database from one:

| Key | Does |
|-----|------|
| `c` | Copies the highlighted database to a new one on the same server: its name is asked for (`Shop_copy`, then `Shop_copy2`... while those are taken), then a `COPY_ONLY` backup is restored `WITH MOVE` to new files (`<data folder>\Shop_copy_<logical name>.mdf`, `.ldf`), and the backup on the way is deleted (`xp_delete_file`) - or left in the backup folder, and the log says so |
| `b` | Backs it up to `Shop_20261123_1042.bak` in the server's own backup folder (`COPY_ONLY, INIT, STATS = 5`) |
| `e` | Exports it to `Shop_20261123_1042.bacpac` with SqlPackage, into lazyrunner's folder for the project - portable across SQL Server versions and to Azure |
| `i` | Imports the picked file as a new database: a `.bak` restored `WITH MOVE`, a `.bacpac` through SqlPackage |
| `Del` | Drops the highlighted database, after a yes that names it and its size: its save point snapshots go first, everyone still connected is cut off, and its connection string leaves `secrets.json` (the file before is kept as `secrets.json.lazyrunner-backup`). Never the one in use, nor one a running app is on. On a database that's no longer on the server (`✗ no database`) or a server that doesn't answer (`✗ no answer` - an old name of this machine), the yes only takes the connection string out of `secrets.json`, and `a` takes out every one to that server |

A copy or an import never goes over a database that's there: the name is checked first, and the SQL stops itself
when the database has turned up meanwhile (`IF DB_ID(...) IS NOT NULL THROW`). Once it's made, its connection string
is added beside the others, as `n` adds one, and the screen offers to switch to it.

Under the save points, the **files**: the `.bak` files lazyrunner made in servers' backup folders and the `.bak` and
`.bacpac` files in its own folder for the project - `%LOCALAPPDATA%\lazyrunner\<project>\databases` on Windows, the
state folder's `<project>/databases` elsewhere, outside the repo so nothing backed up or exported can be committed. Put
a file there to import it. Each shows its size as a bar and its age, older ones dimmer; `Tab` (after the save points'
rail) gives them the keys: `j` `k` pick one, `i` imports it, `Del` deletes it after a yes (one in a server's backup
folder is deleted by the server, with `xp_delete_file` - never `xp_cmdshell`).

The server reads a `.bak` itself, so a `.bak` can only be imported on a server that can open it: one in its own
backup folder always can; one in lazyrunner's folder only on a server on this machine whose service account may read
that folder - else it says so. A `.bacpac` is read by SqlPackage here, so it can go to any server.

Exports and `.bacpac` imports need SqlPackage (`dotnet tool install -g microsoft.sqlpackage`; lazyrunner finds it on
PATH, among the .NET global tools, or where the DacFx installer puts it). When it's missing, `e` and `i` offer to
install it - never without a yes. Its connection string, password and all, goes to it in a response file in
lazyrunner's state folder, deleted as soon as SqlPackage has read it - never on its command line.

The startup checklist checks both, for a project whose APIs keep their connection strings in user secrets: `sqlcmd`
and `SqlPackage` with their versions, or a skip saying what needs them. `f` on SqlPackage's line installs it; on
sqlcmd's it copies `winget install Microsoft.Sqlcmd`, for a terminal of your own (winget may ask for admin rights).

A job washes across its database's row as it runs, saying how far it is - `backing up · 64% · 1.5 GB of 2.4 GB ·
about 20s left` from the server's `STATS`, or an export's `table 112 of 214` - and folds into a file icon when it's
done; a new database is a ghost row filling as it's restored.

`o` opens the folder the files are in, in the system's file manager (Explorer, Finder, `xdg-open`): lazyrunner's own
folder - where exports, files to import and pulled `.bacpac`s are - or, with the files picked (`Tab`), the picked
file's folder with it selected. A backup in another server's backup folder isn't on this machine: `o` copies its path
and says it's on the server. A finished backup, export or pull says `o` in its log line too.

### Pulling a copy from another environment

`p` pulls a copy of another environment's database - QA, staging - onto the server in use, as a new database, and
switches to it; `.` pulls again from the last source, a one-key refresh (as `.` repeats the last action elsewhere). The sources are in the profile, without
secrets:

```json
"databaseSources": [
  { "name": "qa-shop", "server": "qa-sql.example.com,1433", "database": "Shop", "auth": "sql", "user": "reader" },
  { "name": "qa", "server": "qa-sql.example.com,1433", "auth": "sql", "user": "reader" },
  { "name": "staging", "connectionStringEnv": "SHOP_STAGING_DB" }
],
"afterPull": ["scripts/local-urls.sql", "scripts/test-logins.sql"],
"keepPulled": 2,
"migrateAfterPull": true
```

`auth` is `sql` (a user, and a password asked for once), `windows`, or `entra` (not supported by pulls yet: give such a
source `connectionStringEnv`); a whole connection string can come from an environment variable instead. A SQL login's
password is asked for the first time on a small card - typed masked, a `•` a character - and kept in Windows
Credential Manager under `lazyrunner/<project>/<login>@<server>`: sources with the same server and login share one (a
password 1.118.0 kept under `lazyrunner/<project>/<source>` is found there and moved quietly). It's never written to the
profile, the config, a log or an answer to an agent, and `y` never copies it; `,` changes it or, with nothing typed,
`Del` forgets it. Other OSes' credential stores aren't supported yet: there, it's asked for each time.

A source **with** `database` is one database: `p` pulls it, `.` pulls it again. A source **without** it is a whole
server: its databases are listed and picked (below). Both can be in one list, also for the same server. The same list
under the project in `lazyrunner.config.json` (`"projects": { "<id>": { "databaseSources": [...] } }`) is this
machine's only - a server only you use, or one you're trying out; with the same name in both, yours wins, and the
list marks it `only mine`.

**The Sources section** is under the files on the database screen (`Tab` to it): every source, the team's and yours. A
whole server opens (`Enter`) into its databases - name, size, when it last changed, where the login may see it
(`sys.databases`, `sys.master_files`, the index usage since the server's start; `-` otherwise, never a failure) - as
last listed: the list is kept in lazyrunner's state with its age, so opening the screen never reaches the server; `r`
lists again and `/` filters. Everything run against a source only reads. On a remote database (a database source, or
one under a server):

| Key | Does |
|-----|------|
| `p` | Pulls it, as above |
| `e` | Only exports its `.bacpac` into lazyrunner's folder - no import, no switch; it shows in the files list |
| `i` | Imports it as a new local database without switching to it |
| `l`, `Ctrl+L` | Links a local database to it (below) |
| `+` | Keeps it as a database source of its own (`<server source>-<database>`), saved where the server source is |

On a source, `,` sets or changes its password, `c` changes it and `Del` takes it out of its list (asked - nothing on the
server is touched - then offering to forget its password when no other source shares it).

**Adding a source without JSON.** `a` in the Sources section - or `p` when there's no source yet - opens a form: name,
server, login (SQL, Windows, or an environment variable), user, password (masked, straight to Credential Manager),
database (the whole server, or one) and where it's saved - the team's (the profile) or only mine (this machine's
config). Pasting a connection string (`Ctrl+V`, or typed into the first field) fills it: `Data Source`/`Server`,
`User ID`, `Initial Catalog`/`Database` and `Integrated Security` go to their fields, the password to the credential
store, and what a pull sets itself (`Encrypt`, `TrustServerCertificate`, timeouts, `Application Name`, `Pooling`...) is
left out and listed once; `host,port\instance` keeps `host,port`. The name is suggested from the server (`qa-sql` is
`qa`), lowercase and free. `Ctrl+G` (or `g` on a choice) tries it - signs in as a pull's check does and lists its
databases - and `Database` becomes a pick of them, the whole server first; picking several (`Space`) makes a database
source each, `<name>-<database>`. `Enter` saves it. The profile keeps its shape: only `databaseSources` changes - its
item added, replaced or taken out, written as the items around it are - with the file's order, indentation and line
endings, and lazyrunner trusts the profile it just wrote without asking (a change from outside still asks). `c` opens
the same form filled in.

**Links.** A local database can be linked to its remote twin: `Ctrl+L` on one (the table at the top) suggests the closest
first - the same name, then the same without a pull's suffix (`Shop_qa_20261123` is `Shop`), then the most alike - lit,
its matching part underlined; `Enter` takes it, `j` `k` pick another. `l` on a remote database in Sources links the
other way round, and `Ctrl+L` on a linked database unlinks it (`L` is lazygit there too, as on every screen). A pull or an import from a source links what it made. Links
are this machine's, in lazyrunner's state. A linked row says `↔ qa/Shop · pulled 12 d ago`, and `•` when its twin changed
after the copy, where the server says so.

**`U` updates a linked database from its twin**, as a pull's graph with one more step: export from the twin, import it
as a new database beside the local one, the after-pull scripts and migrations on that, then **swap** - the apps on the
old one stop, it's renamed `Shop_old_<yyyyMMdd>` and the new one takes its name `Shop` (`ALTER DATABASE ... MODIFY NAME`,
`SINGLE_USER WITH ROLLBACK IMMEDIATE` then `MULTI_USER`, in one batch), and the apps start again. Connection strings,
other tools and the SQL client keep working, since the name stays. Nothing is dropped or renamed before the new copy
is fully in; `x` before the swap, or a failure, leaves everything as it was (the new copy dropped), and a swap that fails
puts every name back. Afterwards the old copy is offered for dropping (or kept, as `keepPulled` says). The setting
`stalePulled` (days, off by default) dims a linked database older than that and puts `U` in its hint - lazyrunner never
pulls on its own.

With several sources `p` asks which. The pull then runs in the background while the apps keep working on the database
in use - one database job at a time - through these steps:

| Step | Does |
|------|------|
| check | Asks the source who lazyrunner is there (`SELECT SUSER_SNAME()`, through sqlcmd), so a wrong server or login fails at once |
| export | Counts the source's tables, then exports a `.bacpac` of it with SqlPackage into lazyrunner's folder for the project - the only thing ever run against a source, and it only reads |
| import | Imports it on the server in use as a new database, `Shop_qa_20261123` (`Shop_qa_202611232`... when that's taken) - never over one that's there, and never on a source's server |
| after-pull | Runs the profile's `afterPull` scripts on it, in order, through sqlcmd (`GO` lines split a script into batches), stopping at the first error with its script's name: point integration URLs at local, reset test logins, mask personal data |
| migrations | With `migrateAfterPull` (the profile's, or the setting's), applies each DbContext's pending migrations to it, as the migrations screen does |
| switch | Adds its connection string beside the others and makes it the one in use, restarting the APIs - as `Enter` does, `secrets.json.lazyrunner-backup` and all - and waits for them to answer again |

The pull shows as a graph of its steps under the databases, drawn like the stack map: a box per step left to right, the
switch fanning out to the APIs it restarts. It takes only the rows it draws - its header, a row of boxes and the picked
step's line - so the databases above keep theirs; once the switch is reached it scrolls to the APIs and grows downwards
to them (every frame; at once with reduced motion). Short of rows it cuts under a whole box, never through one. Done steps are solid, the running one lit with its `●` breathing and dots
travelling into it - faster while data flows - and the ones to come dashed; a step that finishes settles into `✓` with
one glint, and the edge to the next draws itself in before that one lights. Under the graph, the picked step's line:
what it runs, a progress bar of the tables SqlPackage reports (`112 / 214 tables · dbo.OrderLines · 612 MB so far`), and
about how long is left. `Tab` gives the graph the keys: `h` `l` pick a step, `Enter` opens its whole output (SqlPackage's,
a script's, sqlcmd's), a click picks one. Once it's done each box keeps how long it took, the slowest tinted; one light
sweep, and it folds into a summary row. A step that fails pulses red twice and keeps a red border, the steps after it
dim, and the error's first line shows under the graph. Narrower than its boxes, the graph scrolls sideways to the
running step; much narrower, it's a list.

`x` cancels the running step: the source is untouched by then, and a half-imported database is dropped. A copy that's
whole - its scripts or migrations failed - stays, its connection string added, for `Del` to drop. `keepPulled` keeps
the newest pulled copies of a source and, after a pull, offers to drop the older ones (never the one in use); the
setting of the same name overrides the profile's on this machine.

Pulled data can be personal data: the `.bacpac`s stay in lazyrunner's folder, outside the repo, and the after-pull
scripts are the place to mask it. Pulling needs sqlcmd and SqlPackage, as copies and exports do.

## lazygit (`L`)

`L` opens [lazygit](https://github.com/jesseduffield/lazygit) in the project's folder without leaving lazyrunner. It
takes over this terminal; `q` in lazygit brings lazyrunner back. Meanwhile the apps keep running and lazyrunner keeps
watching them (a branch you switch to in lazygit restarts them as usual, if that setting is on), and quitting or an
update waits until you're back. With `,` then `g` in Windows Terminal, `L` opens lazygit in a pane beside lazyrunner
instead, so you see both. Another git tool: `"gitTool"` (for example `"gitui"`). lazygit has to be installed (`winget
install JesseDuffield.lazygit`, `scoop install lazygit`).

### Worktrees (`Alt+w`)

`Alt+w` lists the repo's worktrees, as `git worktree list` has them: the main checkout first, each in a colour of its
own that its path picks, so it stays the same. A row shows the folder's name, `here` on the one lazyrunner runs, its
branch (a detached one's commit), how many tracked files it changed (`●3`), how far it's ahead of and behind its
upstream (`↑2 ↓1`; `=` when level, nothing without an upstream), how long ago its last commit was, how big its folder
is, and where it is. The header says how much space is free on the repo's volume. What git and the folder walk find is
read in the background and fills the rows in as it comes; a walk that runs out of time gives the size as a floor
(`≥12 GB`).

`j` `k` pick one and `Enter` switches lazyrunner to it. With the same profile it switches in place: the apps stop
here and, if any was running, start there. With another profile lazyrunner reopens on it. The columns wipe in from the
left and the rule above the panel flashes the worktree's name once; while lazyrunner runs a linked worktree, that rule
carries its name in its colour. `/` filters the rows, `y` copies the picked one's path, `c` copies the database it
uses for it (Databases, below), `r` reads them again and `Esc` closes. An agent reads the same list with `get_view` `worktrees`.

Each worktree can have a lazyrunner of its own. Run `lazyrunner` in another worktree of the repo while one is open and
a second one opens there, beside the first; run it in a checkout that has one already and that one is told to start,
as before. (In another project, with only one lazyrunner open, that one reopens on it, as before.) The list shows the
worktrees another lazyrunner runs: `lazyrunner` and a dot for each of its apps in its state's colour - green up, amber
starting or building, red crashed, hollow grey stopped (`lazyrunner ●●○`) - read again every second while the list is
open. `Enter` on such a row doesn't switch: the log says where that lazyrunner runs (its PID and folder).

A worktree an agent got a lazyrunner of its own for (Agents, below) says `headless` instead (`headless · ends with the
session` when it lives only as long as the agent's session), with the same dots. Every row also names the agents that
called its lazyrunner in the last 10 minutes, so the list is the agents' board: what each is doing right now -
`building Orders`, `testing 41/120` (a thin underline gliding under it as the tests go), `queued behind fix-login`, or
`idle 3m` - cross-fading as it changes. A lazyrunner writes its agents' progress to the registry as it changes, once a
second at most. The header says how full the machine's run gate is: `runs 2/2 · 1 queued` (Agents, below). `Del` on a
worktree an agent called in the last 10 minutes, or `Enter` switching this lazyrunner away from one, asks first: `an
agent (claude-code · reviewer) is working here - y to do it anyway`; a second `y` (the removal's own) removes it as
always; a branch switch on the Branches tab (below) asks the same. You can take a headless
one over - its apps keep running, now in a terminal you see: `Enter` on its row while nothing runs here switches this
lazyrunner to that worktree in place and pulls the running apps over (with another profile there, or apps running here,
the log says to open lazyrunner in that worktree instead); or run `lazyrunner` in that worktree. The headless one hands
over its apps' jobs and output pipes, the new one checks them and says so, and the headless one quits without stopping
anything. If anything fails on the way, the headless one takes its apps back and carries on, and the new one says why.

A linked worktree keeps its own state in a folder of its own under the project's state folder
(`worktrees/<folder>-<hash>`): the session lazyrunner resumes, the apps' last runs and log files, build stamps and
warnings, test results and their history (a suite's merged results too), the kept log levels and the faults set. The
requests and tunnels are each lazyrunner's own anyway. The main checkout keeps its state where it always was. What's
the project's is shared by its worktrees: durations and timings, health targets, launch choices, saved faults,
bookmarks and database links. Two lazyrunners write the files they share - and the settings, the keys and the trusted
profiles - under a lock, each change into the file as it is then, so neither loses the other's. A profile trusted in
one worktree is trusted in the others of the repo while it's the same file; a changed one asks again.

When another lazyrunner open runs a newer version, the panel says `v1.156.0 · restart to update`. An update while
others are open leaves them on their version until they restart, and says how many.

`n` makes a new worktree. A small form slides up under the list:

- **Branch**: a local branch, a remote one (`origin/fix-login` makes a local `fix-login` that tracks it), a new name
  (a new branch from the current HEAD), or `#123`: that pull request's branch, which `gh pr view` names and lazyrunner
  fetches first. `#123` needs [gh](https://cli.github.com) on PATH; without it the form says so. `Tab` completes from
  the local and remote branches.
- **Folder**: beside the main checkout, its name and the branch's (`C:\work\shop` and `fix/login`:
  `C:\work\shop-fix-login`) until you type another. A folder that's there and isn't empty is refused.
- **Bring my local changes**: on when the checkout lazyrunner runs has changed tracked files (the form says how many);
  `Space` toggles it. `↑` `↓` move between the fields, `Enter` makes it, `Esc` goes back.
- **Database**: while the apps use a SQL Server database, whether the new worktree shares it (the default) or gets a
  copy of its own, made once the worktree is (Databases, below). `Space` toggles it.

git checks a branch out in one worktree only. When another worktree has the branch, the form says where (and that
worktree's row says so too), and `Enter` offers two ways round it: `g` goes to that worktree, as `Enter` on its row
does, and `b` makes a branch of its own, `<branch>-2` (or the next free number), from it.

The steps then run as rows in the startup checklist's look - a spinner and the time while one runs, a tick or a cross
once it's done - in the background, so lazyrunner stays live:

1. `git worktree add` (`-b` for a new branch, `--track -b <name> <path> origin/<name>` for a remote one). If it fails,
   nothing is left behind: not the folder, not a branch it made.
2. Your local changes, when toggled: `git diff --binary HEAD` of the tracked files (staged or not, binary ones too),
   applied there with `git apply`, so they're changes there as well, not commits. Untracked files stay behind.
3. The files git ignores that the profile's `"worktreeFiles"` globs name, copied to the same place: by default
   `.env*`, `**/appsettings.*.local.json` and `**/environment*.local.ts`. Only ignored files are copied (`git ls-files
   --others --ignored --exclude-standard`), never from `node_modules`, `bin` or `obj`. User secrets need no copy:
   they're kept by `UserSecretsId`, outside the repo, so every worktree shares them.
4. The installs the apps need to start: `dotnet restore` of each .NET app's project and `npm ci` once per npm app's
   folder, run in the new worktree. A command app's install says "run it there": `i` installs it once lazyrunner is in
   the new worktree.

Once every step is done lazyrunner switches to the new worktree, as `Enter` does. A failed step stops the rest and
says why on its row; after `git worktree add` the worktree stays (`Del` removes it), and `Esc` closes the rows.
`Esc` while they run hides them: the steps carry on, and the switch still comes.

Below `diskFloorGb` (15 GB unless you set it) of free space on the repo's volume, a new worktree is refused with the
free space and the floor, and the list's header shows the free space in amber.

`Del` removes the picked worktree after a yes - not the one lazyrunner runs, nor the main checkout; a locked one
says so and stays. It runs `git worktree remove`, which deletes the folder with what git ignores in it - build output
(`bin`, `obj`) and `node_modules` included - and keeps the branch. A worktree with changed or untracked files is
refused by git: the box shows git's reason and asks a second, separate yes before `--force`, which deletes those
changes too. A worktree that had a copy of the database leaves it on its server; once it's removed, another box asks
whether to drop the copy too - only `y` drops it, `Enter` keeps it.

#### Branches and pull requests

`Tab` in the worktree list goes to the repo's branches and back; the title names both tabs, the one showing bright,
and the content slides across. The local branches are listed, and the configured remote's branches that have no local
one, marked `remote`: the branch this checkout is on first, then the newest last commit first. A row shows the branch,
where it's checked out (`here`, or `⑂ fix-login` in that worktree's colour), a bar for how far it's ahead of and behind
the default branch (`origin/HEAD`, else `main`, else `master`) - amber cells left of the centre line for behind, green
right for ahead, ten a side at most, the counts beside it - its upstream's `↑2 ↓1` (`=` when level, `gone` when the
remote dropped it), its open pull request, and its last commit's age and subject. The branches are read in the
background as the list opens and on `r`, with `git for-each-ref`: git 2.41 or newer counts every branch in that one
call; an older git counts the 60 newest with `git rev-list`, one each.

Pull requests come from [`gh`](https://cli.github.com/), when it's on the PATH and signed in: `gh pr list`, once each
time the list opens, in the background, with a timeout - lazyrunner never reads or prints a token and calls GitHub no
other way. A branch's row then shows `#123` with a dot for its checks - green all passed, red one failed, amber pulsing
still running, dim none - a draft's dimmed and an approved one's `✓`. Without `gh`, or signed out, a line at the bottom
says so (`pull requests: gh not found`) and the rest works as before.

`Enter` switches this checkout to the picked branch - `git switch`, or `git switch --track origin/<branch>` for a remote
one - after a yes that says which running apps rebuild and restart (with `autoRestartOnBranchChange`) and which keep
running. It's refused on a branch another worktree has checked out - git allows it in one only - and a box offers to
switch lazyrunner to that worktree instead; on changes in this checkout (`commit or stash first`: lazyrunner never
stashes them for you); and, while an agent called here in the last 10 minutes, it asks first as above. Once it's
switched, everything a branch change does follows at once: the panel's branch (it flashes once), the migrations, the
apps restarted. `n` opens the new worktree's form on the branch (that branch, not a new one), `o` opens its pull
request, `y` copies its name, `/` filters. An agent reads the rows with `get_view` `branches` and acts with
`press_keys`, as on the worktrees.

#### Slots: ports and hosts per worktree

Two worktrees can run the same apps at once. The main checkout is slot 0: its apps run on their own ports at
`localhost`, as always. A linked worktree takes a slot as lazyrunner opens on it - the lowest free one whose moved ports
nothing listens on (lazyrunner tries to bind each on 127.0.0.1) - and keeps it until it's removed: `Del` in the list
frees it. Slot 1's host is `wt1.localhost` and its apps' ports move up by 100 (`portOffset` sets another step for a
worktree's folder); `worktreeSlots` (3 unless you set it) says how many there are. With every slot held, a worktree's
apps don't start and the log and the startup checklist name the worktrees that hold them. The slots are kept in the
settings file (`worktreeLeases`), and the registry of the lazyrunners open says each one's.

What moves each app, with nothing in its files changed:

- **.NET**: `--urls http://127.0.0.1:<port>`, each of the launch profile's addresses moved, http and https alike.
- **npm**: the dev server's own flags after npm's `--` - Angular `--port <port> --host 127.0.0.1`, Vite `--port
  <port> --strictPort --host 127.0.0.1`, Next `-p <port>` - or Create React App's `PORT`.
- **Command apps**: `{port}` is the moved port and `{host}` the slot's host.

An app lazyrunner can't move - its port is fixed in `Program.cs` (`UseUrls`, `Listen`), in its script (`--port 4200`
written in `package.json`), in a compose file, or a command app has no `{port}` - doesn't start in a slot: the
checklist says it "can't run twice" and where its port is fixed.

Every app gets `LAZYRUNNER_PORT_MAP` (`localhost:5000=wt1.localhost:5100,...`), and their calls to each other move in
four layers:

- **Config**: the other apps' `localhost:<port>` or `127.0.0.1:<port>` in a .NET app's `appsettings*.json` become
  variables - an API's on `127.0.0.1` (`Billing__Url=http://127.0.0.1:5200/`), so even a plain `HttpClient` reaches
  it, a frontend's on the slot's host, for the browser - and in an npm app's `.env*` files the same variables moved
  onto the slot's host (a page calling an API there stays on one site, so its cookies go along); the
  start sheet's own overrides still win. CORS lists are left as they are (below). An Angular `environment*.ts` is
  compiled in, so no variable reaches it: the checklist notes it, and the browser layer moves its calls.
- **.NET**: lazyrunner's hosting startup moves every `IHttpClientFactory` client's calls (typed and named clients, and
  `AddHttpClient` ones). A plain `new HttpClient()` isn't covered.
- **Node**: the dev server's own calls (its proxy, server-side rendering) through `http`, `https` and `fetch`.
- **Browser**: the pages the dev server serves move their `fetch`, `XMLHttpRequest`, `WebSocket` and `EventSource`
  calls to the other apps' ports.

Server-side calls go to `127.0.0.1` - .NET and Node don't resolve `*.localhost` - and browsers resolve it themselves.
A .NET app's CORS was written for the main checkout's origins: in a slot, its first middleware shows it a page's
`Origin` (and `Referer`) from `wt1.localhost:4300` as `localhost:4200`, and turns the origin it allows back into the
page's, so its policy holds as written.

Each slot is a host of its own, so its cookies are its own: signing in on one doesn't sign you in on another. A sign-in
through an identity provider (OIDC: `Authority` and `ClientId` in a .NET app's settings) comes back to
`http://wt1.localhost:<port>/signin-oidc` (or its `CallbackPath`), which the provider has to know; the checklist names
that address for each such app. Whether Entra ID accepts a `*.localhost` redirect isn't something lazyrunner can
check - use the app's local login, or sign in on the main checkout.

What follows the slot: the column titles (`wt1 :5100 +100`, in the worktree's colour; the port rolls to its moved one as
the slot is taken), the ports view, `w` (which opens `http://wt1.localhost:<port>`), the requests' links, the health
probes, tunnels, faults and the stack map. lazyrunner's own listeners (the trace collector, the fault server) take a
free port each, so two lazyrunners never share one. What doesn't: a queue or anything else outside the apps the
profile runs stays shared, and so does the database unless a worktree gets a copy (below).

#### Databases

A new worktree uses the database its connection strings name, as the main checkout does - so two worktrees usually
share one. Each lazyrunner puts the databases its apps use in the registry: the server and the database's name, the
server's spelling evened out (`.`, `(local)` and `127.0.0.1` are all `localhost`), never a user or a password. When
two lazyrunners open on the same project use one, the worktree list says so on both rows (`shares Shop with main`) and
draws a thin amber line down the side between them, and the startup checklist warns in each: `Shop with main -
migrations and test data here change main's database too`. When their migration files differ, the row adds `·
migrations differ` in amber and the warning says so. Applying or reverting migrations in a worktree that shares asks
first, naming the other one, and an agent's `apply_migrations` answers `shared_database` until it's called with
`confirm`.

A worktree can have a copy of its own, made only when you ask: `c` on its row in the list, "Copy the database for this
worktree" in the palette (`run_action` for an agent), or **Database: copy** in the new worktree's form. It's the
database screen's copy - `BACKUP … TO DISK` of the one in use, then `RESTORE … WITH MOVE` under a new name,
`<database>_<worktree folder>` (other characters become `-`, the whole cut to 100) - and runs in the background: the
log says how far it got, and the row shows the copy filling a bar, then a `⧉ copy` chip once it's made. A local
server's free space is checked first against the database's size plus `diskFloorGb`. Only SQL Server is copied: for
another kind of connection string the action says so. The main checkout never gets a copy.

The copy lives in the worktree's state (`database-copy.json`), not in `secrets.json`, which stays as the main checkout
has it. Its apps get it through environment variables - `ConnectionStrings__Shop=…` for each connection string that
named the copied database - after the slot's moved ports and before the start sheet's overrides, which still win. The
header, `get_status` (each app's `databases`: its name, `copy`, `shared_with`) and the migrations screen name the copy;
running APIs restart on it once it's made. "Use main's database again" in the palette goes back to the shared one and
keeps the copy ("Use this worktree's copy again" returns to it); `switch_database` takes the copy's name too.

`worktreeEnv` in the profile gives the apps variables in linked worktrees only, never in the main checkout - for every
app (`*`) or one app by its key, the app's own winning over `*`'s. `{slot}` is the worktree's slot, `{worktree}` its
folder's name. They come after the slot's ports and before the start sheet's overrides. It's how a second copy of the
stack stays out of the way, for example by turning its background jobs off:

```json
"worktreeEnv": {
  "*": { "Jobs__Enabled": "false" },
  "api": { "Cache__Prefix": "{worktree}" }
}
```

## Background jobs (`Alt+j`)

A .NET app that references a `Hangfire.*` package - in its own project or one it references - runs background jobs,
and `Alt+j` (or "Background jobs" in the palette) shows them. lazyrunner reads them from Hangfire's own tables, in the
`HangFire` schema of the first database among secrets.json's connection strings that has them: read-only, as Hangfire's
dashboard reads them, every 2 s while the box is open and every 30 s otherwise. It reads SQL Server storage only: an app
on another storage (Redis, PostgreSQL, Mongo, in-memory...) or on Quartz.NET is named, and its storage said to be not
supported yet. Nothing is read while no app uses Hangfire.

Three tabs, `Tab` from one to the next:

- **Recurring**: each recurring job's id, its schedule in words (`daily at 02:00`, `every 15 min`, `weekdays at
  07:30`) with its cron dimmed beside it - the cron alone when it's none of the common forms - a fuse burning down to
  its next run with the countdown, and how its last run went: its time when it succeeded, `failed`, or a spinner while
  it runs.
- **Jobs**: the jobs processing with how long they've run and on which server, the latest 200 failed with their
  exception and message, the next 100 scheduled with when they're enqueued, and how many wait in each queue.
- **Servers**: each Hangfire server with its workers, its queues and its heartbeat; one whose heartbeat is older than
  Hangfire's 5-minute timeout is dead, and red.

| Key | What it does |
|---|---|
| `j` `k` | Pick a row |
| `Enter` | A failed job's exception: its type, message and stack, the app's own frames bright and clickable, as the errors view shows them (`Esc` back) |
| `o` | The app's log at the job's run |
| `w` | The app's Hangfire dashboard at the job, in the browser |
| `t` | Trigger the recurring job now (asks first) |
| `r` | Requeue the failed job (asks first) |
| `Esc` `q` `Alt+j` | Close it |

lazyrunner never writes Hangfire's tables. A trigger or a requeue goes through the app's own dashboard, as its buttons
do: the app has to run and host one - `UseHangfireDashboard` or `MapHangfireDashboard` in its code, at the path the code
names or `/hangfire` - and without one, `t` and `r` say "this app hosts no Hangfire dashboard". lazyrunner reads a
dashboard page for its antiforgery token and cookie, then posts the job's id to `/recurring/trigger` or
`/jobs/failed/requeue` on `localhost`. A dashboard that wants a sign-in or a role lazyrunner can't give it (401, 403, or
a move to a sign-in page) is said so plainly, and the box says to do it in the dashboard: lazyrunner never signs in.

When jobs fail while you're elsewhere, the panel shows `jobs 2 failed`; a click opens the failed jobs. An agent reads
the same with `get_view` `jobs` and runs `jobs-trigger` or `jobs-requeue` through `run_action` with the job's `id` and
`"confirm": true`.

It moves, not with reduced motion: the fuse's tip glows; when a job fires its fuse snaps empty, a ripple runs across
its row and its spinner starts; a run that succeeds sweeps its row green and its tick pops; processing rows have
marching ants, paced to the spinner; a new failure drops into its row with a shake, the Jobs tab's count rolls like an
odometer and the panel's chip slides in; a trigger sends a pulse from its row to the app's column title, which flashes
as it arrives; a dead server's heartbeat flatlines, fading from green to red.

## Migrations (`M`)

`M` shows the DbContexts on the left and the selected one's migrations on the right as a rail, oldest at the top:
applied (`●`), pending (`○`), a `┼ Apr 2026` tick where each month starts (with how many months on, after a gap)
and each migration's day beside it, the older ones folded once they don't fit - and the database as a bead on the
rail, **database is here**, as the database the app uses has them. `dotnet ef` (`dotnet tool install --global dotnet-ef`) runs with the app's project as the startup project,
its Development settings - so the database you picked with `d` - and its last build (`b` rebuilds it); in the
background, waiting while an app builds. Contexts are checked three at once (`+` and `-` change it, 1 to 8, saved as
`migrationParallelism`); a check that fails beside others is checked again on its own, and a migration that's applied
or reverted always runs alone.

```json
{ "key": "api", "type": "dotnet", "project": "src/Api/Api.csproj", "launchProfile": "Api",
  "migrations": { "project": "src/Data/Data.csproj", "contexts": ["ShopDbContext"] } }
```

lazyrunner finds them by itself: the EF Core model snapshots (`*ModelSnapshot.cs`) in each .NET app's project and the
projects it builds, and the DbContext each is of - a project once, for the first app that builds it, which is the
startup project. `"migrations"` in an app's profile says where instead (above): `project` is the one with the
migrations (the app's own when left out), and without `contexts` its model snapshots name them, else
`dotnet ef dbcontext list` finds them.

Checking a context against the database takes `dotnet ef` a few seconds, so `M` doesn't by itself: `r` checks the
selected context, `R` finds the contexts again (a branch may add some) and checks them all. With
`checkMigrationsOnOpen` (`, o`) `M` checks them all each time it opens, and switching the database or the branch
checks them again. Each check is kept, per database, for the next run: a context shows its last check on the database
you picked - when, with the day once it isn't today - or "not checked" when it has none there. `l` chooses a migration, `m` moves the context to it - forward
applies up to it, back reverts the newer ones through their `Down()` - and `u` applies what's pending (`U`: in every
context); each asks first, naming the database. `/` filters the contexts (by name or app) and `y` copies the selected
one's row.

Choosing a target lights the stretch of rail between the database and it: green with dashes flowing down to apply
(`applies 3`), amber flowing up to revert (`reverts 2 - may lose data`), with `⚠` on a migration whose `Down()`
likely drops what it added (its name starts with Add or Create) - the confirmation names those too. While `dotnet ef`
works the bead travels the rail as it reports each migration done - a hop at a time, faster when several finish at
once - and breathes while it works; each node it reaches fills (or empties, going back) with a glint, the list shows
`▰▰▱▱ 2/4`, a shimmer runs along the stretch once it's done, and where one fails the bead pulses red and the node
says why, the rest of the way to the target left cracked (`⠅`). A history the database couldn't be read for is drawn
dashed, with `◌` nodes and no bead. With reduced motion the bead steps and nothing flows. Outside `M`, the status
bar shows `○ 3` beside the database while migrations are pending on it.

Under the contexts, **what it does**: the picked migration's steps (the next pending one's when none is picked), read
from its file - `CreateTable Invoices`, `AddColumn Orders.Currency`, `CreateIndex` - a drop or a delete in red with a
warning, so you see what applying it will change.

### Alembic and Django

A Python app's migrations are in the same view, beside the DbContexts, as a context called `alembic` or `django`: the
same list, rail, steps and keys, and the same question before anything is moved. The python preset finds them by the
app's folder - an `alembic.ini`, or a `manage.py` of Django's. `"migrations"` in the profile names another command, and
`"migrations": false` leaves them out:

```json
{ "key": "pricing", "type": "python", "cwd": "services/pricing",
  "migrations": { "tool": "alembic", "command": "alembic -c db/alembic.ini" } }
```

- **The database is the app's own**: the one its `env.py` or its settings name, with the app's `env` from the profile.
  `d` doesn't pick it, a pull's copy and `migrateAfterPull` leave it alone, and the question says "Pricing's database".
- **Checking runs the project's own code** (`env.py`, the settings and the models), so nothing runs until you check:
  `r`, `R` or `checkMigrationsOnOpen`, as with `dotnet ef`. It asks `alembic history` and `alembic current`, or
  `manage.py showmigrations --plan`, which write nothing to the database.
- **A move looks first.** lazyrunner lists again right before it, and when the database isn't where it was when you
  said yes, nothing is run: look at it again. After it, also after one that failed, it lists once more; when that can't
  be done, the context says so and shows no list, rather than the one of before.
- Django's apps each have their own line of migrations, so `m` takes only what the chosen one needs (going back: what
  needs it), and the question names those. Alembic's `u` goes to every head (`upgrade heads`).
- What looks like a password in the tool's output is shown as `***`, in the log, on the screen and to an agent. An
  agent's `apply_migrations` needs `confirm: true` for every move of these, forward too: lazyrunner can't tell which
  database the app's settings name.
- Refused with the reason: an Alembic before 1.4.3 (its `current` could write), `revision_environment` (its `history`
  could), and an Alembic set up for several databases at once.

diesel, golang-migrate and Liquibase aren't here: each creates its own table in the database just to list. Flyway
isn't either, so a Java app has no migrations in `M` yet.

## Open in your editor (`O`)

`O` opens what's in front of you in your editor (`"editor"`) at its line - from the columns and from every view that
shows a place in code:

| Where | What `O` opens |
|-------|----------------|
| A column | The focused app's last error (a failed build's errors) at its own frame |
| `T` tests | The picked test's failure at its own frame, or a passing .NET test's file at its method (found by its class's name); on a suite, its first failed test - without one, the files whose coverage changed most, at their first line not covered (with `coverage` on) |
| `E` Problems | The picked problem's own frame, in the occurrence shown |
| `H` requests | The selected request's exception at its own frame, from its log lines; on the endpoints tab, the endpoint's controller |
| `K Tab Tab` Health | The picked endpoint's controller, or a picked app's slowest endpoint's |
| `K Tab` code map | The picked project or file - at its first build error when its build failed |
| `Alt+x` crashes | The app's last error at its own frame |
| The flame chart | The picked frame's source, as `o` does |

An endpoint's controller is found from its route, best effort: the .NET controller named for its first word
(`/api/orders/{id}` opens `OrdersController.cs`, `/api/workflow-engine` `WorkflowEngineController.cs`), at the first
line that names its last word. When a stack has more than one place of the app's own, `O` asks which: a box lists
them, the app's own bright and the libraries' dim, the first own one picked - `Enter` (or `O` again) opens it, `Esc`
doesn't. `Ctrl+Enter` does what `O` does where the terminal tells it from `Enter` (Windows Terminal does). An agent
has `open_in_editor`, after a yes.

## Audit (`A`)

`A` shows each app's packages that need a look, in three titled panes. **Apps**: each with its worst finding (`2 high`,
a filled capsule for a critical one, `↑ 3 outdated`, `up to date`). **Packages**: the selected app's - the vulnerable
first, the worst first, then the outdated, a new major version first - with their current and latest versions, their
severity in capitals (`CRITICAL` filled red, `HIGH`, `MODERATE`, `LOW`) or `↑ outdated only`, what a transitive one
comes in through (`lodash via RestSharp`) and whether the app references it itself; what the last scan fixed stays as a
`resolved ✓` row, and what it hadn't seen before is marked `new`. **Details**: the picked package's advisory - its
id, how the app gets it, its text and the versions it affects (npm says them; NuGet gives only the id), the version that
fixes it and its link (`Enter` opens it) - the others it has, and **what `i` will run**: `dotnet add Orders.csproj
package Newtonsoft.Json --version 13.0.4`, `npm install lodash@4.18.1` or `npm audit fix`, in the app's folder, with a
warning when that's a new major version. The details sit beside the table on a wide terminal, under it on a narrower
one.

`r` scans the selected app, `R` every app: `dotnet list package --vulnerable --include-transitive` and `--outdated`
for a .NET app (it needs a restore - a build does it), `npm audit` and `npm outdated` for an npm one (it needs a
`package-lock.json`). They ask the package feeds, so nothing is scanned until you ask: in the background, two apps at
once, the header saying which. They run below normal priority and MSBuild's workers don't outlive them, so a scan
never weighs on the apps or lazyrunner - each `dotnet list package` keeps an MSBuild worker per core busy, so a .NET
app's two run one after the other (an npm app's side by side). `+` and `-` change how many apps (1 to 8, saved as
`auditParallelism`) - fewer when a feed refuses a burst of requests. A scan that fails beside others is scanned again on
its own once the rest are done; only then does it count. Each scan is kept in the state folder (`audit.json`), so `A`
opens on the last one and says how old it is; a scan that fails keeps the one before, and its time, and says why.

**Python, Go, Rust and Java apps** are scanned by their own tools, in the app's folder with its `.venv` first on PATH:

| | Vulnerable | Outdated | `i` installs with |
|---|---|---|---|
| Python | `pip-audit` | `pip list --outdated` | `python -m pip install -U pkg==fixed` |
| Python with uv | `uv audit` (a uv that has it) | `uv pip list --outdated` | `uv lock --upgrade-package pkg==fixed`, then `uv sync` |
| Go | `govulncheck` | `go list -m -u all` | `go get module@fixed`, then `go mod tidy` |
| Rust | `cargo audit` | `cargo outdated` | `cargo update -p crate@now --precise fixed` |
| Java with Maven | `osv-scanner` | `dependency:tree`, `versions:display-dependency-updates` | nothing: the details say what to change |
| Java with Gradle | `osv-scanner` | lazyrunner's own task for Gradle | nothing: the details say what to change |

You install these tools yourself (`pip install pip-audit`, `go install golang.org/x/vuln/cmd/govulncheck@latest`, `cargo
install cargo-audit cargo-outdated`, `winget install Google.OSVScanner`). One that's missing, or that fails, is said
over the packages - `✗ couldn't scan: govulncheck isn't installed - to get it: …` - and the app never counts as one
without vulnerabilities; what's outdated still lists, and what the scan before found stays. The startup checklist names
the missing ones and the apps that wait for them. A yellow `!` line says what a scan left out.

A severity is only what the tool says. pip-audit, uv and govulncheck give none, and a Rust advisory not always: those
are `UNKNOWN`, sorted under high and over moderate. They count as findings - in the header (`3 unknown severity`), the
`A` chip (`3 new findings · 3 of unknown severity`), and `Alt+m`'s `m` and `a` - in yellow, never as high or critical. In
a Go app what your code calls comes first: the last column says `called` or `not called`, the details name the
functions and where they're called from, and the checklist warns only of the called ones. An unmaintained or yanked
crate is `INFO`.

A Python or Rust app's fix changes its `.venv` or its lock file, not what you wrote (Go's changes `go.mod`): a `requirements.txt` that pins the old version
still does, and a crate whose `Cargo.toml` doesn't allow the new version has nothing to install - its details say so.
Another tool, or an app of type `command`, goes in the profile's `"audit"` ([its guide](projects/README.md)). An app
without one isn't in the view, and is named under the apps.

**A Java app** is listed by its own build, `mvnw` or `gradlew` first: every package it runs with, also those another one
brings in, and the newest release of those it asks for itself (Maven's `versions` plugin before 2.25 names pre-releases
too). Then `osv-scanner` looks them all up - free, without an account or a key; it sends the packages' names and versions
to osv.dev, your own among them. Nothing in the app's files changes: Gradle gets lazyrunner's script beside the build's
own (`--init-script`), Maven downloads its two plugins as it does any other. No command changes a `pom.xml` or a build
file safely either, so `i` installs nothing: the details say what to set to which version. When a package can't be worked
out, or osv-scanner didn't get to all of them, the app says `couldn't scan` and why, with what was found. What only the
tests, the compiler or the build itself use isn't looked at. In a build of several modules a scan is of the app's own
folder and the modules under it. A build with a `gradle/verification-metadata.xml` keeps its checks: only the lookup of
newer versions, which downloads no code, goes without.

**The rest of the solution** comes after the apps, when the repo has a solution file (`.sln` or `.slnx`, up to three
folders down): its projects that no app builds - a service the profile doesn't run, a tool, a library only another
solution uses. A CI pipeline restores them all and fails on their vulnerable packages too, so `R` scans them with the
apps (`r` on its own): `dotnet list package` over each solution, without the projects the apps build, its vulnerable
packages only, each saying the projects it's in (`direct in Tracking.csproj, Tracking.Domain.csproj`). Its fix runs from
the repo, a `dotnet add <project> package` in each of them. A project that was never restored isn't listed by `dotnet
list` - `dotnet restore` the solution first.

`l` (or `Enter`) goes into the packages and `h` back to the apps; `/` filters the packages by name, `v` shows only the
vulnerable ones, `e` puts each vulnerable package's advisory on a line under it (`└ title · fixed in 13.0.4 · +2 more`); `y` (or `u`) copies the picked package's fix, `Enter` (or `o`) opens its advisory, and `i` installs
the fix after a yes (`y` or `Enter`; `n` or `Esc` doesn't) - the app stops first if it runs and starts again after,
then it's scanned again. `Alt+m` installs many fixes together, after asking which: `c` the critical ones, `h` high and
up, `m` moderate and up, `a` all of them (`n` none) - the question says how many each takes and how many are a new
major. The app stops once, an npm app's fixes go in one `npm install`, a .NET app's one `dotnet add package` after
another, each package once. `Esc` goes back out of the packages, then drops the filter, then closes (`q` and `A` too).
A name too long for its column ends in `…`; a finding the last scan added has its `new` chip after its
severity, where it hides nothing.

Each vulnerable row has an edge in its severity's colour and its severity framed (`▕HIGH▏`); an outdated-only row is
dimmed, the red meaning advisories. `/` lights the part of each name it matches. While `R` scans, the header counts the
apps off (`2 of 5 done` and a bar), and when it's done the log says it in one line: `▸ Audit finished in 3.8s · 12 packages
· 3 high · 1 critical`. The header's last scan is green today, amber after a week and red after a month (`R rescans`).
A fix being installed spins in its own row, and one that failed pulses the row red; `y` lights the command it copied.

The startup checklist's Vulnerabilities row says when an app's last scan found something high or critical (or of unknown
severity, unless a Go app doesn't call it), and which apps couldn't be scanned, from the
kept scans - it never scans itself - with `f` opening `A`; the main screen leaves it to them. It
moves (not with reduced motion): its rows come in one after another as it opens, the table dims while its app is
scanned, the rows that changed light up as the scan lands, what it fixed flashes green, and a new high or critical
finding pulses once; with reduced motion a changed row keeps an accent edge instead. The header ends with the whole
stack at a glance: a severity bar (critical, high, unknown, moderate, low) and the outdated packages by major, minor and patch.

## Ports (`P`)

`P` shows every port the apps want (their launch profiles' URLs, the npm dev servers' ports) and who really holds
each, read from the system. The header counts the conflicts, and an occupancy strip gives every port at a glance - a
cell each, in the table's order: green free, blue its own app, red something else, hatched reserved. Then the table,
the conflicts first:

| Column | |
|--------|---|
| **port**, **app** | `47202  Billing` |
| **holder** | the process, its PID and command line: `node.exe (PID 4120) · node vite --port 5173` (the picked row's scrolls when it's long) |
| **state** | `●` free · `◐` its app, running here · `×` held by other · `∅` reserved by Windows - no app can listen there |
| **for** | how long it's been so |
| **the last minute** | who held it, a cell every two seconds - whose process keeps grabbing it (on a wide terminal) |
| **action** | what to do: `! stop it · since 09:39:58`, `Enter its column · w opens`, `its next start lands here` |

The keys sit under the header, as in the other views, and a status line under the strip says what's wrong:
`▲ 47202 conflict since 09:39:58 · node.exe holds Billing's port - ! stops it`. The ranges Windows reserved are listed
under the table, the apps' ports in them marked.

`!` stops what holds the picked port (after a yes; never the app itself): its row dims and spins until the port is
free. When what holds it is the app itself, running outside lazyrunner from this repo, the row says
`a adopt it · ! stop it` and `a` adopts it (below). `Enter` goes to its app's column, `w` opens the port in the browser, `r` reads the ports again, `/` filters the
rows (the port, the app, what holds it) and `y` copies the picked row - on a reserved port, what frees the reserved
ranges (`net stop winnat; net start winnat`, in an elevated terminal). `Esc`, `q` or `P` closes it. The ports come from the snapshots lazyrunner takes anyway, once a second; nothing else is sampled. With no
port in the way, `!` anywhere opens it too.

While it's closed, a stopped app's port that something else has held for a few seconds puts a chip in the panel's
header - `! 5001 taken`, lighting up once as it appears - so the clash is known before the next start; a click opens
`P` there. It moves (not with reduced motion): the strip fills left to right and the rows come in one after another as
it opens; a port that changes flashes its state and its cells; a new conflict slides in with a red edge that pulses
twice, and pulses while `!` asks about it; a freed port wipes out what held it while `● freed` draws in, then flashes
green.

### Apps running outside lazyrunner

Debugging one API in Visual Studio while lazyrunner runs the rest: when an app's port is held by a process that runs
from this repo (its program or its working folder is in it), the start doesn't stop at a kill. The panel says
`Orders is running outside lazyrunner (Visual Studio, PID 4120) · a adopts · ! kills` - `a` first - and names what
started it: Visual Studio, VS Code, Rider, a terminal, or the process itself. `a` adopts it and starts the rest of what
was starting; in the port map, `a` on its row does the same at any time.

An adopted app's column has a dashed border (`┄ ┆`) and an `ext` chip. Its probe, CPU, memory and health work as for
an app lazyrunner started; its console doesn't - nobody can read the output of a process they didn't start - so its
column shows the probe's response time, CPU and memory as charts instead, or tails the file its profile names
(`"logFile"`, from the repo root: `~ orders.log` in its title), whose lines are read as its own. `s` lets it go:
lazyrunner forgets it and it runs on; `!` stays the kill. When it exits, the chip turns `gone` and the border dims; `u`
starts it in lazyrunner, and the dashes fill in to a solid border. It moves (not with reduced motion): the dashes wipe
in as it's adopted and the chip flashes once.

## Stack (`K`)

`K` maps which app calls which. The apps are boxes - each with its state and port - in columns by who calls whom: a
caller left of what it calls, level with it so the line runs straight, the apps with no edge last. The database (the
one `d` picked) comes after the apps that use it - a project they build references EF Core or a SQL client, a Python,
Go, Rust or Java app's dependency file names a database package, they have migrations, or they ran database
commands - with their commands a minute on its edge, dashed until
the first one.

The edges come from what really happens: lazyrunner turns on HttpClient's log for the .NET apps it starts
(`--Logging:LogLevel:System.Net.Http.HttpClient=Information`), and each call's url names a port, so the app that
listens there. No setup, and it shows calls nobody wrote down. The npm apps get the same: lazyrunner starts them
with a small Node hook (`NODE_OPTIONS=--require <state folder>/call-hook.cjs`, added to any `NODE_OPTIONS` of
theirs) that listens on Node's own diagnostics channels and writes a line for each call to a port on this machine -
a dev server's proxy to an API - with its status and time; lazyrunner reads it and keeps it out of the column. Until
an npm app's calls are seen, its own config links it: a proxy file (`proxy.conf.json`), a bundler's config, an
`environment*.ts` or a `.env` that names another app's port (`localhost:5000`), read as `K` opens; with no call seen
at all, its edge's figures are what the called app served, marked `~`. The profile's `dependsOn` declares the rest:
`"dependsOn": ["orders"]`. A declared edge is dashed until it carries anything.

**Python, Go, Rust and Java apps** (#94): their calls are read from their HTTP client's own log lines, by the patterns
in the language's preset (`"calls"`); the lines stay in the column, and none counts as a request the app served. Many
clients log nothing until they're told to. While none of an app's calls was seen, its start sheet (`x`, `e`) says what
turns each client's log on - lazyrunner never sets it for you - and its edges show what the called app served (`~`):

| | calls read | what turns the log on | time |
|---|---|---|---|
| Python | httpx | `logging.basicConfig(level=logging.INFO)` | - |
| | requests, urllib3 | the same at `DEBUG` | - |
| Go | `slog` or zap lines with `method`, `url` (or `uri`) and `status` or `err` | `net/http` logs nothing: write one for each call | `latency`, `duration`, `elapsed` or `took` |
| | resty | `client.SetDebug(true)` | - |
| Rust | `tracing` lines with `method`, `url` and `status` or `error` | reqwest logs no call itself: write one for each | as Go's |
| | reqwest-tracing's spans, as they close | its middleware, and `FmtSpan::CLOSE` in the subscriber | - |
| | ureq 3 | `RUST_LOG=ureq=debug` | - |
| Java | Spring's `RestTemplate` | `LOGGING_LEVEL_ORG_SPRINGFRAMEWORK_WEB_CLIENT=DEBUG` | - |
| | Spring's `WebClient` | `LOGGING_LEVEL_ORG_SPRINGFRAMEWORK_WEB_REACTIVE_FUNCTION_CLIENT=DEBUG` | - |
| | `java.net.http`, and Spring's `RestClient` over it | `JAVA_TOOL_OPTIONS=-Djdk.httpclient.HttpClient.log=requests` | - |
| | OkHttp | an `HttpLoggingInterceptor` at `BASIC` | yes |
| | Feign | `Logger.Level.BASIC`, and `DEBUG` for the client's interface | yes |
| | Quarkus' REST client | `QUARKUS_REST_CLIENT_LOGGING_SCOPE=request-response` | - |

An edge has a p95 only from calls whose lines say how long they took: lazyrunner doesn't time the others itself. A
client that writes a line as a call starts and another as it ends has them matched by its thread or the client's own id;
one that says neither, by the newest call still open. A call without an end for 30 s had no answer. httpx and urllib3 log
only answers, so a call that got none isn't seen; a client that logs only its failed calls shows only those, and two
logs on for one call count it twice. An app's own client, or another format, has a pattern of its own:

```json
{ "key": "pricing", "type": "python", "cwd": "pricing", "port": 8000,
  "calls": { "log": ["^-> (?P<method>[A-Z]+) (?P<url>\\S+) (?P<status>\\d{3}) in (?P<ms>\\S+)$"] },
  "database": { "drivers": ["shopdb"], "log": ["^SQL .* took (?P<ms>\\S+)$"] } }
```

**Their database** is known from their dependency files, read as `K` opens: `pyproject.toml` and `requirements.txt`
(and those it includes), `go.mod`, `Cargo.toml`, `pom.xml`, and `build.gradle` or `build.gradle.kts` with Gradle's
version catalog (`gradle/libs.versions.toml`). The preset lists the packages that say so - psycopg, asyncpg or
SQLAlchemy; pgx, `lib/pq` or gorm; sqlx, diesel or tokio-postgres; a JDBC or R2DBC driver, Spring Data, Hibernate, jOOQ
or Quarkus' extensions - and Django counts once its settings name a database server. What only the tests need doesn't
count, and neither does a parent pom, another module or a workspace's other members. The line is dashed, without a rate,
until the app's own SQL log shows a command: SQLAlchemy's `echo=True`, Django's `django.db.backends`, gorm's and pgx's
tracers, `RUST_LOG=sqlx=debug`, Spring Boot's `LOGGING_LEVEL_SQL=DEBUG` and the others the start sheet names. Then it has
its commands a minute, and their time when each line says it (Django, sqlx, pgx through `slog`). `"calls": false` and
`"database": false` turn a preset's off.

Each edge is coloured by its last minute - cyan with calls, red with a failure (a 5xx, or no answer in 30 s), grey
once seen - with its calls on it (`3/min`, `12/s`). An edge to the next column runs between the boxes, each edge of a
box on a row of its own, in the order of where its other end is; one blocked by a box goes around it, never behind
it - through the nearest gap between the boxes it passes, so it stays close to its ends, and only under them all when
there's none nearer. Each box says as much as fits - the more room (fewer apps, a bigger terminal), the more, and with many apps just
the name and state, so nothing overlaps:

| Detail | .NET app, or one whose requests are logged | npm app | Database |
|---|---|---|---|
| always | name, state (building `12/41`, waiting to build, up...), port | the same | its name |
| 1 | how long it has run, CPU and memory, requests a minute with their p95 and 5xx | the same, with the calls its proxy made a minute (the Node hook) | commands a minute and their time |
| 2 | the errors and warnings it printed | the same | the slowest command, the requests that look like an N+1 |
| 3 | its slowest endpoint, its last build (`built 4m ago in 22s`) | the `npm run` script and variant it runs | |
| when there's any | what waits on it in the other screens, with their keys: migrations to apply `(M)`, failing tests `(T)`, its worst vulnerability from moderate up `(A)`, and 5xx in the last minute `(H)` where the box doesn't say its minute already | the same | |

A line too long for a box (an endpoint) scrolls through. Under the map, every edge's figures over the last minute: calls, p95 and
failures, the picked app's bright. `h` `j` `k` `l` choose an app, `Enter` (or a double click) goes to its column,
`H` `M` `A` `I` `T` `P` open its requests, migrations, audit, lint, tests or port, `Esc` closes. On a box that is only
Seq, `Enter` opens Seq's page once it answers, as the line under the map says. It moves (not with reduced motion): the edges draw in as it opens, a dot travels along each edge that carries
anything - faster the more it carries; white, yellow on a failing edge, cyan to the database - and an edge's new
failure pulses it twice. The MCP's `get_stack` gives an agent the same
map, with the newest failed calls (url, status, or no answer).

### Code map (`K` then `Tab`)

The stack view's Code tab maps what depends on what in the code itself - both sides of the stack, read in the
background as it opens (and again a moment after a save while it's open), with patterns, no compiler. Each file is
read again only when it changed: what was read is kept in the state folder, so the map comes back quickly next time.

- **Apps:** it opens on the profile's apps, one linked to another when its code uses the other's projects, and two
  that share projects dashed with how many (`35 shared`); each says its files and projects. `Enter` shows an app's
  projects alone - its own and all they depend on - and `a` all of them.
- **.NET:** every `.csproj` under the root (and those the apps reference), linked by their `<ProjectReference>`s; each
  says what it is (app, library, tests - a library with its tests inside, that others reference, stays a library),
  its target framework, files and packages.
- **TypeScript:** in each npm app's folder its projects - an Nx workspace's (each folder with a `project.json`, with its
  tags), or the app itself - linked by their imports, through the `tsconfig` `paths` aliases or a relative path into
  another project; a dynamic `import()` (a lazy route) is dashed. Each says its files and its NgModules and components.
  In an Nx workspace, `nx graph` is asked too (after the map shows, in the background): the dependencies only Nx
  knows of - `implicitDependencies`, a plugin's - join the map dashed in blue.
- **Python**, once an app is written in it (so for the languages below): each folder with a `pyproject.toml` that names
  a project; in an app's folder without one, each package (`__init__.py`) and the rest of its files together. Linked by
  their imports, relative ones too, of a module that's there.
- **Go:** each module (`go.mod`), a `go.work`'s too, linked by the packages of the others they import.
- **Rust:** the crates of the workspace an app is in, and those they name by a `path`, linked by those paths.
- **Java and Kotlin:** each Maven or Gradle module with sources, linked by the dependencies they have on each other
  (Gradle's `project(":orders")` and `projects.orders`) and by imports of a package only one of them has.

In these four, an import in a comment, a docstring or a string is none, and one that can't be told - two projects have
a package of that name, a module nobody has - is left out, not guessed. What only a project's tests use is no link.
Installed packages and virtualenvs, `vendor`, what a build writes, another checkout inside the folder and anything
outside the repo aren't read. Two programs run from one crate or module are two apps that share it.

`Enter` goes inside a project - a .NET project's namespaces linked by their `using`s, a TypeScript project's source
folders linked by their imports, a Python project's or a Rust crate's modules (a folder's files are one, but for those
right in its top one), a Go or Java module's packages - and inside a folder, to its NgModules and components, linked by their
`imports: [...]`; what a level uses from elsewhere is dashed and dim, with where it is (`in @focus/components`).
`Backspace` goes back out. A cycle is red, its boxes too; `c` steps through them. A link a rule doesn't allow is yellow,
with a `✗` on it, and the header counts them: the profile's `layers`
(`"layers": { "*.Api": { "mustNotReference": ["Orders.Data"] } }` - a project's name, `*` for anything, and what it
must not reference) and an Nx workspace's module boundaries (`.eslintrc.json`'s `depConstraints`, by the projects'
tags).

**Finding your way in a big map:**

- **`/` searches** every level - apps, projects, namespaces, packages, folders, modules, components - and the source files, by
  name (the name itself first, then one it starts, then one it holds); `↑` `↓` choose, and `Enter` goes to it and
  shows **its graph**: it, all it depends on and all that depends on it, nothing else (a file's is its namespace's, or
  the module or component declared in it; a module's goes through the modules that import it in any folder or
  project). `g` shows the picked box's graph the same way; `g`, `Esc` or `Backspace` leave it.
- **Implied edges are hidden:** when A uses B and B uses C, A's own line to C says nothing new, so it's left out (the
  line under the keys says how many); `r` shows them all.
- **`f` focus** keeps only the picked box and its neighbours, with their lines to it alone (`+` `-` how far) - on by
  itself on a level of more than 24 boxes.
- **`z` zooms out:** compact boxes (their names alone, long ones cut in the middle: `SettingsModu…Controllers`), then
  an overview - just the names, with only the picked box's lines - and `Z` back in.
- `t` hides the test projects. Lines from different boxes that cross hop each other (one runs on through), so a
  crossing doesn't look like a junction, and the picked box's lines are drawn on top. A map bigger than the room has a
  minimap in its corner, the part in view brighter.

`o` opens a box's file, `y` copies its path, `Tab` goes on to the Health tab, and on the Map `c` opens the Code tab on the
picked app's projects. Under the map, the picked box: what it depends on and what uses it (directly, and in all) and by
name, what a change to it affects - how many projects and test projects - its tags, the rules it breaks and what only
Nx links it to. Like the Map, the boxes say as much as fits. With motion on, a level zooms in (its boxes growing) or
out (shrinking), its edges draw in outwards from the picked box a step at a time, and focus dims what it's about to
hide before it goes. `using`s are matched to projects by their namespaces, not by a compiler. A box starts with its
language's icon with Nerd Font icons on, else `py`, `go`, `rs` or `jv` for these four.

**The build map** (`b` on the Code tab, `Alt+b` from anywhere, `Enter` on a build in the durations `D`): a .NET app's
build over its projects - the running build, else its last (a Rust or Java app's too, below). Each project the build compiles says how it's doing:
queued, building (spinning), `✓` with its own time - from when the last project it references was done - `✗` failed,
or not built when the build stopped first; projects the build doesn't have are dimmed. The **critical path** - the
chain of references that decided how long the build took - is in the accent colour, and the row under the keys says
`Orders built in 52s · critical path 38s of 52s` (or how far a running build is). A building project's box fills from
its left against its usual build time; past it the box is amber and says `overtime`, and one that's never been built
here before doesn't fill. Under the map the picked project says its time in this build against its usual, while it
builds too (`building · 4.2s · usual 9.1s`), and whether it's on the critical path. Where it comes from: the
`<ProjectReference>`s, and MSBuild's own `Project -> output.dll` lines, stamped as they arrive - no new tooling. Each
project's own time goes into the durations (`D`, **Projects built**), so they say which project got slower; an app's
last build is kept, so `D` opens it in the next session too. `b` again hides it.

A **Rust** app's build shows its workspace's crates, and a **Java** app's the modules of its Maven or Gradle build:

- **Cargo** says when it starts on a crate and when each part of one is done, so a crate's time is its own: from its
  start to its last part (a crate with a program is done with the program), which may overlap those it depends on. A
  crate cargo had nothing to do for is `✓ up to date`. The critical path is there as for .NET, over the crates that
  were compiled, its time from the first one's start - crates from elsewhere aren't on the map.
- **Gradle** (8 or newer) says when each task of a module ran, so a module's time is what its own tasks took. That comes
  once a task is done: a module compiling now still says queued until its first one is, and not built when the
  build ends before that.
- **Maven** says which module it's at, one after another: a module's time is from its turn to the next one's. A build of
  several modules at a time (`-T`) doesn't say when each is done, so it has no map.

A project under way when the build failed or was stopped says `■ not finished`. Java's modules have no critical path:
they may have waited for their turn, not for each other. For this lazyrunner adds to its own preset's build what has
the tool say it - `--message-format=json-render-diagnostics` for cargo, an init script from its state folder for Gradle,
two loggers for Maven - and leaves those lines out; what the build does and its errors and warnings stay as they are. A
`build` of your own runs as you wrote it, and has a map only when it says enough by itself: a cargo command with
`--message-format=json…`, or a Maven one without `-q`. A build that says too little, or something that can't be read,
has no map rather than one that looks finished. Go doesn't say when a package is done, so its builds keep their bar,
and Python has no build.

**Following the build** (`w`): the picked box stays on a project compiling now - the map scrolls with it - and once
it's done moves on to the next one compiling (the one that could start first), until the build is over, when it goes
back to the box picked before. A running build opens followed; moving about by hand, or `w` again, stops it. `B`
shows the build's projects alone - built, building and still to build, with their links - without the projects and
parts it doesn't build; `B` again shows everything.

**Faults on the calls** (`f` on a Map box): how does the frontend take a slow API, or Orders a 500 from Billing? Pick
the calling app's box and `f`: a fault on its calls to another app (or a host you type) - a **delay** (ms), a **fail**
(the status it answers with), a **drop** (the connection resets) or a **mock** (a status and a body from a file in the
repo, for a service that isn't running) - for a share of the calls (`← →` in steps of 10%), on routes starting with a
path if you give one - or a **preset**: a slow network (each call waits 1-3 s), flaky (1 in 5 fails with 503), offline
(every call dropped) or chaos (for 30 s, half wait up to 2 s and 3 in 10 fail with 500). `↑ ↓` move between the fields, `← →` change one, typing fills one in, `Enter` sets it, `Del`
takes that target's away and `Esc` goes back to the map, where the edge is dashed in amber and says its fault
(`↯ 500 · 30% /api`), a `↯` running along it - red once its faults answered 10 calls - and an edge of its own when no
call was seen yet. `F` on the map takes every fault away. Faults are for this session only unless `Ctrl+S` in the box
keeps them (set again when lazyrunner opens), and the app's code doesn't change: an npm app's calls (http, https and `fetch`) go through
lazyrunner's call hook, which reads them as they change; a .NET app's go through a startup hook
(`DOTNET_STARTUP_HOOKS`) lazyrunner builds with `dotnet` for the app's target framework the first time (kept in its
state folder), so a running .NET app starts again once to load it. A frontend's calls mostly come from the browser,
not its dev server, so no hook in the dev server sees them: a fault on them is applied where they arrive instead - in
the .NET app they go to, which the same hook gives a first middleware (an ASP.NET Core hosting startup) for the calls
whose `Origin` or `Referer` is the frontend's port; its failed and mocked answers carry the CORS headers the browser
needs to show them. The box says which it is. A failed or mocked call is answered by lazyrunner's fault server on
localhost, which counts them (`3 answered`).

**The Health tab** (`K`, then `Tab` from the Code tab): is the stack well? Its header says it in a line - `● 3
healthy · △ 1 warning · ✗ 0 failing`, and the stack's last minute: `p95 42 ms · 12.4 req/s · 0.3% 5xx` - and under it
the stack's share of the machine: its memory and its CPU, a bar each with a segment per app in its colour and the rest
free (`2.9 GB of 16 GB · 13 GB free`, `12% of the machine · 88% headroom`). Then a card per app, in the profile's order,
as many side by side as fit and sharing the whole width:
its probe (`● up 12 ms`, not responding, starting, stopped), its CPU and memory, its p95 latency, 5xx rate and requests
a second over the last minute (the apps whose requests are logged) - each against its target, `△` near it and
`▲` over it - and a chart of its last minute, a filled braille area with the target dotted across and what's over it
red; behind the memory chart a dim line is the app's last run at the same age (`╌ last run`), so a leak or a heavier
start shows against it; `v` switches what the cards chart (CPU, memory, p95, 5xx, requests a second, then a .NET
app's time in GC, heap,
thread pool queue and exceptions a second), the same on every card, so their spikes line up, drawing in from the left. A card's border says how it is: red failing, amber warning. Beside the cards (under them when it's
narrow), the picked app's panel: its targets against its readings (`✓` `△` `✗`; a
thread pool's queue only while the pool starves), its slowest endpoints of the last five
minutes with their errors, its alerts, and its last profile (`p` profiles it, #83). At the bottom, the log of recent
alerts and recoveries with their times. The pointer on a chart says that moment's reading (`memory 1.8 GB of 2048 MB
· 24 s ago`), and beside a last run what that one had then (`· last run 1.9 GB`).
`,` edits the picked app's targets in its panel - `j` `k` choose one, type a number, `Enter` saves it -
kept on this machine (`"healthTargets"` in lazyrunner's config, over the profile's). `s` orders the cards: the
profile's order (they never move by themselves), worst first, or by CPU, memory or p95. A reading over its target fills a bar on the card toward an alert; one
that lasts a minute **is an alert**: the log says `! Orders p95 1240 ms, over its 1000 ms target for 1m00s`, the app's
title flashes twice and its column's border stays red, a desktop notification goes out (while you're elsewhere), and
the terminal tab's progress turns red. Memory that grows more
than a fifth over a minute - the title's `↗` - is an alert at once. `a` on a card acknowledges its alerts: amber until
the app recovers, when the log says `✓ Orders p95 back under 1000 ms after 4m10s` and its card glints green. A stopped
app's breaches go without a word. Under the cards, the slowest endpoints of the last five minutes by p95, as bars with
their app's target ticked across; `Enter` on one opens it in the requests view's Endpoints tab (`H`), on a card goes to
its column. The targets come from the profile, per app, else p95 1000 ms, 5% 5xx, 2048 MB and 90% CPU:

```jsonc
{ "key": "orders", "type": "dotnet", "health": { "p95Ms": 500, "errorRate": 0.02, "memoryMb": 1500, "cpuPercent": 80,
  "path": "/healthz", "expectedStatus": 200 } }
```

`path` is the app's own health endpoint, which the response-time probe asks for instead of the Swagger page; with
`expectedStatus` another answer counts as not responding.

**Runtime health** (#119): a .NET app's card has two rows more, read from the runtime itself every second - its
garbage collection, heap, thread pool and exceptions:

```
heap ▕█████████▋  ▏  179 MB  gc 3%
tp •··•··•▸ 8t 0q  ex 4/s ▄▄▄▄▄
```

The heap bar against its last minute and the time in GC; the thread pool as a funnel its work items flow through,
its threads and queue length; the exceptions a second with their sparkline. `get_status` has the rest of each second:
gen 0, 1 and 2 collections a minute, the allocation rate, completed work items and lock contentions a second, the
working set. The column's info line says it in brief, `⚙ gc 3% · tp 0q` - first, in amber, while something's wrong.
Each has an alert with a target `,` edits (the profile's `health`, else these):

| Alert | When | Target |
|-------|------|--------|
| thread pool starvation | its queue is over the target and has risen for 5 s without dropping, while its threads climbed about one every two seconds or faster (the pool injecting threads it can't keep up with) | `threadPoolQueue` 0 |
| time in GC | over the target for 30 s | `gcPercent` 20 |
| heap growth (a leak suspect) | its lowest over the last minute is still more than the target above its lowest of 10 minutes before, and it never dropped back to that low in between | `heapGrowthPercent` 20 |
| exceptions | more a second than the target for 10 s | `exceptionsPerSecond` 10 |

`Enter` on a card whose thread pool starves charts its queue instead of going to its column, and `p` profiles it - the
CPU flame chart shows what the pool's threads are busy with. Its heap's tide eases to each reading, overshooting a
little, and drops at once when the heap shrinks; a gen 0 collection sparks at the bar's tip, a gen 1 flashes along it,
a gen 2 sends a shockwave across the card. A starving pool's beads pile up at its spout while the card's border throbs
amber to red; recovering, a cyan wash crosses the row as the pile drains. Each second with exceptions throws a red
spark off the sparkline. With reduced motion nothing moves: the values change in place, and an alert turns the border
red at once.

Nothing changes in the app: lazyrunner asks the runtime for its `System.Runtime` counters over the diagnostics channel
every .NET process opens (a named pipe on Windows, a socket in the temp folder elsewhere) - what `dotnet-counters`
does, with no tool to install - one session per app, of the process holding its port (not `dotnet run` above it),
stopped when the app stops or lazyrunner quits, and started again when it drops. It can't reach an app in Docker or
under IIS Express (no channel it can see), another user's, or one elevated while lazyrunner isn't; the card says
which. .NET 5 and later.

**Profiling** (`Alt+p`, or `p` on a Health card, a Map box or a request in `H`): where an app's CPU time
goes. lazyrunner samples the running app - the process holding its port, not `dotnet run` or `npm` - for 10 s while it
keeps serving, so you can make the slow request meanwhile; its title says `◉ profiling` with a bar filling, and
`Alt+p` again stops it. A .NET app is sampled with `dotnet-trace`; an npm app samples itself with Node's own inspector,
through the hook lazyrunner already loads into it (an app started before this version needs a restart first), and its
frames know their file and line. A request whose timeline spent much of its time `in the app` says `f` profiles it.
`+` and `-` in the chart change how long a capture runs (`"profileSeconds"`, 3 to 120). The capture opens as a drill-down of the Stack screen, a flame chart: the call tree from the bottom up, each
frame as wide as its time on the CPU (every thread's, merged) and coloured by its namespace - the same colour in every
capture - a hot frame (5% or more in itself) marked `▲`. Above it the time split by namespace (`Shop.Pricing 41% ·
Microsoft.EntityFrameworkCore 22% …`), beside it (or under it) the top frames by self time. `h` `j` `k` `l` move
between frames (`k` up into a callee, `j` down to the caller), `Enter` zooms into one, `Backspace` out, `/` finds
frames by name (the rest dim), `o` opens a frame's type's file (`Quote.cs` for `Shop.Pricing.Quote.Total`), `y`
copies the top frames, `p` profiles again, `Esc` goes back. It blooms upward as it opens, a row at a time, and the hot
frames - tinted warm - pulse once; zooming glides the frame to the full width, and the breadcrumb of where you've
zoomed lights its new step (none of it with reduced motion). The last 10 captures of each app are kept in the state
folder: `[` `]` step through them, and `c` compares one with the one before - frames that gained self time warm, those
that lost it cool, `▲ +180 ms` / `▼ −40 ms` in the top frames. dotnet-trace is a .NET global tool: the startup
checklist says when it's missing, and `f` on its line installs it (`dotnet tool install -g dotnet-trace`).

## Requests (`H`)

An API that logs through Serilog (or anything else that replaces ASP.NET's logging) to somewhere other than the
console - Seq, Application Insights - prints no request for lazyrunner to read, and the view says which one when it
stays empty. With `"logs": "lazyrunner"` in the profile (below), an app that sends to Seq, or exports its logs with
OpenTelemetry, sends its events to lazyrunner instead and its requests come from them: nothing to pass it. Without it, `"args"` in that app's profile
passes it what turns that off for local runs, after `dotnet run ... --`; an app that only logs to Seq when it has a
Seq key, say:

```json
{ "key": "api", "type": "dotnet", "project": "src/Api/Api.csproj", "launchProfile": "Api", "args": ["--Seq:ApiKey="] }
```

lazyrunner starts the .NET apps with ASP.NET's request log turned on (`--Logging:LogLevel:Microsoft.AspNetCore.
Hosting.Diagnostics=Information`) and keeps those lines out of the columns: `H` lists the requests instead - time,
app, method, status, milliseconds and path, newest first (`s`: slowest first). Serilog's request logging (`HTTP GET /x
responded 200 in 12 ms`) shows too. `Tab` sums them up per endpoint (ids and user names like `jo@contoso` in paths
become `{id}`): count, errors, average, 95th percentile and slowest, sorted by total time (`s` for the others).

`Enter` (or `Space`, or a double click) shows the selected row's details in a panel on the right, and again hides
it; `Esc` hides it too. A request's: its status,
time, protocol, what it sent and returned, and - once its endpoint has a few requests - how it compares with them (p50,
p95). Below, what the app logged while it ran, from ASP.NET's "Request starting" line to its "Request finished" one:
the line count, the errors, the EF Core database commands (`Executed DbCommand`: how many, their total time and its
share of the request's, the slowest), then the lines themselves, the newest that fit. lazyrunner starts the .NET apps
with their console log's scopes on, so each entry says its request's `RequestId` (lazyrunner keeps those scope lines
out of the columns): a request's lines are then exactly its own, even when requests overlap. An app that logs no
scopes gets the lines between its request's start and finish; when other requests ran at the same time some of
those may be theirs, and the panel says so. An endpoint's: count and errors, average,
p50, p95 and slowest, a sparkline of its latest times, its statuses, its slowest and its latest failing requests.
Serilog's request log has no start line, so its requests come without their log lines.

**Python, Go, Rust, Java and command apps** (#91): their requests come from the access lines their servers print, by
the patterns in `"requests"` - the language's preset has its usual servers', an app can have its own:

```json
{ "key": "pricing", "type": "python", "cwd": "pricing", "port": 8000,
  "requests": ["^(?P<method>[A-Z]+) (?P<path>\\S+) -> (?P<status>\\d{3}) in (?P<ms>\\S+)$"] }
```

A pattern needs a `method`, a `path` and a `status` group. The time is optional: a group called `ms`, `s`, `us` or `ns`,
which is the unit of a number alone; a unit in the line (`12.345ms`, `1.2s`, `350µs`, `1m2s`) wins over it. The groups
can be alternatives (`a|b|c`), for a structured log whose fields come in any order. `"requests": []` turns the
preset's off. The lines a pattern finds go to `H` and the app's log file, not to its column - but one that is an error
or a warning too stays in the column as well. What the presets read, and what to switch on:

| | read as they are | with a setting | time |
|---|---|---|---|
| Python | uvicorn, Django's `runserver`, Flask | gunicorn: `--access-logfile -` | not in their lines |
| Go | gin; `slog` as text or JSON with `method`, `path` (or `uri`, `url`), `status` | | gin's; `slog`'s `latency`, `duration`, `elapsed` or `took` |
| Rust | actix's `Logger`; `tracing` lines with `method`, `uri` or `path`, and `status` | tower-http's `TraceLayer`: `RUST_LOG=tower_http=debug` | actix's; `latency`, `duration`, `elapsed` or `took` |
| Java | | WebFlux (Reactor Netty): `-Dreactor.netty.http.server.accessLogEnabled=true`; Quarkus: `quarkus.http.access-log.enabled=true` | Reactor Netty's |

Spring MVC's Tomcat writes its access log (`server.tomcat.accesslog.enabled`) to a file, so its requests don't show. In
Go's JSON a duration is a whole number of nanoseconds, read so from 10,000 on; a smaller one could be milliseconds and
counts as not known - `latency_ms` says it plainly.

For Go and Rust any line with all three fields is a request, whoever wrote it: a line about a call the app *made* counts
too when it says `method`, `status` and a bare `path`, or for Rust a `uri` with a full address on this machine (gRPC and
HTTP/2 servers log theirs so). One with a full address in `url` is a call, and goes to the stack map instead. Name those fields otherwise, or give the app `requests` of its own.

A request whose line has no time shows `-` for it. It counts as a request and, when it failed, as an error, but never
as a fast one: averages, percentiles, `slowest` and the health target leave it out, and the heatmap's p95 cell shows
`?`. lazyrunner doesn't guess it. An access line says nothing of what was sent, logged or queried either, so a request's
details say that instead of a timeline. Sending it again (`.`), copying it, bursts and comparing work as for a .NET
app's when the app has a `port`. In the stack map (`K`) such an app has its requests a minute, its 5xx and, when known,
its p95; which app called it is known when the caller's own log says so ("Stack" below). lazyrunner's own readiness check isn't
listed, so neither is your own request to that same path (`/` without a `ready` path or a health path).

**Where its time went** (#38): under its log summary, a request's details draw its timeline from those lines and when
each arrived - no setup. The request is a bar as long as it took (the `✗` where it logged an exception); under it each
EF Core command, placed where its line came less how long it says it took, and each outbound call (HttpClient's
`Start processing HTTP request` to its `End processing ... after 12 ms - 200`), with its SQL or URL; a query run over
and over is one comb (`×14`); and `in the app`, hatched `░`, is the time no line accounts for - where the app's own
code ran. The longest bar is amber, the endpoint's p95 a dotted `┊` line across all of them, an axis of milliseconds
under them; the title says it in numbers: `Timeline  1204 ms in the database · 0 ms in calls · 326 ms in the app`. The
lines arrive within milliseconds of being written, so it shows the order and the big blocks rather than exact times.

**Comparing two** (`m`): `m` marks the selected request as the baseline (`★` on its row; `m` on it again unmarks it).
Any other request's details then put the two side by side - status, time, protocol, what each sent and returned, its
database commands, its log lines - what differs amber, what's the same dim, under a digest of whether it's worth
reading (`4 rows differ · +180 ms · DB commands 6 → 8`), and its timeline draws the baseline's bars as `▒` ghosts
behind its own on one scale, so a new slow span stands out.

**Its bars, its lines, its replay** (#97): `]` and `[` pick a bar of the timeline - its log line lights up among the
request's lines below - and `Enter` jumps to that line in the app's column. `u` opens the request's URL for editing
before it's sent again (`p` sends it as it was), to try other query parameters; the replay becomes the selection and
the baseline stays. As a request's timeline opens, a playhead sweeps it and the bars appear in the order they ran, the
exception's `✗` pulsing as it passes (not with reduced motion). The requests running right now are listed above the
others - `⋯ Billing GET /api/slow running 1.4 s` - their timelines growing at the right edge until they finish. In the
timeline (`~`), `Enter` on a request's rule opens that request here.

**Exact timelines from OpenTelemetry** (`,` then `t`, `"openTelemetry"`, off by default): lazyrunner receives
OpenTelemetry spans on a localhost port, and the .NET apps start with `OTEL_EXPORTER_OTLP_ENDPOINT` pointing at it - a
path per app - unless their own env says where their spans go. An app that already uses OpenTelemetry (ASP.NET Core,
EF Core and HttpClient instrumentation, exporting over OTLP) then sends its real spans, and a request's timeline comes
from its trace instead of its log: nested, timed exactly, with the SQL and URLs, the critical path - the chain of spans
that decided its length - lit and the rest dimmed; its title says `exact, from OpenTelemetry`. Apps without
OpenTelemetry are unchanged.

**Structured logs, lazyrunner as Seq** (`"logs": "lazyrunner"` in the profile, off without it): lazyrunner listens for
Seq's ingestion API (`/api/events/raw`, which Serilog.Sinks.Seq posts to, and `/ingest/clef`; CLEF and the older
`{"Events":[...]}` JSON) on a free localhost port of its own - never 5341, so a real Seq keeps working beside it. Each
.NET app whose project, or a project it references, references `Serilog.Sinks.Seq` starts with
`Seq__ServerUrl=http://127.0.0.1:<port>/<app key>` and `Seq__ApiKey=lazyrunner`, so an app that turns Serilog on only
when both are set sends its events to lazyrunner instead of its configured Seq - nothing is written to its
appsettings, user secrets or the profile, and a `dotnet run` outside lazyrunner is as before. The events show in the
app's column as Serilog's console sink prints them (`[10:00:00 INF] message`, level-coloured, the exception under it),
except those its console printed already; each is kept whole (time, level, template, message, exception, properties),
the newest 5,000 per app. An app whose own `"args"` or `"env"` set a Seq key keeps that choice - command-line
arguments beat environment variables in .NET, and the profile's come after lazyrunner's own - so with
`"args": ["--Seq:ApiKey="]` its requests still come from its console; `profile check` says so for each such app, and
that once it's removed its requests come from its events. The startup checklist's `Logs` row names the apps it
receives from and why any other isn't, and `get_status` has the receiver's port and each app's event count. Without
the key the apps start exactly as they did.

**Opening Seq** (`Alt+o`, "Open Seq" in the palette): when a Seq runs with the project - `seq` in the profile's
[`"services"`](#built-in-dev-services), the one installed on this computer with `seq:installed` there, or a compose
app's service whose image is `datalust/seq` - its page opens in the browser, on the port it really has on this computer:

| From | Seq shows |
|---|---|
| a request picked in `H`, or its details | that request: by its `RequestId`, else its trace, else its path |
| a .NET app's column | that app: by its `Application` property when its settings or variables give it one, else by the loggers in its namespace (`SourceContext`) |
| anywhere else | all its events |

It opens only once Seq answers. While it starts, is down or isn't running the log says so instead, and without a Seq
it says what would give one. The log also says what it opened Seq on. A Seq elsewhere, in an app's settings, is never
opened. Seq only has what the apps send it: with `"logs": "lazyrunner"` an app's events come to lazyrunner instead (`V`
shows them), and the log says that too. lazyrunner doesn't pass them on. `get_status` has Seq's address, and whether it
answers, when there is one.

**Structured logs from any language, over OpenTelemetry**: with the same `"logs": "lazyrunner"`, the port takes
OpenTelemetry's logs too (OTLP over HTTP, `/v1/logs`, protobuf or JSON, gzip or not). An app whose own packages have
an OTLP exporter starts with `OTEL_EXPORTER_OTLP_LOGS_ENDPOINT=http://127.0.0.1:<port>/<app key>/v1/logs` and
`OTEL_EXPORTER_OTLP_LOGS_PROTOCOL=http/protobuf`: its logs alone come here, its spans and metrics go where they went.
What it has to have:

| | Package |
|---|---|
| .NET | `OpenTelemetry.Exporter.OpenTelemetryProtocol` with `UseOtlpExporter`, in its project or one it references (`AddOtlpExporter`: below) |
| npm | `@opentelemetry/exporter-logs-otlp-http` or `-proto`, `sdk-node`, `auto-instrumentations-node` |
| Python | `opentelemetry-exporter-otlp-proto-http`, `opentelemetry-exporter-otlp`, `opentelemetry-distro` |
| Go | `otlploghttp`, or `autoexport` from the contrib exporters |
| Rust | `opentelemetry-otlp` |
| Java, Kotlin | `opentelemetry-spring-boot-starter`, or `opentelemetry-sdk-extension-autoconfigure` with the exporter |

In .NET, `AddOtlpExporter`, Serilog's `Serilog.Sinks.OpenTelemetry` and Aspire's service defaults have one address for
logs, spans and metrics together, so lazyrunner doesn't take it unasked: turn `openTelemetry` on (above) and their logs come with the spans.
The startup checklist's `Logs` row says which apps need that.

Each record is kept as an event: its time, level, message, exception, trace and attributes, and its logger's name as
`SourceContext`, so `V`, its filters, `H` and `get_events` read them as they do Serilog's. Exporters send in batches,
so events come in up to 5 seconds after they're logged; one its console printed meanwhile isn't shown in the column
again. An app that sends to Seq does that alone, so nothing comes twice. One that already says where its logs go keeps
that (`OTEL_EXPORTER_OTLP_ENDPOINT` or `OTEL_EXPORTER_OTLP_LOGS_ENDPOINT` in its `"env"`, its launch profile or
lazyrunner's own environment), and so does one whose code or settings file names an endpoint. The app has to export its
logs itself: lazyrunner only says where to. gRPC isn't received: an app with only a gRPC exporter is left as it is.
Neither is a container's (`"compose"`), nor what a Java agent (`-javaagent`) exports without a package of its own.

**Requests from events**: an app that sends its events gets its requests from them, exact rather than read from
console text - Serilog's request log (`UseSerilogRequestLogging`: `RequestMethod`, `RequestPath`, `StatusCode`,
`Elapsed`) or ASP.NET's `Request finished` (`Method`, the URL's parts, `StatusCode`, `ElapsedMilliseconds`; its
`Request starting` says what was sent) - and those events stay out of its column, as their console lines do. A
request's details list the events logged in it (its `RequestId`, else its trace), the EF Core commands among them
from their `elapsed` and `commandText`, and its timeline places each by when it was logged; they say `from its
events`, and while the profile receives events `get_requests` and `get_request` add `"source": "events"` (or
`"console"`). An app that logs to its console as well shows each request once: matched by `RequestId` when
its console line has one, else by method, path and status a few seconds apart, the event's version kept.

**Events (`V`)**: every structured event the apps sent, with its properties - in the bar while the profile has
`"logs": "lazyrunner"`. It opens on the focused app's events, the newest first; `a` goes round the apps, `v` the levels
(Information, Warning, Error - each with those above it), and `/` filters: words the message or the exception holds,
and properties - `StatusCode=500` (is it), `SourceContext~Orders` (holds it), `Region!=EU` (isn't it, or has none),
`Order.Id=7` inside a structure, `"two words"` in quotes (a name too); every part has to hold, in any case. `Enter` opens an event's
details: its message, its properties and its exception; `]` `[` pick a property, then `Enter` narrows to its value and
`x` leaves it out. `f` follows the event's request - only its events, from the first on, each by how long after it came,
with those of the apps it called (by trace) - and `V` on a request's details in `H` does the same; `r` opens the picked
event's request in `H`. `y` copies an event, and `Esc` takes off the filter, the request and the level one by one. An
agent's `get_events` narrows the same way; passwords, tokens and what else looks like a secret come to it masked.

A request that runs the same query 10 times or more (its parameters aside) looks like an N+1 - a loop loading one row
at a time: its row says `N+1`, its details show the query, how often and how long it ran, and its endpoint's say how
many of its requests do it. lazyrunner sums a request's database commands up as it finishes, so they stay after its
log lines scroll away.

`l` (or →) on an endpoint lists its requests; `h` (or ←, `Tab`, `Esc`) goes back to it. `v` shows errors only, `a` one
app, `/` filters by path; `y` asks what to copy the selected request as - the row (`y` again), curl for
bash (`c`), PowerShell (`p`), `curl.exe` for cmd (`w`), an `.http` request for REST Client, Rider and Visual Studio
(`h`), JavaScript's `fetch` (`f`) or the URL (`u`); bodies aren't in ASP.NET's log, so a POST's comes empty, with
its content type. `.` sends a GET (HEAD, OPTIONS) request again from lazyrunner: it shows as the newest, and the log
says how it went; an agent's `replay_request` sends any request again, with the headers and body it gives, and its `wait` for a `request` answers with the next one you make, so when it asks you to reproduce a bug it gets exactly your request (Agents, MCP). `w` opens a GET request in the
browser, `o` opens the selected row's app log, `O` its place in code in your editor, `p` profiles its app, `c` clears the list
(after a yes), `Esc` / `q` / `H` close (`Esc` drops a filter first). The Spec tab filters its endpoints with `/` too. The top row follows new requests; any other
row stays put as new ones arrive. The last 5,000 are kept while lazyrunner runs (lazyrunner's own response-time probe
isn't among them); the full lines are still in each app's log file.

**Another worktree's answer** (`C` on a request, #118): the same request goes to this worktree's app and then to the
same app in another worktree's lazyrunner (Worktrees, below), and where their answers differ is listed: the status, the
headers, and the bodies - JSON by structure, not as text. A key only here is `+`, only there `−`, a changed value `~`;
an array's items are matched by their `id` (or `uuid`, `guid`, `code`) where each has one of its own, else - or when
those are GUIDs and none is in both - by their place, and another order is one difference. What differs every time is
listed dimmed, as `ignored`, and doesn't count: moments at most 5 minutes apart, a GUID that is the answer's own
(`id`, `traceId`; any after a request that changes data), ETags and dates in the headers, a cookie's value, and the
address of an app of each worktree's own. The profile's `compareIgnore` adds paths of your own:

```json
"compareIgnore": ["$.items[*].updatedAt", "$..version"]
```

Over the list each answer's status and time, the times as bars; under it the picked difference in full. `n` `N` go to
the next and previous difference that counts, `Tab` shows the two bodies side by side, `y` copies the comparison, `.`
sends it again and `C` picks another worktree. With more than one other lazyrunner open it asks which, the last one
picked first. Anything but a GET, HEAD or OPTIONS is asked about first, and the question says so when both worktrees
write to one database. The app's log keeps no headers and no body, so a request goes without them - unless you sent it
from the spec tab, which remembers both: the question and the comparison say when those go with it. When both answer
401 or 403 it says why that tells little, and a body over 4 MB is never called the same: only where the two part is
known. What a key like `token` or `password` holds is shown as `***`, in the differences and in the bodies. Closing
the view doesn't stop what was sent: the log says how it went. An agent's `compare` does the same, with the headers and
body it gives.

`C` on the endpoints compares **every endpoint**: each GET endpoint the apps served in this run, with its last arguments,
goes to this worktree's apps and to the other one's, a few at a time, and those that differ are listed as they come, the
worst first - another status, no answer, another body, then the same answer at least twice as slow. Those that answer
the same are only counted until `v`. `Enter` compares the picked one in full, and `Esc` there comes back to it. The other
methods' endpoints are listed under them and never sent along: `Enter` on one asks first, then compares that one.
Streams and files are named, not compared, and an app that doesn't run in both says so. `Esc` stops it and `h` goes
back while it goes on; `C` shows the results again, `.` there compares every one again, `C` there picks another worktree
and `y` copies the list. When the two may not use
the same database it says so: other data shows as differences too. An agent's `compare` with `"endpoints": true` does
the same.

**A burst** (`b` on a request, #121) answers "is this endpoint slower after my change?": the same request many times
over, several at once, to its app on this machine - which has to run here. A small form first: how many requests (200)
or, after `Space`, for how many seconds, how many at once (10), and a ramp-up. `Enter` starts it, `Esc` stops it at
once; `h` goes back to the requests while it goes on, and the log says how it went. At most 10 000 requests, 60 s and
100 at once. GET and HEAD start at once; anything else is asked about first, naming how often it's sent.

While it runs: how many were answered and how many a second, p50, p95 and p99, the answers by status, a histogram of
how long they took, and the app's CPU, memory and thread pool. Each request in flight is a dot that flies to the app,
waits there - yellow after half a second - and comes back in its answer's colour; none of that with reduced motion.
Once it's over the verdict says it in one line - `p95 182 ms · 12% faster than the baseline` - and each measure under
it, as far as they fit. It's compared with the endpoint's baseline, which `m` on a finished burst marks (`m` again unmarks), and with the
last burst before it; both are kept per worktree (`bursts.json`: the figures and the endpoint, no query, header or
body). A change under 5%, or under 1 ms, is `the same`. `C` sends the same burst to another worktree's app and
compares the two; `.` sends it again, `b` changes the form, `y` copies it. A burst that was stopped isn't kept. The
headers and body are those it was last sent with from the spec tab, else none, and answers that turn to 401 or 403
midway are said. An agent's `burst` does the same, with the headers and body it gives; only one burst runs at a time,
yours or an agent's, and `Esc` stops only yours.

**The spec tab** (`Tab` twice) lists each running .NET app's endpoints from its OpenAPI document - read from the
profile's `swagger` path, else `/swagger/v1/swagger.json` or `/openapi/v1.json` - by tag: method, route, summary, and
whether it was called this session (`2× · p95 12 ms`) or `not called`; under them, what the app's log has that the
document doesn't. `Enter` fills one in: its path, query and header parameters (their examples or defaults put in, the
required ones marked `*`) and its JSON body, made from the schema. `↑` `↓` (or `Tab`) move between the fields, typing
changes the one picked, and `Enter` sends it - any method, with its body - from lazyrunner: the request comes in like
any other, so the requests tab shows it, and its answer shows under the list - its status, how long it took, its body
(JSON laid out) - where `l` opens its request in the requests tab. The values sent are remembered for that endpoint
(`◆`) for the next time. `y` copies the picked endpoint as curl, `Y` as a `.http` request, `r` reads the documents
again. Each app and each of its tags - the log's endpoints the document lacks too - fold under their headers: `Enter`
or `Space` on an app or a tag (on an endpoint they fill it in), a click on it, `z` all of them.

**The heatmap tab** (`Tab` three times) shows when an endpoint went wrong: a row per endpoint, the busiest first, and a
column for every 10 s of the last 10 minutes (fewer columns on a narrow screen). A cell is its endpoint's p95 in that
column; `v` switches to the error rate (status 400 and over) and to how many requests. The hotter a cell, the denser its
shade - `░ ▒ ▓ █`, in steps the line over the grid names - and the stronger its colour, so the grid reads in greyscale
and without colours too; `·` is a cell none of whose requests failed, and one without requests stays empty. On the time
axis are the apps' starts and restarts (`▸`), builds (`⚒`, a failed one red), branch switches (`⎇`), worktree switches
(`⑂`) and Health alerts (`!`), so a slow column lines up with its cause; where several share a column the most telling
one shows. `h` `j` `k` `l` move over the cells (`Home` `End` to the oldest and newest column, `g` `G` the first and
last endpoint), or a click: the lines under the grid say that cell's endpoint, time, count, p50, p95 and 5xx, and
what happened then, the most telling first. `Enter` (or a double click) lists the cell's requests in the requests tab, `h` there
comes back. `s` sorts by the busiest, the worst p95 or the most errors, `+` `-` zoom between 1 s and 1 minute a column,
`a` and `/` narrow the rows as on the other tabs, `y` copies the grid as a text table. On the newest column the cursor
stays there; on another it stays with its time as the grid moves on. The grid develops like a photo as it opens, a new
cell fades in, one that gets a 5xx flares, `v` recolours the cells in a wave, the cursor glides with a crosshair, the
newest column's edge glows while it fills and a new mark drops onto the axis (none of it with reduced motion). The
grid is made of the 5,000 requests kept, so on a busy stack it may start later than its first column - the line under
it says so.

## Tests (`T`)

`T` finds the project's test suites and lists them on the left - the backend, then the frontend, and in each the
profile's apps with their suites - the selected one on the right:

- **.NET**: every project referencing `Microsoft.NET.Test.Sdk` (NUnit, xUnit and MSTest alike), run with `dotnet
  test`. The queued ones build together first, in one MSBuild run, so the projects they share build once; then they
  run side by side without building again. An app's build pauses that test build, which runs again after it.
- **npm**: an npm app whose `test` script runs jest or vitest; in an Nx workspace, each project with tests (`nx test`).
  `npm ci` pauses the suites that run from its folder.
- **Python, Go, Rust and Java**: an app of that type with tests in its folder, run with pytest, `go test`, `cargo
  test`, or Maven or Gradle (by its wrapper when it has one; all of its modules are one suite). Any other command app has its suite here too once its profile says how its tests run (`"tests"`, see
  [projects/README.md](projects/README.md)). The row starts with the language's icon.

A .NET test project belongs to the app whose project it references, an npm or Nx suite to the npm app whose folder
it runs in; an app's `"tests"` in the profile (test project paths or names, Nx project names) says otherwise. A
Python, Go, Rust, Java or command app's tests are its own. Choose
Backend, Frontend or an app and `r` (or a double click on it - the pointer on one says so) runs all of its suites;
`Enter` or `Space` on one, or a click, folds it (see "Foldable groups"); `1`-`9` jump to the apps' sections, numbered
in the list. A box opened from the tests or requests view (`,` settings, `?`,
`d`…) goes back to the view when it closes.

`r` runs the selected suite, `R` all of them, `f` / `F` only their failed tests again (the results merge into the last
full run's). Up to `testParallelism` suites run at once (half the cores by default), in the background: close the view
and the apps keep running, the panel says `testing 2 +3 queued`, the log says how each suite did, and a notification
comes when something failed. While a suite runs the right side shows its output; afterwards its failures with their
message and their own stack frames (a place in a file opens in your editor on a click), or its slowest tests when all
passed. `y` copies the failures, `o` opens the suite's whole log, `s` stops the tests, `Esc` / `q` / `T` close.

**Test history:** every run is kept, test by test, with the code it ran on (the source fingerprint the builds use) -
the last 20 runs of each suite, in the state folder's `tests/test-history.json`. A failure is **new** when the test
didn't fail the run before, **known** when it did; a test that failed and passed on the same code is **flaky**; one
that passes after failing the run before is **fixed**. The list says `✓214 ✗13 ↻1` (passed, failed, flaky) and a red
`3 new` badge; a suite's counts split its failures `(3 new · 10 known)`, the new ones come first with a `NEW` badge,
and each test shows its last runs as a strip - two runs a cell, the newest on the right, green passed, red failed - so
a test that fails every time and one that fails now and then look different. A flaky test says how often it failed;
the fixed and the flaky ones are listed after the failures. `v` lists all the suites, those with failures, those
with flaky tests, or the affected ones (the chips in the header). The panel's chip says `1 suite done · 1 red · 3 new failures`, and the
MCP's `get_test_results` marks each failure `new` and `flaky`. With `test` (its name, or a part only it has) it
answers that one test's history: its state, its last runs - when, how it did, its time, its failure's first line and
the commit it ran on with how many files differed - and where its outcome turned, on which code.

**In another worktree** (`C` on a suite, #118): the suite runs here and in another worktree - there by the lazyrunner
open in it (Worktrees, below), queued behind what runs there - and only what differs is listed: the tests that pass in
one and fail in the other, those only one has, and those that took more than twice as long in one (from 50 ms on: less
is chance). `Enter` puts a test's two results side by side, `n` `N` go to the next and previous test there, `y` copies
the comparison or that test, `.` runs both again and `C` picks another worktree. When both use one database the runs
come one after the other, and it says so. `h` goes back to the tests while it goes on - the log says how it went, and
`C` shows it - and `Esc` stops both, the one there only while no other suites run with it. Results from an earlier run
are never taken for this one's: when the suite doesn't build in one, or its lazyrunner closes, that's what it says. An
agent's `compare` with a `suite` does the same.

Each suite's row in the list ends with its last time and a small line of its last times. Its details start with its
last runs as a row of cells - green, red, the newest on the right - and its times as a braille line two rows high under
them, the usual time dotted across, amber where a run was slower than the usual and red where it failed (`usual 7 s ·
last 8 s`); then `FAILURES 13` with a `NEW 3` badge. `[` picks a run (again for older ones, `]` back): when it
finished, its counts, whether it ran on the newest run's code, and the tests that failed in it. Backend, Frontend or an
app shows its suites as a grid - each suite's last runs, the newest on the right, their lines on one scale - so a suite
that broke shows as a red streak and a flaky one as scattered red. Under the list, the project's run history: each
test run's time, how many passed and failed, how long it took (`tests/test-runs.json`). `/` narrows the list to the
suites whose names hold what you type (Enter keeps it, Esc drops it), `Alt+f` runs the flaky tests again, and a run
just finished glints in.

**What a change affects:** every whole run of a suite keeps what it ran on - the commit, and the files changed on top
of it - so lazyrunner can tell what changed since: git's diff from that commit, and whatever differs in the working
tree now. A .NET suite is affected by a changed source of its own project or of one it references, directly or not
(`<ProjectReference>`), and by a build file no project owns (`Directory.Build.props`, `global.json`); an npm or Nx
suite by a changed source in its own folder. `v`'s fourth list, affected, keeps every suite but dims the ones nothing
changed for, and ends each affected row with a `●` - an amber `?` where it can't be told (it hasn't run whole since
lazyrunner keeps this, or the commit it ran on is gone), which runs with them; the chip says `affected 2 of 6`, or
`nothing changed since the last runs`. `Alt+r` runs the affected suites (`R` still runs all of them). A suite's details
say why under its run cells - `AFFECTED BECAUSE`, then `Orders.Tests ← Orders.Api ← Orders.Core  +2 more` and the
changed file, a link. It's looked at again a moment after a save, after a run, and every 10 s while the view is open.
The MCP's `list_tests` marks each suite `affected` with its `affected_why`, and `run_tests` takes `affected: true`.

**A failure's likely cause:** each run also keeps what it ran on, so a failed test that passed in an earlier run
kept says what changed in between - git's diff between the two runs' commits, and the files that differed on top of
them. Under the failure, `LIKELY CAUSE · changed since it last passed (09:41)` lists the changed sources, each a link:
those its stack goes through first (`in its stack`), then those of its project and the ones it references
(`Orders.Tests ← Orders.Core`), then the rest; a failure with no source changed says so (flaky?). It's left out when
the test never passed in the runs kept, or a commit isn't in the checkout any more. `y` copies it with the failure, and
the MCP's `get_test_results` gives each failure its `likely_cause`.

**Python, Go, Rust and Java suites** do what the others do - picked tests, failed ones again, test watch, likely cause,
history, comparing with another worktree, an agent's tools - with these differences:

- `cargo test` and `go test` print their results, so lazyrunner reads them from what they print, and the log (`o`) has
  that as text. pytest writes a results file (`--junitxml`).
- Some tests can't be asked for by name: a Rust doc test, a whole Rust program, a whole Go package. Then the whole
  suite runs, and the log says why.
- `c` runs a Rust test's module, a Python test's class or file, and for a Go test the whole suite.
- `cargo test` doesn't say how long each test took, only each program, so its tests show no times.
- On Windows cargo can't replace a program that runs, and a crate with tests in `tests/` needs its program built. When
  the app runs with older code, its tests therefore run in a target folder of their own until it stops,
  `target/lazyrunner-tests` (the log says so): the first time everything is built again, and it takes disk space until
  `cargo clean`. The project's cargo settings and your own `"run"` stay as they are, but `CARGO_TARGET_DIR` is set for
  it. Go builds its tests elsewhere, so they never need this.
- A change counts when it's in the app's own folder: any file there but build output and packages for what's affected,
  the app's `watch` files for test watch and the likely cause. A crate it uses from another folder isn't seen.
- Code coverage isn't collected for them yet, and `O` on a passed test can't find its file.
- Frames of a library (site-packages, Go's and Rust's own sources, the cargo registry, the JDK, JUnit, Gradle) are
  dimmed in a failure's stack.
- Maven runs with `-fae`, so a module with failed tests doesn't stop the ones that don't need it. A run that didn't get
  to every module, or in which one didn't compile, says so and isn't green, however many tests passed.
- Gradle leaves a test task out when nothing changed. Its tests therefore run with `cleanTest` first, which clears only
  that task's results: the code isn't built again. A `"run"` of your own without it keeps the results of the last run,
  and says so.
- Gradle's results name a test by what it shows. A test with a `@DisplayName`, and one case of a parameterized test,
  can't be asked for by that, so its whole class runs, as it does for one case in Maven.

**A run that broke off** is never green: a test that ends the whole program (`exit(0)`), a test host that crashed, an
exit code no failed test explains. The suite says what happened, still does after a restart, and turns green again only
once a whole run gets to its end. Results an earlier run left are never read as this run's.

**Code coverage:** with `coverage` on (`,` then `C`), a suite's full run collects its code coverage - not a run of its
failed tests or of one test, which would skew it. A .NET suite runs with `--collect "XPlat Code Coverage"` (coverlet's
Cobertura file), a jest or Nx one with `--coverage`, a vitest one with `--coverage.enabled`, each into the suite's own
folder in the state folder (`tests/coverage/`); each suite's last 8 full runs' coverage is kept in
`tests/coverage.json`, so its change outlasts a restart. The suite's row says `78.4% (+1.2)`, a gain green and a loss
red, beside a bar of eighth blocks with the change drawn at its end (narrower when the list is), and a `coverage`
capsule while a run collects it. When a run finishes the number and the bar ease from the old value to the new, then a
glint sweeps once across the change and the bar's changed stretch, green or red; with reduced motion they change at
once. Its details start with `COVERAGE 78.0% (−2.1)`, the bar and what it was, then list the files whose coverage changed most since the full run before, the drops first in red,
each with a braille line of its last full runs and a link to its first line not covered (Cobertura says which; jest's
summary doesn't, so its files open at the top); `O` on a suite without a failed test opens them. A suite that lost more
than a point gets a chip in the panel, `T coverage −2.1`, which pops in as the others do and opens the tests view on
it. A .NET test project needs the `coverlet.collector` package (in itself, or a `Directory.Build.props` or a
`GlobalPackageReference` above it) - without it the suite says `no coverlet` and isn't asked for coverage - and a
vitest suite a coverage provider (`@vitest/coverage-v8` or `@vitest/coverage-istanbul`); jest needs nothing more. With
`coverage` on the startup doctor checks this and its `f` adds what's missing (see Startup checklist). The MCP's `get_test_results` gives each suite its `coverage`: the percent, its change and the
most changed files.

**Test watch:** `w` (or `a`) watches the selected suites (a side or an app: all of its), `W` all of them; again unwatches. A watched suite (`◉`) runs again when its code is saved, once saving has been quiet for 400 ms: a green one whole, a red one its failed tests, then, if they pass, whole. .NET suites follow the profile's watch folder - only those a save affects: the saved file's project is theirs or one they reference (`<ProjectReference>`, directly or not), and the log says why (`Orders.Tests (references Orders.Core, which changed)`); a file no project owns, such as `Directory.Build.props`, runs them all. npm and Nx suites follow their own folder, and a Python, Go, Rust or command app's its `watch` files there. A running suite is never cancelled - a save during its run runs it again after - and a suite runs at most every 1.5 s. The header and the panel show `◉ WATCH 2`, and while a save waits a capsule (`▰▰▰▱▱▱▱▱`) that drains over the 400 ms (`rerun in 0.3s` with reduced motion); a suite the watch queues gets one sweep across its row; `s` drops what a save was about to run but keeps the watch. For this session only: lazyrunner never runs tests by itself when it opens. For a new test, `l`, pick it, `w`: the suite watches only that test - a save runs just it - and its row says `pinned: <test>`; `w` on it again stops, `w` on the suite (or `W`) watches all of it again. A pinned test that's gone after a rename stops being watched, with a line in the log. A watched suite (or its pinned test) that turns red or green again gets a desktop notification - the change is what's worth one; a run that stays the same colour notifies nothing.

`l` opens the selected suite's tests (the failed first, then the skipped and the passed) to pick one: `j` `k` choose,
the right side shows its message and stack, `r` runs just that test (its result joins the suite's), `c` every test in
its class (a Rust test's module), in one run (`--filter FullyQualifiedName~Shop.Tests.CartTests.` for .NET, a name prefix for jest and vitest;
`run_tests` takes a `class`, or a namespace, the same way), `y` copies it,
`h` goes back to the suites. A click picks a test, a double click runs it. The
last results are kept, so they're still there after a restart, and each suite's time shows in `D`. The panel's
status line sums them up - `⚗ ✓438 ✗13` (red when something failed), `⚗ testing 6 +10 queued` while they run - and a
click on it opens `T`.

## Problems (`E`)

`E` lists every app's errors and warnings, grouped as an editor's Problems panel groups them. An entry - a red or amber
line and the indented lines under it, a .NET `fail:` with its message and stack, a compiler error - is one occurrence;
entries alike but for what changes every time (ids, times, ports, numbers) are one problem, by the same shape `Alt+d`
compares runs with. Each row: how many times (it rolls up, and pulses as it rises), the apps (`Orders ×38 · Billing
×1`), when last, `new` when its app's last run didn't have it, `fixed?` once every app it happened in has started again
and it hasn't come back, and its message - errors first. The picked one's details: its message, how often and since
when, a chart of when it happened this session, and an occurrence's lines, their stack frames links - and when it was
first seen soon after its app (re)started, that (`↳ first seen 3s after Orders restarted`). Each row has a sparkline of
when too, and a red or amber edge. What keeps projects from linting - a missing plugin, no `node_modules` - is said above the
list, each cause once with how many projects it stops; `I` opens Lint.

`j` `k` pick one, `Enter` jumps to its occurrence in its column (a jump: `Ctrl+O` comes back), `n` `N` step through its
occurrences, `s` sorts by count, latest or first seen, `/` filters (`Esc` drops the filter, then closes), `v` shows errors only, `y` copies it as Markdown -
its message, count, apps and lines. `m` mutes the picked problem for the session - off the list and the chip, the
header counting them - and `u` shows the muted ones, dim; `a` groups them by app, each app's header folding its group
(`Enter` or `Space` on it, a click, `z` all of them). It counts what the columns still
have. A new problem while it's closed puts an `E`
chip in the panel's header (`E 2 new problems`), which opens it on the first of them; a new one while it's open drops
in with a flash, and a `fixed?` one sorts last and dims.

## Durations (`D`)

Every build, app start, `npm ci`, test suite and lint is timed and kept (the last 40 of each) in `history.json` in the project's state
folder. `D` shows them full screen, grouped:

| Column | Meaning |
|---|---|
| bars | One bar per run, scaled to the item's slowest; red = it failed |
| last | The latest run (red when it failed) |
| usual | Median of the up to 10 successful runs before it (once there are 3) |
| ▲ / ▼ | The latest run 15% (and a second) or more slower (red) / faster (green) than usual; `≈` closer; nothing after a failed run |

When a run finishes notably off its usual, its log line says so, e.g.
`✓ Orders built in 52s (41 projects) · 37% slower than usual (38s)`. A cancelled build or `npm ci` isn't recorded. A
project's lint is timed when all of it linted - not some files, a fix or what Nx replayed from its cache - and finding
errors doesn't make it a failed run. An unreadable `history.json` is kept as `history.json.bad` and a new one starts.
`j` `k` pick an item (`g` `G` the first and the last, a click too), `/` filters the items by name, `y` copies the
picked row, `Esc` / `q` / `D` close. The picked item's details
sit beside the table (under it on a narrow terminal): its last and usual, its runs as a taller chart that grows in as
it's picked - the last run bright, a failed one red - and each run listed, newest first: when, how long, and whether it
failed. The header names the item that slowed down most.

Each group's title folds it, for a long list like **Projects built**: `▾ Projects built (96)` open, `▸` folded. `Enter`
or `Space` on a title, a click on it, or `Space` on one of its items folds the group (or unfolds it), and its rows slide
shut; `z` folds every group, or opens them all. A folded title still says how many of its items got slower and how many
failed; picked, its details list its slowest last runs. The groups stay folded while lazyrunner runs, also when `D`
opens again.

## Foldable groups

Wherever a list is split into groups under headers, a header folds its group away - the same everywhere:

| Where | Its headers |
|---|---|
| Problems (`E`), by app (`a`) | each app |
| Tests (`T`) | Backend, Frontend and each app |
| Durations (`D`) | Builds, Projects built, Starts, npm ci, Test suites, Lint, Tasks… |
| Requests (`H`), the spec tab | each app, and its tags (with "in the log, not in the document") |
| Marks (`'`) | Bookmarks, This run's marks |
| Servers and secrets.json (`a` on the database screen) | each server |

`Enter` or `Space` on a header, or a click on it, folds its group or unfolds it (on the tests, `r` and a double click
still run a side's or an app's suites), and `z` folds every group of the screen, or opens them all again. A header
shows `▾` open and `▸` folded, and folded says how much it hides (`▸ ORDERS · 3`). `j` `k` never land in a folded
group: they step onto its header and past it. The folds are kept per screen while lazyrunner runs, also when it opens
again. The triangle turns, the rows fold up or unfold down and the count fades in (not with reduced motion). The
database screen's Sources section already opens and closes its servers with `Enter`. Folding is only what you see:
an agent's tools still read the whole list (`get_screen` shows the screen as it is).

## Lint

`I` shows what lint found (#125), a screen beside the audit and the tests. The Projects tab has a row per project that lints - a spinner while it lints, its
errors, warnings and how many `--fix` clears, `clean`, or `can't lint` and why - and when it last linted; `Tab` the
Rules tab: each rule with its findings across the projects, the most first. `Enter` lists the picked project's or rule's
findings, by file and line (a project that can't lint: its setup errors with their hints), and `o` opens the picked one
in your editor at its line and column. `r` lints the picked project, `R` every one, and `c` those with a file changed
since the default branch - committed on this branch or not yet. `/` filters the rows and `y` copies the picked one. `f` fixes the picked project (ESLint's `--fix`), `s`
suppresses its errors - on the Rules tab the picked rule's, in every project - and `p` prunes the suppressions it no longer
needs (see below), each after a yes that says what it changes. Suppressed errors are counted apart and listed last,
dimmed; `stale` marks a project or finding whose file changed since it was linted. Following an agent, its lint calls
open the view on the project they name - its findings when it reads them.

An agent lints through lazyrunner too (#125): `run_lint` runs ESLint on every npm app that lints (.NET: below), on one app (`app`),
or on some of its projects (`project`, a name or a list), one project after another in one run that takes a slot at
the run gate like a build. An Nx workspace's projects with a `lint` target run through it - `nx run <project>:lint` with
ESLint's JSON formatter, so the executor keeps its handling of the config - an Angular workspace's projects whose lint
builder is `@angular-eslint/builder` through `ng lint <project>` the same way (a project without that target doesn't lint, as with Nx), and any other npm app without Nx runs ESLint itself
on its folder (with `ESLINT_USE_FLAT_CONFIG=false` when it's ESLint 9 or later with only `.eslintrc` files, said in the
result). A project whose Nx run came from the cache without its results lints again without it; `skip_cache: true`
skips the cache from the start. Each project's result lands in the log as one line, and is kept for the next session.

`files` (paths from the repo, or absolute) lints just those files, each in the project whose folder it's deepest in,
through the same target (`--lintFilePatterns`) or ESLint: what they find replaces what those files had in the
project's last result, and the rest of it stays, with a note saying so. A file no project owns, one its linter doesn't read
(ESLint `.js`, `.ts`, `.jsx`, `.tsx`, `.vue`, `.html` and their kin, .NET `.cs` and `.vb`) or one that isn't there is left out and named in the
answer. `affected: true` lints the projects with a file changed since `base` - the default branch (`origin/main`)
unless named - up to `head`, or, without one, the working tree, uncommitted changes and new files included. A project
counts as changed when one of its own files did; what imports it doesn't.

A .NET app lints when there's an `.editorconfig` beside its project or in a folder above it, in the repo: with
`dotnet format --verify-no-changes` on the solution it's in - one project here, named after the solution, however many of
your apps it holds - or on its project alone without one. Its findings are what `dotnet format` would change: formatting
(`WHITESPACE` and the like), code style (`IDE…`) and the analyzer rules the `.editorconfig` turns on. The check fails on
any of them, so each is an error here, whatever its severity there. Loading a solution takes a while, so of a .NET
solution `affected`, and `c` in the view, lint only the changed files - those in its projects' folders, wherever they are.
More files than one `dotnet format` takes (a few hundred) lint the whole solution, said in the log, and aren't fixed. When
a project doesn't load well, a note says some of it may not have been checked. A fix runs `dotnet format` and then checks again:
the result is what it couldn't fix. `dotnet format` has no suppressions file, so `suppress` keeps a .NET baseline of lazyrunner's
own, with the same counts, in this checkout's state - each worktree has its own, and CI doesn't know it.

The profile says what lints where lazyrunner shouldn't work it out. An app's `"lint"` is `false` to leave it out, or its
own command and variables; a command app, which lazyrunner doesn't lint by itself, lints with a `run`. A solution lints until each of its apps is `false` or has a `run`. The profile's
top-level `"lint"` names folders that aren't apps - an end-to-end test project - each a project like the others, by its
key:

```json
"apps": [
  { "key": "shop", "type": "npm", "lint": { "run": "npm run lint -- --format json", "env": { "CI": "true" } }, ... },
  { "key": "docs", "type": "npm", "lint": false, ... }
],
"lint": [{ "key": "e2e", "dir": "tests/e2e" }]
```

Without a `run`, a folder lints with ESLint itself, from its node_modules or a parent folder's, and does all the rest of
this section. A `run` that asks for ESLint's JSON (`--format json`) is told where to write it (`--output-file` is added
to its end, and `--fix` for a fix), so its findings come back too; any other only passes or fails. A `run` always lints
all it lints: with `files`, its files are left out and named.

`fix: true` runs ESLint's `--fix` first; what's left is the result, which names the files it changed. `suppress` -
`"all"`, or a list of rules - makes the errors there are now a baseline, in ESLint's own `eslint-suppressions.json` in
the folder ESLint runs in (an Nx workspace's root): how many errors of each rule each file may have. Commit it, and only
new errors count. A file with one more error of a rule than it's allowed has all of them count again, as ESLint can't
tell which is new; warnings are never suppressed. `prune_suppressions: true` drops what's allowed but gone - a run that
finds some says so in the project's notes. All three need `confirm: true`: without it the answer says what would change -
the projects, how many findings by the last run, the files with uncommitted changes a fix may rewrite, and that a dev
server or `restartOnCodeChange` watching them rebuilds. They take `project`, `files` and `affected` like any run.

lazyrunner reads and writes that file itself, so an Nx project and an ESLint older than 9.24 (the first whose command
line reads it) get the same answer. Nx's lint executor doesn't read it: with @nx/eslint 22.7 `nx lint` reports the
suppressed errors too, and its `suppressAll` option fails with "Unknown options"; `ng lint` reads it only with its
builder's `applySuppressions` on. A CI gate on new errors has to run
ESLint itself from the same folder (`eslint .`, with `ESLINT_USE_FLAT_CONFIG=false` for `.eslintrc` files); it then
also fails on suppressions that need pruning, unless it has `--pass-on-unpruned-suppressions`.

`get_lint_results` answers what the last runs found: each project's status (`passed`, `failed`, `setup_error`,
`not_run`), errors (`new` and `suppressed` apart), warnings and how many `--fix` clears, the rules' tallies with how many projects each is in, and the
setup errors - each once, with the projects it kept from linting, the output line it came from and a hint: a lint
executor that isn't installed (`@nx/linter:eslint` names `@nx/eslint:lint`), a plugin or shared config the ESLint config
loads that isn't installed (naming the config file), ESLint 9 with no flat config, no `node_modules`, a file outside
every tsconfig its `parserOptions.project` lists. With `project`, `file` (a path or part of one), `rule`, `errors_only`,
`new_only` or `fixable` it lists the findings - file from the repo, line, column, rule, message, fixable, suppressed,
stale (its file changed since) - errors first, 200 at a time (`limit`, `offset`, `next_offset`), while the tallies count them all; `group_by` `rule`, `file` or `project` answers
the counts that way instead. `wait` for `lint_done` waits for the run; `get_status` says what the last results found
under `lint`, and how the caller's own run went under `mine`. `stop_lint` stops it.

## Agents (MCP)

`lazyrunner mcp` is an MCP server for an agent such as Claude Code. The agent reads and drives the lazyrunner you have
open, and you watch it happen there: each of its actions shows in the log, as `▸ claude-code · shop: build Orders`.
Register it once:

```bash
claude mcp add --scope user lazyrunner -- lazyrunner mcp
```

| Tool | What it does |
|------|--------------|
| `get_status` | Each app's kind, a command app's language (`python`), its state, port, url and error count, and its environment overrides (secrets masked); a .NET app's `runtime` - its latest second's GC, heap, thread pool, exceptions and lock contentions, or why it can't be read; what's busy; the test totals; the settings; what's on screen; `seq`, the address of the project's Seq and whether it answers, when it runs one |
| `get_logs` | An app's output as one text, each line after its number: `since` (only what's new), `limit`, `grep`, `errors_only`; `parsed` gives its log entries instead of its lines, one a line after its first line's number - level, time, category, message, an EF Core command's time and SQL, an exception's frame count, a repeat's `×12`. A line you bookmarked starts `[bookmark: <name>]` |
| `get_events` | The structured events the apps sent, each with its properties (`"logs": "lazyrunner"`), the newest `limit`: by `app`, `level` and up, `minutes`, `since`, a `filter` as in `V` (`StatusCode=500 SourceContext~Orders`), and one request's - `request` (its id from `get_requests`) or `request_id` - with those of the apps it called |
| `get_errors` | An app's last error with its stack (a failed build's errors, with full paths), or every error or warning - a frontend's browser errors among them (`browser ✗ ...`) |
| `get_requests` | The requests the apps served (`ms` is null when an access line has no time): newest or slowest first, `since`, one app, errors only, a path, one endpoint - or summed up per endpoint (p50, p95, max); N+1s marked |
| `get_request` | One request in full: what it sent and returned, its endpoint's times, the log lines and database commands it caused, the query it repeated (an N+1), and its waterfall - each command and call where it ran, the exception's moment, the time in the app itself, from its OpenTelemetry trace when its app sends one (nested, the critical path marked); with `baseline`, another request's id, the two compared row against row |
| `replay_request` | A request from `get_requests` sent again to its app on localhost - on the app's own port, over https when the app served it so - with the `headers` (an `Authorization` you give it) and `body` the app's log doesn't keep; answers with the new request's id, status and time, what differs from the first, and what was sent, secret headers masked. Anything but a GET, HEAD or OPTIONS repeats its writes: after `"confirm": true` |
| `compare` | A request from `get_requests` answered by this worktree's app and by another worktree's (`with`, needed when several have a lazyrunner open): whether they answer the same, each one's status and time, and where they differ (40 at most), what differs every time only counted; `headers` and `body` as in `replay_request`. Anything but a GET, HEAD or OPTIONS writes in both: after `"confirm": true`. With `"endpoints": true` instead of an `id`: every GET endpoint requested in this run, those that differ listed the worst first (40 at most), each with the `id` to compare in full; the other methods' are named, not sent. With a `suite` from `list_tests` instead of an `id`: the suite run in both, and the tests that pass in one only, are in one only or got much slower (40 of each at most) |
| `burst` | A request from `get_requests` sent `requests` times (200) or for `seconds`, `at_once` (10) together, after a `ramp_up`: p50, p95, p99, answers a second, errors by status, the app's CPU and memory, and `compared` - faster or slower than the endpoint's last burst, the user's baseline and, with `with`, another worktree's app; `headers` and `body` as in `replay_request`. At most 10 000 requests or 60 s. Anything but a GET or HEAD: after `"confirm": true` |
| `get_screen` | The screen as you see it, as text - for what the other tools don't show |
| `start_apps`, `stop_apps`, `restart_apps`, `build` | An app, or every app |
| `wait` | Until `ready`, `build_done`, `tests_done`, `lint_done`, `migrations_checked`, `task_done`, `profile_done` or `pull_done` (10 minutes at most), then how it went; or for the next `request` (narrowed as in `get_requests`) or `error` (in any app, or `app`) to come, then which - its id for `get_request`, its lines; or `runtime_alert`: until a .NET app (any, or `app`) has a runtime alert not acknowledged - starvation, time in GC, heap growth, exceptions - then which |
| `list_tests`, `get_test_results`, `run_tests`, `stop_tests` | The tests view's suites and results, each failure's likely cause, one test's history with the code each run used, what a change affects, and each suite's code coverage and its change; run all, a suite, its failed tests, one test, one class or namespace, or the affected suites |
| `run_lint`, `get_lint_results`, `stop_lint` | ESLint (`dotnet format` for .NET) on every app that lints, an app, some of its Nx or Angular projects, some files or what changed since a branch, with `fix`, `suppress` or `prune_suppressions` once confirmed; what it found per project and per rule, setup errors with hints, the findings filtered and paged (see Lint) |
| `get_migrations`, `check_migrations` | The migrations view's contexts (DbContexts, Alembic's, Django's) as last checked; check one, or all, against the database |
| `get_view` | A read-only view, by `view`: `changelog` (what the newest versions changed, and the version that runs; `count`), `durations` (builds, starts, installs, test suites and tasks - each one's last runs, its usual time and how the last compares; `kind`), `ports` (each app's port, who holds it - PID, name, command line - and for how long, its last minute, and the ranges Windows reserved), `audit` (the last scans: each app's outdated and vulnerable packages, their advisories and the command that fixes each; it doesn't scan), `checks` (the startup checks as the last checklist left them; `rerun` runs them again), `snapshot` (this run as `, A v`'s snapshot holds it, masked), `settings` (every setting and profile field: its value, where it comes from, what it overrides, its default, and the profile's pending changes), `worktrees` (each worktree of the repo - its folder, branch, changed files, ahead of and behind its upstream, last commit and size, the one lazyrunner runs marked `here` - and the free space on its volume; read in the background, so `reading` says the figures are still coming), `branches` (each branch - where it's checked out, ahead of and behind the default branch, its upstream, last commit, and its open pull request's number, state, checks and URL through `gh`; `pull_requests` says why there are none), `jobs` (the background jobs, as `Alt+j` shows them: the apps that run Hangfire and their dashboards, the recurring jobs, the jobs processing, failed and scheduled, the queues and the servers; `reading` says a read is under way) or `heatmap` (each endpoint's p95 - or, by `kind`, its `errors` rate or `count` - over the last 60 columns of `seconds` each (10), as a matrix, with the restarts, builds, switches and alerts of that time; the 40 worst endpoints, of how many) |
| `get_stack` | The stack map: which app calls which (seen and declared), each edge's calls, p95 and failures over the last minute, the apps that use the database, and the newest failed calls |
| `profile_app` | Samples a running .NET app's CPU (dotnet-trace) or an npm app's (Node's inspector) for 10 s, or `seconds`, and keeps the capture; `wait` for `profile_done` |
| `get_profile` | An app's newest CPU capture: its time on the CPU, the top frames by self time, the split by namespace, and how each top frame changed since the capture before |
| `get_health` | The Health tab: each app's p95, 5xx rate, memory, CPU and memory growth - and a .NET app's thread pool, time in GC, heap growth and exceptions - against its targets, its breaches and how long each has lasted, and the alerts; `get_status` lists the alerts too |
| `get_build` | A .NET, Rust or Java app's build as a map: each project's state, its own time against its usual, and the critical path - the running build, else the last |
| `get_dependencies` | The code map: the apps and their projects, every project with its language, how many it depends on and how many use it, the cycles and the links a rule doesn't allow; or for one app, project, namespace, package, folder, module, component or source file, what it depends on and what uses it, each with its depth and the way to it, its own parts, the rules it breaks and what only Nx links it to |
| `get_timeline` | The timeline: every app's output in the order it came, each line with how long ago and its app; one app, `grep`, errors only |
| `get_start_sheet` | An app's start sheet: its command line (or launch profile, or profile fields) and its environment, each variable with where it comes from - secrets masked |
| `get_marks` | The lines you marked (`m`), each with its app and line number - what you want the agent to look at - and your bookmarks, each with its name, note, line and its line number when it found it this run |
| `list_actions` | Everything lazyrunner can do: every action as the palette lists it (its key, whether it runs while an app builds, whether it needs `confirm`) and every setting with its state - for what no other tool does |
| `run_action` | Any action by its key, on an app, as your key would; `jobs-trigger` and `jobs-requeue` with a job's `id` trigger a recurring background job or requeue a failed one through the app's Hangfire dashboard, after `"confirm": true` |
| `press_keys` | Keys as the key reference names them (`"g g"`, `"Ctrl+o"`, `"Esc"`), for what no tool covers; answers with the screen after. It waits while you type in a prompt |
| `switch_database`, `install_packages`, `apply_migrations`, `kill_port_holder` | The database by name, `npm ci` / `npm install`, a context's pending migrations or one to move to, what holds a needed port |
| `set_setting` | Any setting by its key (`frameRate`, `apps.orders.enabled`), typed and checked as the settings editor checks it, saved for `scope` `global` (every project) or `project` (this one) - where it's set now when left out; `on` still flips a switch. `scope` `profile`: a change to the profile, never written by the agent - it waits in the settings editor's bar for you to look at and save |
| `open_in_editor` | A file of the repo at a line in your editor, as `O` does - to show you the code it's talking about; after `"confirm": true` |
| `save_point`, `rewind`, `database_changes` | A save point of a database (a snapshot, or a backup); a rewind to one (with `confirm`); what changed since one, table by table - rows then and now, and the small tables changed in place |
| `query_database` | One read-only `SELECT` (`sql`) against the database in use or `database`: its columns, its rows (each an array of values in the columns' order, numbers as numbers), `count`, `more` when there were over `max_rows` (100; 1000 at most) and how long it took - or the SQL error. Pairs with `save_point` and `database_changes`: checking data is the most common side trip while debugging |
| `database` | Database work that drops nothing, by `op`: `add` a connection string to secrets.json as `n` on the database screen does - a copy of one there (`from`; the one in use when left out) with another database (`name`), not in use yet, or with `switch` (and `confirm`) the one in use; `copy` a database to a new one beside it; `backup` it to a `.bak`; `export` it to a `.bacpac`; `import` a file as a new database; `pull` a copy of `source` (a `databaseSources` one, with `database` for a whole server's; the last one when left out) as a new database and switch to it (with `confirm`) - refused while its password isn't kept, since only you type it: pull once from lazyrunner first; `export` and `import` with a `source` (and `database`) take a source's database - only its `.bacpac`, or a new database not switched to; `sources`: the sources, the links and, with `source`, its databases as last listed; `update` a linked `database` from its twin (with `confirm`); `link` a local `database` to `source`'s `remote`; `sync`: every server the connection strings name next to secrets.json, as `a` shows it - whether each answers (a quick TCP check) and, per database, `both`, `only_on_server` or `gone` - and with `apply` (`add`, `remove` or `both`, with `confirm`) makes secrets.json match as `+`, `-` and `r` do, never taking out the one in use; `files`: the files, the databases' sizes, the job running and the pull's steps - no connection string or password, ever. An agent never adds a source or types a password |
| `drop_database` | A database dropped (with `confirm`; never the one in use) |
| `set_log_level` | One of a running .NET app's log categories (`category`; `Default` too) at `level` for `minutes` (10; 120 at most), live through its user secrets - no restart; back by itself when its time is up, when the app stops or starts again and when lazyrunner quits. `"level": "reset"` puts it back now (all of the app's without `category`) |

An agent can turn up one of a .NET app's log categories for a while - `Microsoft.EntityFrameworkCore.Database.Command`
at `Debug` to see its SQL, say - without editing appsettings or restarting it (`set_log_level`): lazyrunner writes
`Logging:LogLevel:<category>` into the app's user secrets, which ASP.NET Core reads again as they change (in
Development, where it reads them at all), comments and the rest of the file left as they are. It goes back by itself
when its time is up, when the app stops, exits or starts again, and when lazyrunner quits: the setting taken out
again, or its old value back - and only while the file still says what lazyrunner wrote, so a value you changed
meanwhile stays. While one lasts, `live-log-levels.json` in the project's state folder says what to put back, so what
a crash left goes back when lazyrunner opens next. The column's title says `± log Debug 9m` meanwhile, `get_status`
lists them, and the log says when each is set - `▸ claude-code · shop: Orders logs ... at Debug for 10 min` - and when it's
back. A category the app's command line sets (lazyrunner's own `--Logging` arguments, an `Alt+l` level, the profile's
`args`) wins over its user secrets, so it's refused; pick a narrower one. An app that logs through Serilog (its
project or appsettings name it) gets `Serilog:MinimumLevel:Override:<category>` too, which Serilog reads live only
when it was set up to reload its configuration - else it takes a restart, which ends it.

The tools merged in 1.110.0 answer with what they are now - `get_ports is now get_view with view "ports"` - so an
older permission rule says what to change.

What can't be undone or takes something away from you - quitting, killing a port's holder, reverting a migration,
rewinding or dropping a database, switching the database, sending a request that writes again, clearing the output, reopening lazyrunner, the git tool over the screen, opening a file in your
editor - needs
`"confirm": true`, and the agent is told to ask you first.

**Follow mode** (`F`) lets you watch it work: the screen goes where the agent looks - the column whose output it reads,
scrolled to the lines it read; the requests view with its filters, also while it waits for your request; the tests view on its suite; the migrations view;
the database screen on the connection string it adds or switches to;
the stack map, the code map, the ports, the audit, the durations, the timeline, an app's start sheet, your marks or the
changelog, whichever it reads - and outlines what it read for a few seconds. When it asks you first (switching the
database, reverting a migration), the screen already shows what it asks about. The agent is told to work through
lazyrunner's tools rather than by hand - `database` with `add` rather than editing secrets.json - so you see it. Your keys rest meanwhile (all but `F`, and
`Ctrl+C`; the mouse too) - its `F` pulses, and a key you press shakes the keys row and flashes it purple - the header
says whom you follow, and the keys row tells its last calls in words. `F` again
gives you the keys back and puts the screen back as it was; the places the agent took you stay in the jump list
(`Ctrl+O`); `F` once more follows again, on the screen the agent is at. With `followAgent` (`, F`, on by default) an
agent's call starts following - not again while that agent works, once you've taken the keys back - and while the
terminal is in the background (minimized, or behind another window: the terminal says when it loses the focus), a
desktop notification says the agent is at work and what it did first; once you've been back, the next time you're
away says so again.

It asks the lazyrunner open for its folder - with one per worktree, the one whose checkout holds the folder the agent
works in (the deepest, for a worktree inside the repo), found again on every call, so it follows one that opens,
closes or switches. With none for its folder, it gets one of its own (below). In a folder of no project lazyrunner
knows, with only one open it asks that one; with several, the tools say which are open. It acts only in the checkout
lazyrunner runs (or a folder in it). Restart on code change ignores files saved in another checkout inside it (such as a
Claude Code worktree in `.claude/worktrees`). Its actions follow the keys' rules while an app builds. Applying
or rolling back migrations, switching the database and killing what holds a port stay yours. When lazyrunner isn't
open, the tools say so; open it and the agent carries on. Run lazyrunner and the agent at the same level: Windows
doesn't let an agent that isn't elevated drive a lazyrunner opened with "Run as administrator". After an update, restart lazyrunner (`q`, then
`lazyrunner`) so it speaks the same version as `lazyrunner mcp`. To let Claude Code read without asking each time,
allow `mcp__lazyrunner__get_status`, `mcp__lazyrunner__get_logs`, `mcp__lazyrunner__get_errors`,
`mcp__lazyrunner__get_screen`, `mcp__lazyrunner__get_requests`, `mcp__lazyrunner__get_request`,
`mcp__lazyrunner__list_tests`, `mcp__lazyrunner__get_test_results`,
`mcp__lazyrunner__get_migrations`, `mcp__lazyrunner__get_view`,
`mcp__lazyrunner__get_stack`, `mcp__lazyrunner__get_dependencies` and `mcp__lazyrunner__wait` in its
permissions.

### An agent's own lazyrunner

Agents working in parallel, each in a worktree of its own, each get a lazyrunner of their own. Every tool takes `wt`,
the folder the agent works in, for an agent whose MCP server started elsewhere (Claude Code starts it where the session
started; a subagent in a worktree passes `wt`); without it, the call goes by where the server started. The call goes to
the lazyrunner that runs that folder's checkout.

When none runs it, the folder is in a project lazyrunner has a profile for, and no older lazyrunner answers, the agent
gets a **headless** lazyrunner: no terminal and no screen of its own, the same apps, builds, tests, log and tools,
registered like any other (`Alt+w` shows it), and the call that needed it waits for it to open (30 s at most) and is
answered there. An open lazyrunner in a terminal starts it when there is one, so it lives on its own; else the MCP
server starts it, out of the agent's job where Windows lets it (it lives on its own too), or, where it can't leave
the job, as part of the agent's session: it ends with the session (`get_status` says `"lifetime": "session"`). A
profile that isn't trusted yet isn't run for an agent: the tools answer `needs_trust` - you open lazyrunner in that
folder once and trust it.

A headless lazyrunner doesn't restart apps on code changes (the agent builds when it means to). It stops its apps and
quits by itself after `headlessIdleMinutes` (10 unless you set it) without an agent's call, at once when its folder is
gone or its worktree is pruned, and when you run `lazyrunner release` in its folder (or `lazyrunner release <dir>`).
`release` doesn't close a lazyrunner open in a terminal: it says which one (its PID), to close there. It exits 0 when
released, 1 when refused and 3 when no lazyrunner is open for the folder. Run `lazyrunner` in a headless one's
worktree, or `Enter` on its row in `Alt+w`, and you take it over with its apps running (Worktrees, above).

The log names each call's agent by its client, its worktree's folder and, when it has one, its own name, which the
`LAZYRUNNER_AGENT` environment variable of its MCP server gives: `▸ claude-code · fix-login · reviewer: build Orders`.
A `confirm` token works only for the agent it was given to. `get_status` says which lazyrunner answered - `instance`:
the worktree's folder, its checkout, its branch, `headless`, and `lifetime` (`interactive`, `detached` or `session`) -
and so does every refusal: `busy: Orders is building (answered by the lazyrunner of fix-login - C:\work\shop-fix-login,
branch fix/login, headless, detached)`.

### Agents together

Several agents can share one worktree, and several worktrees one machine.

- **The run gate.** Builds, test runs and lint runs take a slot before they start, counted over every lazyrunner open on the
  machine: `parallelRuns` (2 unless you set it) at once. One more waits: its column says `queued behind fix-login
  (claude-code · reviewer): build Orders` with a slowly breathing dot, the log says so once, and it starts as a slot
  frees - checked twice a second while something waits - a bright pulse running along its column's top rule as the
  build's spinner takes over. Your own builds go ahead of the agents' in your lazyrunner, but wait at the gate like any
  other. A slot goes back when its build or run ends, fails or is cancelled (`S` cancels a queued one too), and when
  lazyrunner quits or hands over; a lazyrunner that died loses its slots as its process is found gone. An agent's
  `build` or `run_tests` answers `queued` with who is ahead, and `wait` waits through the queue.
- **The leader.** Follow mode follows one agent at a time: the first to call once it's on, or the one whose screen `F`
  showed. The other agents' calls never move the screen, take your keys or open views - they still run, and the log
  names who made each. While following, `F` hands the lead to the next agent that called in the last 10 minutes, its
  name rolling into the follow chip; once each has led, `F` gives your keys back.
- **Results per agent.** Each test run, build and replayed request is recorded with who started it - the agent, or
  `you`. `get_test_results` answers the caller's own latest run (`"run": "mine"`, the default), else the latest
  anyone made, saying so; `"run": "latest"` or a run's id (as `run_tests` answers it) asks for another, and `"who"`
  for another agent's (`"you"`: yours). A run that a later one replaced answers as it ended. `wait` for `build_done`
  or `tests_done` waits for the caller's own build or run when it started one; `get_status` says how its own are doing
  under `mine`.
- **The chips.** The panel's header has a chip for each agent that called in the last 10 minutes - its name
  (`claude-code · reviewer`), in a colour of its own, and its last op, its dot pulsing while a build or test run of
  its own runs - three at most, then `+2`. A new one slides in, each call flashes its chip, and a quiet one fades out.
  A click on a chip, or `Enter` with the pointer on it, shows that agent's last 20 calls with their times and results.
- **The memory floor.** Before every app starts (`U`, or an agent's `start` of all), lazyrunner adds up what the apps
  about to start needed at their peak in their last run (as Health sampled them; an app never sampled counts as
  nothing) and sets it against the memory free. When what would be left falls below `memoryFloorGb` (2 unless you set
  it), you're asked first, over a bar of the machine's memory with the floor marked, the stack's part growing towards
  it; an agent gets `low_memory` with the same numbers and can pass `"confirm": true`.

## Scripts

The open lazyrunner listens on a local control channel - a named pipe on Windows (`\\.\pipe\lazyrunner-ctl-<id>`), a
Unix socket elsewhere, never the network - one JSON object a line each way. `lazyrunner mcp` talks to it, and so can
your own scripts, with the requests an agent sends: `{"agent": {"v": 1, "op": "status", "args": {}, "client":
"my-script"}}` answers `{"ok": true, "result": {...}}`, or `{"ok": false, "code": "busy", "error": "..."}`. The ops
are the MCP tools' (`status`, `logs`, `timeline`, `requests`, `actions`, `run_action`...), and an action is done only
from a `"repo"` lazyrunner runs, as for an agent. A script that only reads in the background, like a dashboard, adds
`"follow": false` beside `"op"`: the screen then doesn't follow its calls (an agent's it does, so you see what it reads).

**`watch`** keeps the connection open: after its answer, one line comes for each thing that happens, until you close
it. `"args": {"events": ["app", "build", "tests", "log", "requests", "branch"], "min_level": "info"}` picks what
(everything when left out; output lines from `min_level` up). First comes the state of what you watch, then each
change:

```json
{"type": "app", "key": "orders", "name": "Orders", "status": "running", "up": true, "building": false, "port": 5000, "errors": 0}
{"type": "build", "state": "failed", "app": "orders", "name": "Orders", "duration_ms": 8400, "errors": 2, "first_error": {"file": "Orders.cs", "line": 42, "text": "error CS1002: ; expected"}}
{"type": "tests", "state": "done", "passed": 40, "failed": 2, "skipped": 0, "did_not_run": 0, "failing": ["OrderTests.Totals"]}
{"type": "log", "app": "orders", "level": "error", "text": "fail: Order 9 was not found", "at": 1764849600000}
{"type": "request", "app": "orders", "method": "GET", "path": "/api/orders/9", "status": 404, "ms": 12}
{"type": "branch", "branch": "fix/1234-totals", "ticket": 1234}
{"type": "bye"}
```

A build is `started`, `passed`, `failed` or `cancelled`; the tests `running`, `done` or `not_run`; an output line
comes without its colours, and blank ones don't come; `ticket` is the branch name's first number of 3 to 9 digits.
`bye` comes when lazyrunner quits. Following (`F`) doesn't start for a watch.

**`timeline`** with `"format": "json"` gives its lines as objects - `{"age_ms": 1500, "app": "orders", "level":
"error", "text": "fail: Order 9 was not found"}` - without their colours and leaving out blank ones; the level is
lazyrunner's own, as the columns colour the line. `min_level` (`debug`, `info`, `warn`, `error`) narrows either form.

**`summary`** is what a glance needs, for a dashboard that asks every few seconds (following doesn't start for it
either):

```json
{"apps": [{"key": "orders", "name": "Orders", "state": "up", "port": 5000, "errors": 0}],
 "tests": {"state": "done", "passed": 40, "failed": 2, "skipped": 0, "did_not_run": 0, "failing": ["OrderTests.Totals"], "last_run_at": "2026-12-04T10:15:00Z"},
 "build": {"state": "idle", "app": null, "last_result": "passed", "last_at": "2026-12-04T10:12:30Z"},
 "requests": {"count_5m": 120, "errors_5m": 1, "p95_ms": 85, "slowest": {"endpoint": "GET /api/orders/{id}", "ms": 240}},
 "migrations": {"pending": 0},
 "branch": "fix/1234-totals", "ticket": 1234}
```

An app is `up`, `starting`, `building`, `stopped` or `crashed`; a build `running` or `idle`; the requests are the last
5 minutes', `errors_5m` those that answered 500 or more; `pending` is `null` until the migrations are checked.

**`run_action`** with `"key": "run"` gets the apps going with one request, as a single button would: restarted when
any of them runs, else all started (refused with `busy` while an app builds). `list_actions` lists it, with no key to
press.

**`lazyrunner do <action> [--app key] [--confirm token] [--json]`** does the same from a script, a shortcut or a
button, in the checkout lazyrunner runs: `lazyrunner do run`. Without an action it lists them, each by its key (or id,
for one with no key). It prints what it did, or why not, and its exit code says which: `0` done, `1` refused, `3` no
lazyrunner open, `4` it needs confirming first. `--json` prints lazyrunner's answer as it came.

**Confirming:** what can't be undone (quitting, a port's holder killed, the database switched...) is refused with
`"code": "needs_confirm"`, a `"prompt"` that says what it would do, and a `"token"`. Ask the user, then send the same
request again with `"confirm": "<token>"` (`lazyrunner do q --confirm <token>`): it goes ahead once, within a
minute, and only for the request the token came with - anything else is refused with `bad_token`. `"confirm": true`
works as well, as it does for an agent.

Besides the agent's requests, `{"state": true}` answers how the screen is: the focused column (`focus`), `zoom`, the
box open (`overlay`)... Its `away` is the git tool's name while that has the terminal (`l`), else `null`: nothing is
drawn meanwhile. It doesn't say whether the user is away. No request brings lazyrunner's terminal tab to the front:
Windows Terminal can't be asked to focus the tab a given process runs in.

## npm apps

Which script an npm app runs is decided on every start from its `package.json` (the profile's variants), so a branch
can use a dev server and another a watch build. npm apps start right away and compile while the .NET apps build.
Automatic restarts leave them alone, since `npm run` watches its own files - unless a branch needs another variant.
`i` installs packages in the background and asks how: `c` runs `npm ci` (a clean install of exactly what
`package-lock.json` says), `n` runs `npm install` (adds and updates packages to match `package.json`; the lock file may
change). Both stop the app first and start it again after, and pause the test suites that run from its folder. Once
you've installed from lazyrunner, it warns when `package-lock.json` changes.

**Browser errors** (`,` then `b`, `"browserErrors"`, on by default): what goes wrong in the frontend's pages shows in
its column - an uncaught error, an unhandled rejection, `console.error` - as `browser ✗ TypeError: Cannot read
properties of undefined (reading 'id')` with its stack and the page's path indented under it, in the error colour with
a globe. Each counts as an error wherever errors count: the column's error count, `get_errors`, `get_logs` with
`errors_only`, `wait` for an `error`, the Problems screen (`E`) and the rail. The Node hook lazyrunner loads into an npm
app (see Stack) adds `<script src="/__lazyrunner/console.js">` right after the `<head>` of each HTML page the browser
navigates to - the dev server is asked for it uncompressed; a page compressed anyway is left as it is - and answers that
script and its reports itself; the app never sees those two paths, and scripts, JSON, websockets, server-sent events
and everything else reach it as they came. The script sends only an error's message, its stack, its kind and the page's
address without its query or hash (they can hold tokens) - never cookies, storage or form data - and only to the dev
server that served the page; the same message again within 2 s is sent once more with how many times it came (`(again
×5)`), and past 20 reports in 10 s one line says how many more weren't sent. For now the stack points into the bundle
the browser ran, not the source (no source maps), and a dev server that serves https over HTTP/2 (`node:http2`, as Vite
does with `https` and no proxy) isn't covered. Turning it off or on applies from the frontend's next start.

## Command apps

`"type": "command"` runs any long-running command as a column, with what .NET and npm apps get, each optional:

```json
{ "key": "pricing", "name": "Pricing", "type": "command", "cwd": "services/pricing",
  "run": "uvicorn main:app --port {port}", "port": 8000, "install": "uv sync",
  "ready": { "line": "Uvicorn running on" }, "watch": ["**/*.py"],
  "errors": ["^ERROR", "Traceback"], "frames": "File \"(?P<file>[^\"]+)\", line (?P<line>\\d+)" }
```

- **`run`** is text split into arguments at spaces (a `"quoted part"` stays one) or a list of arguments - no shell. Its
  program is found on PATH, or by its path from `cwd` (`.venv/Scripts/python`, with Windows' extensions); a `.ps1`
  runs in PowerShell. `{port}` in it, in `build`, `install` and `env` is the app's `port`, which the ports view (`P`)
  and port conflicts see as they do the other apps'; `{host}` is the host its browser pages are on - `localhost`, or
  `wt1.localhost` in a worktree's [slot](#slots-ports-and-hosts-per-worktree).
- **`build`** runs before a start and on `b`, one build at a time with the .NET ones, and is skipped when nothing in
  `cwd` changed since its last good build (as git sees the folder). Its title shows a bar against its usual build
  time; cargo's `Compiling x` lines move it too, once a build has counted them.
- **`install`** is its `npm ci`: `i` runs it. **`setup`** runs before it while none of its `path` folders is there -
  `python -m venv .venv`, so pip installs into the project's own environment. **`installFrom`** names the files it
  installs from (`uv.lock`): when they change since lazyrunner's last install, the startup checklist's packages row
  and the panel say it's due, as they do for a `package-lock.json`.
- **`ready`** says when it counts as up: `{ "port": 8000 }`, a line of its output (`{ "line": "Uvicorn running on" }`,
  a regular expression) or a 2xx from a path on its port (`{ "http": "/health" }`); `"orPort": true` with a line
  makes it up at the line or once its port listens, whichever comes first. Without it, once its `port` listens, or
  once it has started when it has none. The line that made it up is outlined green in its column for a
  few seconds: what lazyrunner took as "up".
- **`watch`** globs name its code (from `cwd`; `**` any folders): with restart on code change, saving one restarts it,
  built first when it builds. Virtual environments, `node_modules`, `target`, `bin`, `obj` and caches never count.
- **`errors`** and **`warnings`** are regular expressions that colour and count its lines; **`frames`** turns its
  stack frames into links that open the editor at the line (`file`, `line` and `col` groups). Go's and Rust's
  `file.go:42` and `src/main.rs:42:5` are links without it. A library's frames - site-packages, Python's and Go's own
  sources, Go's module cache, the cargo registry - are dimmed, so the app's own stand out. Without an `"editor"`, a
  Python file opens in its folder rather than being run.
- **`path`** folders (from `cwd`, or from your home folder with `~/`) go first on PATH when they exist, and its
  programs are looked for there first; **`tools`** are shown in the startup checklist as capsules (`python 3.12.1 ·
  uv 0.5.1`), and one that's missing says how to get it (`winget install astral-sh.uv`).
- Stopping takes down its whole process tree (a reloader's children, `cargo run`'s binary). The startup checklist
  says whether its programs are found, with its language's icon - or, without Nerd Font icons, its chip (`py`, `go`,
  `rs`, `js`), which its title shows too (`■ py Pricing`).

## Python, Go, Rust and Java apps

`"type": "python"`, `"go"`, `"rust"` or `"java"` is a command app that knows its language: each field it leaves out is
filled in by what's in its folder, and every field above can still be set.

```json
{ "key": "pricing", "name": "Pricing", "type": "python", "cwd": "services/pricing",
  "run": "uvicorn main:app --port {port}", "port": 8000 }
```

It's short for `"type": "command"` with that language's **preset** (`"preset": "python"`), which works the same. For
Python:

- **Install**: `uv sync` with a `uv.lock` (or a `pyproject.toml` and uv on PATH), else `pip install -r requirements.txt`
  into a `.venv` it makes first (`python -m venv .venv`). Its `uv.lock`, `pyproject.toml` or `requirements.txt` is
  what it installs from, so the checklist says when an install is due.
- **Run**: `python manage.py runserver 127.0.0.1:{port}` for Django, else `python main.py` or `python app.py`.
- **Its `.venv`**: first on PATH (`path`), with `VIRTUAL_ENV` set - never an activation script - so `uvicorn` or
  `python` are the ones installed in it. `PYTHONUNBUFFERED=1`, so its output shows as it's printed.
- **Up** once it says it's serving (uvicorn's, Flask's, Django's line) or its port listens, whichever comes first.
- **Its code** is `**/*.py`; `ERROR`/`CRITICAL` lines and the exception line a traceback ends with (`ValueError: ...`)
  are errors - one per traceback, marked where it says what went wrong - and its stack frames
  (`File "app/api.py", line 12`) links; the startup checklist shows its Python's version (and uv's).

`"type": "go"` installs with `go mod download`, builds with `go build ./...` (before a start, skipped when nothing
changed) and runs `go run .` where there's a `main.go`; `*.go`, `go.mod` and `go.sum` are its code, and `panic:`,
`fatal error:` and `level=error` lines (slog's text or JSON) its errors. `"type": "rust"` builds with `cargo build`
and runs `cargo run` where there's a `src/main.rs`, with `RUST_BACKTRACE=1` so a panic says where; `*.rs` and its
`Cargo.toml`s are its code (not `Cargo.lock`, which a build may rewrite), and `error[E…]:`, `panicked at` and `ERROR`
lines its errors; `cargo` is looked for in `~/.cargo/bin` too. Their versions (`go version`, `cargo --version`) are
in the startup checklist.

`"type": "java"` builds, installs and runs a Maven or Gradle project - by its wrapper (`./mvnw`, `./gradlew`; their
`.cmd` and `.bat` on Windows) when it has one, else `mvn` or `gradle`: `compile` / `classes` before a start (skipped
when nothing changed), `dependency:go-offline` / `dependencies` for `i`, and as its run `spring-boot:run` / `bootRun`
for Spring Boot or `quarkus:dev` / `quarkusDev` for Quarkus, by the plugin its `pom.xml` or `build.gradle` names. It's
up at Spring's `Started ... in 3.2 seconds`, Quarkus' `Listening on`, or a server's `started on port`, else its port.
`src/**/*.java`, `*.kt` and the resources are its code - not for Quarkus, whose dev mode reloads by itself. An
exception's line (`java.lang.IllegalStateException: ...`), `ERROR` lines and Maven's `[ERROR]` are its errors; a frame
(`at com.shop.Pricing.quote(Pricing.java:42)`) links to the file by its package (`com/shop/Pricing.java`), and the
JDK's, Spring's, Quarkus' and other libraries' frames are dimmed. Kotlin services are covered the same way. The
checklist shows `java` (and `mvn` or `gradle` without a wrapper), and how to get one that's missing.

Anything set by hand wins (`env` merges, the app's own on top). Presets are data - `projects/presets/*.json` - and
you can add or replace them: a `presets` folder beside your profiles (`ruby.json`, for a command app's `"preset":
"ruby"`), or a profile's own `"presets"`.
An option holds by the files in the app's folder (`anyFile`), a program on PATH (`program`), or what a file says
(`anyFileContains`: `{ "pom.xml": "spring-boot-maven-plugin" }`).
`lazyrunner profile init` adds an app of its language's type for a folder that looks like one (a `pyproject.toml`,
`requirements.txt`, `manage.py`, `go.mod`, `Cargo.toml`, `pom.xml` or `build.gradle`), and `profile check` suggests the
type for a command app there without a preset - as does its start sheet (`x`, `e`), dimmed, until it's set.

Their requests show in `H` from their servers' access lines - "Requests" above says which servers, and what to switch on.

Their calls to the other apps and the database they use are in the stack map (`K`) - "Stack" above says which HTTP
clients and packages, and what turns a silent client's log on.

What depends on what in their code is in the code map (`K`, then `Tab`) - "Code map" above says what a project is in
each language, and what makes a link.

Migrations (`M`) are for a Python app's Alembic and Django; not for Go, Rust, Java or another command app yet, unless
the profile's `migrations` names one of those two.

## Compose apps

Services in Docker Compose - the database, a cache, a queue - run as one app with `"type": "compose"`:

```json
{ "key": "infra", "name": "Infra", "type": "compose", "services": ["db", "redis"] }
```

Starting it runs `docker compose up` for its `services` (all the file's without them) in its `cwd`, with Docker's own
compose file there - `compose.yaml` or `docker-compose.yml` and its override - or the one `file` names. Its column
shows their output, error and warning lines coloured and counted, and its title each service's state: `● db` up,
`◌ redis` starting, `✗` unhealthy or exited with an error, `✓` a one-off (migrations, a seed) that did its job. It is
up once each runs - healthy, when it has a healthcheck. The other apps don't wait for that, unless their
[`waitFor`](#apps-that-wait-for-others) names it.
A service whose state changes says so in the column (`● db: running (healthy)`), and a starting one's dot breathes.
Compose's `db-1  |` prefix becomes a thin `▎` gutter in the service's colour, its name shown where the service changes,
so the interleaved lines are told apart and the column keeps its width.

Stopping it stops its services (`docker compose stop`, in the background; a start waits for it), and quitting
lazyrunner does too. The ports its services publish (as `docker compose config` says) are in the ports view and port
conflicts: one another program holds stops its start, as for any app - but one Docker itself holds is its own
services, running from before, and is never killed. `env`, and the start sheet's overrides, go to `docker compose`
(the compose file's `${VARIABLES}`). The startup checklist says whether
Docker is running, and `profile check` whether its compose file is there; `lazyrunner profile init` adds a compose app
for a folder with a compose file, before the other apps. Agents see each service's state, and the ports it publishes,
in `get_status`. On the stack map (`K`) its box lists its services, and a database service (postgres, SQL Server,
MySQL, MariaDB, MongoDB...) is the database box, with a dashed line to the app it runs in - Enter on it goes to that
app's column.

What runs the containers is found by itself, and the startup checklist says what it found, whether it's running and,
where WSL is involved, how much memory WSL may take:

1. `docker` on PATH: Docker Desktop, or a client of an engine elsewhere.
2. `podman` on PATH, with Docker Compose as its compose (`winget install Docker.DockerCompose`; `podman-compose` can't
   say how the services are doing).
3. Docker inside a WSL distro, with nothing on Windows' own PATH: `wsl -d <distro> --exec docker compose …`, the
   default distro asked first. Looking there starts the distro, so a start waits for the answer. The app's `env` and the
   start sheet's overrides are passed on to Linux; the other variables of your terminal aren't.

lazyrunner installs and starts none of them. With none, the free way on Windows is Docker Engine in WSL - Docker Desktop
is paid for in larger companies. In PowerShell:

```powershell
wsl --install Ubuntu
```

Then inside Ubuntu, so that Docker runs and is yours to use without `sudo`:

```bash
sudo apt update && sudo apt install docker.io docker-compose-v2
sudo usermod -aG docker $USER
```

And `wsl --shutdown` in PowerShell once, for that to count. WSL may take half of the computer's memory; to cap it, put
this in `%USERPROFILE%\.wslconfig` before the `wsl --shutdown`:

```ini
[wsl2]
memory=4GB
```

### Built-in dev services

What the apps lean on, without writing a compose file: name them in the profile's `"services"`.

```json
"services": ["seq", "azurite", "redis:6380"]
```

They are one compose app after the profile's own, **Dev services** (its key is `devservices`), with all of the above:
each one's state and output, its ports in the ports view and port conflicts, stopped when it stops or lazyrunner quits.
Its start sheet (`x` then `e`) lists each one's ports. Without `"services"` nothing changes.

| Name | What | The apps connect to | Also on | Licence |
|---|---|---|---|---|
| `seq` | Seq, a log server, 2 GB of memory at most | `http://localhost:5341` | UI `http://localhost:5380` | Seq's EULA: free for one person, a team needs a licence |
| `azurite` | Azure Storage's emulator | `UseDevelopmentStorage=true` (blobs `10000`) | queues `10001`, tables `10002` | MIT |
| `aspire` | The Aspire dashboard: traces, metrics and logs | OTLP/gRPC `localhost:4317` | OTLP/HTTP `4318`, UI `http://localhost:18888` | MIT |
| `sqlserver` | SQL Server 2022, Developer edition | `localhost,14330`, login `sa` | | SQL Server's EULA: never for production |
| `redis` | Redis 8 | `localhost:6379` | | RSALv2, SSPLv1 or AGPLv3 |
| `postgres` | PostgreSQL 18 | `localhost:5432`, login `postgres` | | PostgreSQL License |

- **Terms**: Seq and SQL Server only run once their terms are accepted, and naming them in the profile does that. The
  question whether to trust a repo's profile says so, as `profile check` does.
- **Ports** are open to this computer only. A name with a port (`redis:6380`, `azurite:11000`) has the apps connect to
  it there, its other ports moved by as much. SQL Server is on `14330`, out of the way of one that's installed.
- **Passwords**: Seq has none. SQL Server's is `Lazyrunner-dev-1` and Postgres' is `postgres`, or what
  `MSSQL_SA_PASSWORD` and `POSTGRES_PASSWORD` say in your terminal (with Docker in WSL, in the start sheet) the first
  time each starts: its data keeps the password it was made with. The Aspire dashboard writes a link with a login token
  in the column; on another port, change the link's to its UI's.
- **Data** stays when they stop, in volumes named `lazyrunner-<project id>_<service>`; the Aspire dashboard keeps none.
  To start one over, remove its container, then its volume (`docker volume rm`).
- **Worktrees** of one repo share the services and their data - as any two folders whose profiles have the same `id` do:
  stopping them in one stops them for all. Two projects that run the same service at once need a port each.
- **Up**: Azurite, SQL Server, Redis and Postgres are up once they answer, Seq and the Aspire dashboard once their
  container runs. The first start downloads the images.
- The compose file is lazyrunner's, `services/compose.yaml` in its state folder, and is written again when the list
  changes, once lazyrunner is reopened; nothing is written to the repo. For anything else - another version, a service that isn't here - use a
  compose file of your own.
- On one machine, `"apps": { "devservices": { "enabled": false } }` under the project in `lazyrunner.config.json`
  leaves them out.

**A Seq that's installed** (Windows, no containers): `"seq:installed"` in place of `"seq"`.

```json
"services": ["seq:installed", "redis"]
```

It's an app of its own after them, **Seq** (its key is `seq`, for `dependsOn` and `waitFor`), with its own column and
box on the stack map. lazyrunner finds it in `C:\Program Files\Seq` or on PATH and asks it, through its own `seq`
command, where it listens (`http://localhost:5341` unless you changed that). It's up once it answers, and `Alt+o`, `w`
in its column and `Enter` on its box open its page.

- **Its Windows service** is started with the apps when it isn't running, and stopped when the app stops or lazyrunner
  quits - only if lazyrunner started it. One that ran before is used and left running: `s` lets it go. A reload or an
  update of lazyrunner remembers which it was; after a crash of lazyrunner it counts as one that ran before.
- **Administrator**: Windows may not let you start a service. The column and the log then say so, with the command to
  run in a terminal opened as administrator, and the other apps go on without it (one that names it in `waitFor`
  doesn't start). lazyrunner never raises its own rights and never asks for a password.
- **Not here**: when Seq isn't installed, or this isn't Windows, the column, the startup checklist and `profile check`
  say so. lazyrunner installs nothing, and never starts a second Seq on the same data (`seq run`).
- lazyrunner sends it nothing itself: the apps do, as they're set up to.
- Two worktrees share it: the lazyrunner that started it stops it for both.
- On one machine, `"apps": { "seq": { "enabled": false } }` leaves it out.

## Apps that wait for others

An app that can't work before another one is up - an API before its database - names it in the profile:

```json
{ "key": "web", "name": "Web", "type": "npm", "dir": "web", "waitFor": ["infra"] }
```

Whatever starts `web` while `infra` is still starting, building or waiting itself holds it until `infra` is up; its
column says for what: `◌ waiting for Infra · db starting`. When all it names are up, it starts. "Up" is what it is
everywhere here: listening on its port, its `ready` met, a compose app's services running and healthy. An app nothing
can tell that of - a .NET worker without a port - counts once it runs.

- **When one fails** - it exits, can't start, or its build fails - what waits for it doesn't start, and the log says why.
  One that restarts by itself after a crash (`"restart": "onCrash"`) is still waited for.
- **`u` starts a waiting app anyway**, and `s` keeps it from starting. After a minute the log says once that it still
  waits; it goes on waiting.
- **An app started on its own** doesn't start what it names: with `infra` stopped, `web` starts at once, and the log
  says that it does so without it.
- **On the stack map** (`K`) a waiting app's box is dashed, and its line to what it waits for fills as that gets up - a
  compose app's by its services, another one's by its usual start time. The box lights as it starts.
- The names are the profile's app keys, `devservices` for the [built-in dev services](#built-in-dev-services) and `seq`
  for an installed Seq. Apps
  that wait for each other are an error in the profile. `dependsOn` stays what it was: it only draws the map's lines.

lazyrunner can't reopen on a new version or profile (`,` then `p`) while an app waits.

## Tasks

One-off commands beside the apps - seed the database, regenerate a client - go in the profile's `"tasks"`:

```json
"tasks": [
  { "key": "seed", "name": "Seed the database", "run": "python seed.py", "cwd": "tools" },
  { "key": "client", "name": "Regenerate the API client", "run": ["npm", "run", "generate"], "cwd": "web" }
]
```

`:` then its name runs one (`Run task: Seed the database`), in the background; the palette says beside it how its
last run went (`✓ 12s`, `✗ 3s · its error`) or how long it has run. Its output goes to the panel's log between
`╭─ ▸ Seed the database` and its result - `╰─ ✓ Seed the database in 11.8s`, with how that compares to its usual
time, or `╰─ ✗ … failed after 3s: ` and its first error line. Once it passes its output folds away - the result line
says how many lines, and lazyrunner's log file keeps them; a failure keeps them. While one runs, the panel's header
shows it with a spinner and how long it has run (`▸ Seed the database 7s`), and once it has passed before a bar
against its usual time (`▰▰▱▱ ⧗ 12s`), as the terminal tab's and taskbar's progress does. One that passes glints
green there and goes; one that fails pulses red and stays with its first error line until it's clicked away. One that
took over 10 seconds says when it's done with a notification, and the durations (`D`) keep its times. `run` is a command as a command app's (no shell; its program on PATH or by its path
from `cwd`, a `.ps1` through PowerShell). Agents run one with `run_task` and wait for `task_done`; `get_status`
lists them, running or with their last result. The hooks get `task.passed` and `task.failed`.

## Nerd Font icons

lazyrunner draws Nerd Font icons in its chrome (`nerdIcons`, on by default; `, i` turns them off). An app's title bar
shows the .NET logo, or for an npm app its framework's - Angular, React or Vue, by its package.json - else Node.js's,
for a command app its language's by the program it runs (Python, Go, Rust, Node.js; else a terminal), and for a
compose app Docker's;
the status line a git branch and a database; the tests, requests and migrations views a flask, an exchange and a
database, and check, cross, warning, minus and clock marks for passed, failed, errors, skipped and queued (the startup
checklist's marks too, and an icon for each check). A column says up, watching, stopped or exited with play, eye, stop
and a crossed circle, its warnings, level filter and search with a warning, a funnel and a magnifier; every box has
an icon in its title, the theme picker a sun and a moon on its groups and a pin on the project's own theme, and the
requests view's copy menu a terminal, a globe, JavaScript's logo or a link on each way to copy, and a suite's code
coverage a shield. A parsed column's title has an eye, its folds chevrons and its EF Core commands a database. An app's `"icon"` is the one it has without them; `"nerdIcon"` in its profile gives it one with
them, as PowerShell's lazybms had - `"\uf0ac"` a globe, `"\uf085"` cogs, any icon on
[the Nerd Fonts cheat sheet](https://www.nerdfonts.com/cheat-sheet). Text written into the columns and the log stays as
it is.

They need a terminal font that is a Nerd Font, a "Mono" one so each icon is one cell wide -
[CaskaydiaCove Nerd Font Mono](https://www.nerdfonts.com/font-downloads) goes well with Windows Terminal. Boxes or
question marks instead of icons mean the font isn't one: set one, or `, i` for plain symbols every font has.

## Themes

`t` opens the theme picker: a narrow panel on the right, so the rest of the screen shows each theme as you move through
the list (`↑` `↓` or `Alt+j` `Alt+k`, `PgUp` `PgDn`), the terminal's background included. Typing filters by name, `Enter` keeps the
selected theme for every project (saved), `Tab` for this project alone - handy to tell two projects' windows apart (`◆`
marks it; `Tab` on it again, or `Enter` on another, gives the project back the shared one) - and `Esc` puts back the one you had. Built in:
`default` (your terminal's own palette), `dark`, `light`, `high-contrast`; the editors' favourites `one-dark`,
`github-dark`, `github-light`, `dracula`, `monokai-pro`, `nord`, `gruvbox`, `kanagawa`, `rose-pine`, `everforest`,
`ayu-mirage`, `night-owl`, `shades-of-purple`, `catppuccin-mocha`, `catppuccin-latte`, `tokyo-night`, `solarized-dark`
and `solarized-light`; and for anime fans `evangelion` (Unit-01), `asuka`, `rei` (light), `misato`, `zero-two`, `rem` and `hatsune-miku`. Most also
recolour the terminal background while lazyrunner runs. Your own: copy one from [themes/](themes/) to `themes/<id>.json`
in the settings folder and change it; the picker reads the themes again each time it opens, so it shows up straight
away. [themes/README.md](themes/README.md) describes every field.
The picker lists the dark themes, then the light ones under their own heading, then yours (Custom dark, Custom
light); a light theme recolours the terminal's
background only once you stay on it, so passing by never flashes the whole terminal white. A theme you keep ripples
out from where you picked it, a ring of its own colours with sparkles on it (not with reduced motion). `NO_COLOR` turns colour off.

## Configuration

`lazyrunner.config.json` is in the settings folder; lazyrunner writes it when you change a setting. The panel saves the
`,` settings, the theme and column widths there, and `,` then `Tab` (All settings) edits every one of them. Settings that depend on the project live in its section:

```json
{
  "repoRoot": "C:\\src\\shop",
  "autoStartOnOpen": true,
  "theme": "default",
  "projects": {
    "shop": { "columnWidths": { "api": 40, "web": 60 }, "apps": { "admin": { "enabled": false } } }
  }
}
```

<!-- settings reference: made from projects/config.schema.json (LAZYRUNNER_WRITE_REFERENCE=1 cargo test -p lazyrunner-core reference) - change the schema, not this -->

| Key | Default | Meaning |
|-----|---------|---------|
| `repoRoot` |  | The project used when you run lazyrunner outside any project |
| `autoStartOnOpen` | `true` | Build and start everything as soon as lazyrunner opens |
| `startupChecklist` | `true` | The startup checklist |
| `autoUpdate` | `true` | Install a newer lazyrunner when it opens |
| `restoreSession` | `true` | Keep the session when lazyrunner closes and resume it when it opens: the apps that were running and the screen (see Session) |
| `checkMigrationsOnOpen` | `false` | `M` checks every context against the database when it opens, and again after a database or branch switch |
| `updateRepoUrl` |  | Where updates come from on this machine (a GitHub repo URL; `none`: no updates) |
| `autoRestartOnBranchChange` | `false` | Restart when the git branch changes |
| `skipUnchangedBuilds` | `true` | Skip `dotnet build` when nothing in the watched folder changed since the last build |
| `restartOnCodeChange` | `false` | Rebuild + restart the running .NET apps when code changes |
| `coverage` | `false` | A test suite's full run collects its code coverage, and the tests view shows it and its change (see Tests) |
| `testParallelism` | half the cores | How many test suites `T` runs at once |
| `auditParallelism` | `2` | How many apps the audit view (`A`) scans at once, 1 to 8 (`+` / `-` there) |
| `migrationParallelism` | `3` | How many DbContexts the migrations view (`M`) checks at once, 1 to 8 (`+` / `-` there); a migration runs alone |
| `profileSeconds` | `10` | How long a CPU capture samples, in seconds (`+` / `-` in the flame chart) |
| `diskFloorGb` | `15` | The least free space, in GB, a new worktree (`Alt+w`, then `n`) leaves on the repo's volume: below it one is refused, and the worktree list shows the free space in amber |
| `headlessIdleMinutes` | `10` | How long a headless lazyrunner (started for an agent with no lazyrunner open in its folder) waits for an agent's call: then it stops its apps and quits |
| `parallelRuns` | `2` | How many builds and test runs go at once over every lazyrunner open on this machine: one more waits, `queued behind` the one ahead, and starts when a slot frees (the worktree list shows `runs 2/2 · 1 queued`) |
| `memoryFloorGb` | `2` | The least free memory, in GB, starting a stack leaves - estimated from each app's peak in its last run: below it you're asked first, and an agent gets `low_memory` |
| `worktreeSlots` | `3` | How many linked worktrees run side by side: each takes a slot as lazyrunner opens on it - host `wt<n>.localhost`, its apps' ports + 100 × n - and keeps it until it's removed (Del in the worktree list, Alt+w) |
| `portOffset` | 100 × its slot | What a linked worktree's apps' ports move by, by its folder, instead of 100 × its slot |
| `worktreeLeases` |  | The slot each linked worktree holds, by its folder: lazyrunner keeps it - Del in the worktree list (Alt+w) frees one |
| `theme` | `"default"` | A theme's id (a built-in one, or a file in `themes` without `.json`) |
| `layout` | `"auto"` | `columns` side by side, `stacked` top to bottom, or `auto`: stacked when the terminal is narrower than 120 cells (`\|`) |
| `frameRate` | `"auto"` | Frames a second for what moves: `auto` is the fastest display's refresh rate (60 at least - 120, 144, 240 on displays that show them), or a number from 30 to 480 |
| `panelLogLines` | `5` | How many recent events the panel shows |
| `columnView` | `"raw"` | The view a column starts with: `raw` (the lines as the app printed them) or `parsed` (a row per log entry) - until `v` picks one for it |
| `reducedMotion` | `false` | No blinking, spinners, glides or fades |
| `nerdIcons` | `true` | Nerd Font icons in the chrome; for a terminal whose font is a Nerd Font (a "Mono" one) |
| `mouse` | `true` | Clicks and the wheel (off: the terminal selects text) |
| `linksOnAltClick` | `true` | Links in the output open on Alt+click (Ctrl+click too, where the terminal allows); off, on a plain click |
| `spinner` | lazyrunner's | What spins while something runs, as lazygit's `gui.spinner`: `{ "frames": ["◐", "◓", "◑", "◒"], "rate": 120 }` - texts of up to 8 cells, and milliseconds a frame (16 to 2000; 100 left out) |
| `notifications` | `true` | Desktop notifications (none while the terminal has the focus) |
| `followAgent` | `true` | An agent's call over MCP starts follow mode (`F`): the screen shows what it reads, your keys rest until `F`; while the terminal is in the background a notification says an agent is at work |
| `openTelemetry` | `false` | Request timelines from the .NET apps' OpenTelemetry spans (from their next start) |
| `browserErrors` | `true` | A frontend's browser errors - uncaught errors, unhandled rejections, `console.error` - show in its column as errors (see npm apps); from its next start |
| `editor` | `"auto"` | Opens a clicked file link: `auto` (VS Code, else Rider, else the default app), `code`, `rider`, `default`, or a command with `{file}`, `{line}`, `{column}` - `wt -w 0 new-tab nvim +{line} {file}` opens a terminal editor in a new tab of the Windows Terminal lazyrunner runs in |
| `terminal` | `""` | The `wt` that commands starting with `wt` (the editor's, the git tool's pane) run: empty is the Windows Terminal lazyrunner runs in - stable, Preview or Canary, found up the process tree - else `wt` on PATH; a path or name picks one |
| `gitTool` | `"lazygit"` | What `L` runs: a command (with arguments) on PATH or a path |
| `gitBeside` | `false` | `L` opens it beside lazyrunner (in Windows Terminal) instead of in place |
| `tunnelTool` |  | What `Alt+s` shares an app through: `devtunnel` or `ngrok` (without it, the first of them installed) |
| `keepPulled` |  | How many pulled copies of a source are kept (Database, Pulling a copy): after a pull, lazyrunner offers to drop the older ones; overrides the profile's |
| `migrateAfterPull` |  | Whether a pull applies the pending migrations to its copy; overrides the profile's |
| `stalePulled` |  | Days after which a linked database (Database, Pulling a copy) is dimmed and its hint offers `U` - never pulls by itself; off when not set |
| `rewindPinned` | `"manualRestarts"` | Which restarts rewind the database to a pinned save point first (Database, Save points): `manualRestarts` (the ones you ask for) or `everyRestart` (those after a code change too) |
| `hooks` |  | Your own commands, run when something happens - see Hooks below |
| `projects.<id>.theme` |  | This project's own theme, instead of `theme` (`t`, then `Tab`) |
| `projects.<id>.spinner` |  | This project's own spinner, instead of `spinner` |
| `projects.<id>.columnWidths` | equal | Relative width per app key, or height when stacked (`>` / `<` / `=`) |
| `projects.<id>.columnViews` | `columnView` | `raw` or `parsed` per app key (`v`) |
| `projects.<id>.apps.<key>.enabled` | `true` | `false` leaves that app out on this machine, `true` runs it though the profile leaves it out (its `enabled`) |
| `projects.<id>.apps.<key>.launchProfile` |  | A .NET app's launch profile on this machine, instead of the profile's |
| `projects.<id>.apps.<key>.restart` |  | Whether the app starts again after a crash on this machine (`onCrash`), instead of what the profile says |
| `projects.<id>.apps.<key>.includeInAll` | `true` | `false` keeps that app running on Stop all / Restart all |
| `projects.<id>.apps.<key>.filter` |  | The lines its column shows (`f`): errors only, warnings and errors, info and up; all without it |
| `projects.<id>.apps.<key>.hidden` |  | The kinds of lines its column leaves out (`Alt+h`, which writes them): `kind` tells the lines, `text` is what they say |
| `projects.<id>.frontend` | `true` | `false` leaves out every npm app |
| `projects.<id>.stopFrontendOnStop` | `true` | Stop/Restart all include the npm apps (`,` then `s`) |
| `projects.<id>.databaseSources` |  | This machine's own database sources, as the profile's are written: they win over the profile's by name (Database, Sources) |

<!-- end of settings reference -->

**Hooks** run your own commands when something happens. They live in your settings, never in a project's profile,
as a hook runs a command on your machine:

```json
"hooks": [
  { "on": "tests.red", "run": "pwsh -File C:\\scripts\\notify.ps1" },
  { "on": "app.crashed", "app": "orders", "run": "msg * Orders crashed" }
]
```

The events: `app.up`, `app.crashed`, `build.passed`, `build.failed`, `tests.green`, `tests.red`,
`migrations.applied`, `update.installed`, `task.passed` and `task.failed`; `"app"` narrows an app or build event to one app. A hook runs in the
background through the shell (`cmd` on Windows, `sh` elsewhere), in the project's folder, with what happened in
`LAZYRUNNER_EVENT`, `LAZYRUNNER_PROJECT`, `LAZYRUNNER_APP` and `LAZYRUNNER_DETAILS` (a line in words), and as JSON in
`LAZYRUNNER_PAYLOAD`: the fields `watch` sends (Scripts) and `"event"` - a failed build's `first_error` with its
`file` and `line`, a red run's `failed` and `failing` tests, a crashed app's `exit_code` and `last_error`, a task's
`duration_ms` and `error`. One that fails, or still runs
after 60 s (then it's stopped), says so in the log: `▸ hook tests.red (notify.ps1): exit 1`. A project's section
can have its own `hooks`, for that project. `lazyrunner hook test tests.red` runs the hooks for an event now, to
try them.

**Where things live:**

| | Settings (`lazyrunner.config.json`, `projects/`, `themes/`) | State (`lazyrunner.log`, trusted profiles, per-project logs, timings and durations) |
|---|---|---|
| Windows | `%APPDATA%\lazyrunner` | `%LOCALAPPDATA%\lazyrunner` |
| macOS | `~/Library/Application Support/lazyrunner` | `~/Library/Application Support/lazyrunner/state` |
| Linux | `~/.config/lazyrunner` | `~/.local/state/lazyrunner` |

`LAZYRUNNER_CONFIG_PATH`, `LAZYRUNNER_PROFILES_DIR` and `LAZYRUNNER_STATE_DIR` replace them.

## Troubleshooting

- **Build failed:** the column shows the errors and `o` opens the full log.
- **A build was skipped but you want a clean one:** `b` (focused app) or `B` (everything) builds in full; `u` / `U`
  then start without building again.
- **Port already in use:** something else runs the app (an IDE, say). The panel names the process; `!` kills it and
  starts - or, when it's the app itself running from this repo, `a` adopts it as it runs. Worktrees share their apps'
  ports for now: when another lazyrunner's app holds the port, the panel and the log name it - `Orders runs in
  worktree fix-login (lazyrunner there, PID 4242)` - and `a` doesn't offer to adopt it; `!` still kills it.
- **A port reserved by Windows:** Hyper-V, WSL and Docker reserve blocks of the dynamic range (49152-65535) at boot;
  nothing holds such a port, yet no app can listen on it ("access forbidden"). lazyrunner doesn't start that app, says
  so in the log and the startup checklist, and the others start. `net stop winnat`, then `net start winnat`, in an
  elevated terminal frees the ports (`netsh int ipv4 show excludedportrange protocol=tcp` lists them); for good, give
  the app a port below 49152.
- **An app is quiet:** some apps log to other sinks than the console; the `● … ms` in the title shows it's up and
  answering.
- **The terminal is too small:** lazyrunner needs at least 60×15; `z` zooms one column to full width, and `|` stacks
  the apps top to bottom.
- **The profile is wrong:** `lazyrunner profile check` names each problem and its field.

## Roadmap

What's next, in order, is on the [roadmap board](https://github.com/users/momcilovicluka/projects/3): feature requests
and fixes move Backlog → Next → In progress → Done, one release each. Further out:

- Publish Linux and macOS release binaries.
- Expand profile recipes for common multi-service setups.
- Keep improving startup diagnostics and recovery feedback in the UI.

## Development

lazyrunner is Rust ([Ratatui](https://ratatui.rs)), in `crates/`: `lazyrunner-core` (profiles, settings, apps,
processes, output, the self-update), `lazyrunner-ui` (the terminal UI) and `lazyrunner` (the binary).
[docs/parity.md](docs/parity.md) lists everything it does against the PowerShell version (0.1), which it replaces.

```
cargo run --release                                   # run the project in this folder
cargo run -- profile check                            # check the profile that applies here
cargo test --workspace                                # unit tests, snapshots of every screen, end-to-end tests
cargo insta review                                    # look at changed screen snapshots
LAZYRUNNER_WRITE_REFERENCE=1 cargo test -p lazyrunner-core reference   # rewrite the guide's field reference
cargo run -p lazyrunner-ui --example screenshots      # redraw the screenshots above (docs/screenshots) after visible changes
vhs docs/demo.tape                                    # record the demo GIF locally (not committed; docs/demo/*.tape are the others)
dist plan                                             # what a release would build (cargo-dist)
```

The README's recordings live on the [`demo` release](https://github.com/momcilovicluka/lazyrunner/releases/tag/demo),
not in git: the `demo` workflow records them with VHS (`docs/demo.tape` and the ones by theme in `docs/demo`, on the
demo shop in `examples/demo`) and replaces them there whenever the demo or a tape changes on `rust`, or when you run the
workflow by hand. Each starts from a new copy of the shop, in `/tmp/lazyrunner-demo`.

The end-to-end tests run the sample repo with real dotnet, npm and node (skipped without them), and update an installed
copy of lazyrunner from a local stand-in for GitHub Releases.

### Releasing

A release is a tag: pushing `v1.2.3` builds the Windows binary and publishes the GitHub release with it, its
.sha256 and the PowerShell installer (`.github/workflows/release.yml`, made by cargo-dist from `dist-workspace.toml`;
after changing that file, `dist generate`). Installs pick it up the next time they open.

1. Add a section on top of [CHANGELOG.md](CHANGELOG.md): `## [0.2.1] - 2026-11-02` and what changed, under
   `### Added` / `### Changed` / `### Fixed`. Installs show it after they update.
2. Bump `version` under `[workspace.package]` in `Cargo.toml` (semantic versioning: a new feature 0.3.0, a fix 0.2.1).
3. Run the tests and `dist plan`, commit, then tag and push:

   ```sh
   git tag v0.2.1
   git push origin main v0.2.1
   ```

The repo has to be public: the installer and the self-update download its releases without signing in.

`main` takes changes through pull requests whose `lint` and `test` checks pass, with review comments resolved; the
maintainer merges the releases into it and is the only one who can push `v*` tags, so only they publish a release
(the repo's rulesets). Dependabot opens weekly updates for the crates and the actions against `rust`.

### Contributors (the About box)

The About box lists who makes lazyrunner from [contributors.json](contributors.json), which nobody edits by hand: the
`contributors` workflow (`.github/workflows/contributors.yml`) writes it from the repo whenever an issue is opened or
closed, a pull request is merged, and once a day. Code counts by merged pull requests (not commits: they change
with every push); bug reports and ideas by the issue forms' labels (`bug`, `enhancement`). Someone with a merged pull request or three issues is listed;
[.github/contributors-overrides.json](.github/contributors-overrides.json) pins people first (with a role or a name),
hides them, or changes those thresholds. To run it by hand: `GITHUB_TOKEN=<token> node .github/scripts/contributors.mjs`.

The workflow pushes with a deploy key (secret `CONTRIBUTORS_DEPLOY_KEY`), which `main`'s ruleset lets through.
The same run writes the README's [Contributors](#contributors) avatars between their markers. lazyrunner builds the
file in, and fetches the current one from `main` at most once a day as the update check runs
(not with auto-update off), into its state folder; offline it keeps the one it has. The workflow commits to `main`,
so pull before merging a branch into it.

## Community

- **Roadmap**: what's next is on the [roadmap board](https://github.com/users/momcilovicluka/projects/3) (and the
  [Up next](https://github.com/momcilovicluka/lazyrunner/milestone/1) milestone); further out, [Roadmap](#roadmap).
- **Questions**: [Discussions](https://github.com/momcilovicluka/lazyrunner/discussions), not issues.
- **Bugs and ideas**: the [issue forms](https://github.com/momcilovicluka/lazyrunner/issues/new/choose).
- **Contributing**: [CONTRIBUTING.md](CONTRIBUTING.md); everyone follows the [code of conduct](CODE_OF_CONDUCT.md).
- **Security problems**: privately, as [SECURITY.md](SECURITY.md) says.

## Contributors

Everyone who builds lazyrunner, or tells it what to do next - kept up to date from GitHub, like the About box
([README, "Contributors"](#contributors-the-about-box)):

<!-- contributors:start -->
<p>
<a href="https://github.com/momcilovicluka" title="Luka Momčilović (@momcilovicluka) - creator · maintainer"><img src="https://github.com/momcilovicluka.png?size=96" width="56" height="56" alt="Luka Momčilović"></a>
<a href="https://github.com/ognjen004028" title="Ognjen Maričić (@ognjen004028) - 4 PRs · 13 bug reports · 23 ideas"><img src="https://github.com/ognjen004028.png?size=96" width="56" height="56" alt="Ognjen Maričić"></a>
</p>
<!-- contributors:end -->

## License

lazyrunner is source-available, not open source: free to use as a tool for any purpose - personally, for a
non-profit, or at work, including for a company - under the [lazyrunner License](LICENSE). Copying, redistributing,
selling it or offering it as a product or service, and maintaining a separate fork are not allowed without written
permission from the author; ask through this repository.

Pull requests are welcome. Forking is allowed only to prepare them, and contributions come in under the Contributor
Agreement in [CONTRIBUTING.md](CONTRIBUTING.md).
