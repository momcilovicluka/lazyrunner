# The README's first recording: lazyrunner on the demo shop (examples/demo) - one command, and its four apps are up;
# then the stack map with the shopper's calls moving, a fault set on them and the 500s it brings, a search, the Problems
# screen, the requests view and a request's details, and the command palette. Its text is larger than the others', as
# posts show it small. The others, by theme, are in docs/demo: code.tape, runtime.tape, yours.tape and agent.tape. VHS
# (https://github.com/charmbracelet/vhs) records them; .github/workflows/demo.yml runs it. Locally, with vhs, dotnet,
# node, python3 and lazyrunner on PATH, from the repo's folder: vhs docs/demo.tape

Output docs/demo.gif

Set FontSize 18
Source docs/demo/settings.tape
# Hidden: a first run trusts the profile and builds the APIs, so the one on camera is what every later one is like.
Source docs/demo/start.tape
Source docs/demo/end.tape
Type "clear"
Enter
Type "# two .NET APIs, a Python service and a frontend: one command"
Enter
Sleep 500ms
Show

Sleep 1s
Type "lazyrunner"
Sleep 400ms
Enter
Wait+Screen@180s /Ready in/
Sleep 3.5s

# The stack map, on the shop (the third app): its calls to Orders and Billing travel along the edges.
Type "3"
Sleep 400ms
Type "K"
Sleep 3s

# A fault on the shop's calls to Orders: the chaos preset - for 30 s, half wait up to 2 s and 3 in 10 fail with 500.
Type "f"
Sleep 1.2s
Up
Sleep 500ms
Right
Sleep 350ms
Right
Sleep 350ms
Right
Sleep 350ms
Right
Sleep 1.5s
Enter
Sleep 1s
Escape
Sleep 3.5s
Escape

# Back on the columns: the shopper's calls now come back 500, some of them slow.
Sleep 2.5s

# A search in the shop's output, filtered to its matches.
Type "/"
Sleep 300ms
Type "500"
Sleep 800ms
Tab
Sleep 2.5s
Escape
Sleep 800ms

# Every app's errors and warnings, grouped.
Type "E"
Sleep 3s
Escape
Sleep 500ms

# The requests the shop's shopper made, and one request's details.
Type "H"
Sleep 1.5s
Type "j"
Sleep 400ms
Type "j"
Sleep 400ms
Type "j"
Sleep 600ms
Enter
Sleep 4s
Escape
Sleep 300ms
Escape
Sleep 800ms

# The command palette.
Type ":"
Sleep 1s
Type "test"
Sleep 2s
Escape
Sleep 1.5s

Source docs/demo/end.tape
