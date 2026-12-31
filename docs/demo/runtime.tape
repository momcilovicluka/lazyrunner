# The README's third recording, on what the apps do as they run: the timeline, the Health tab with each app's last run
# behind this one, a CPU profile as a flame chart, the endpoints, the OpenAPI documents and the heatmap, a burst, the
# structured events, the parsed log with the lines like one hidden, the log levels, the ports and the durations.
# .github/workflows/demo.yml records it.

Output docs/demo/runtime.gif

Set FontSize 15
Source docs/demo/settings.tape
# Hidden: a run before, for Health to draw its memory behind this one's.
Source docs/demo/start.tape
Sleep 90s
Source docs/demo/end.tape
Type "clear"
Enter
Type "lazyrunner"
Enter
Wait+Screen@180s /Ready in/
# A minute more, so the charts have something to draw.
Sleep 72s
Show
Sleep 1s

# Every app's output in the order it came.
Type "~"
Sleep 3s
Escape
Sleep 500ms

# Each app against its targets, a .NET one's heap and thread pool too, and its last run's memory; v draws another chart.
Type "K"
Sleep 700ms
Tab
Sleep 300ms
Tab
Sleep 3s
Type "v"
Sleep 1.5s
Type "v"
Sleep 1.5s
Escape
Sleep 500ms

# Shop's CPU for four seconds, then its flame chart.
Type "3"
Sleep 500ms
Alt+p
Wait+Screen@30s /TOP FRAMES/
Sleep 2s
Type "k"
Sleep 300ms
Type "k"
Sleep 300ms
Type "k"
Sleep 800ms
Enter
Sleep 2s
Escape
Sleep 300ms
Escape
Sleep 500ms

# The requests summed up by endpoint, beside the APIs' OpenAPI documents, then every endpoint over time.
Type "H"
Sleep 1.5s
Tab
Sleep 2.5s
Tab
Sleep 3s
Tab
Sleep 2s
Type "v"
Sleep 1.5s
Type "v"
Sleep 1.5s
Escape
Sleep 500ms

# One request sent 200 times, ten at once: how its answers' times spread.
Type "H"
Sleep 800ms
Type "/"
Sleep 300ms
Type "orders/1004"
Sleep 500ms
Enter
Sleep 800ms
Type "b"
Sleep 1.5s
Enter
Wait+Screen@60s /done in/
Sleep 3.5s
Escape
Sleep 300ms
Escape
Sleep 300ms
Escape
Sleep 500ms

# Billing's structured events, the warnings and up, and one with its exception.
Type "2"
Sleep 400ms
Type "V"
Sleep 2s
Type "v"
Sleep 400ms
Type "v"
Sleep 1.2s
Enter
Sleep 3.5s
Escape
Sleep 300ms
Escape
Sleep 300ms
Escape
Sleep 500ms

# Orders' output read as log entries, every line like its last one hidden, and its log levels.
Type "1"
Sleep 500ms
Type "v"
Sleep 2s
Alt+h
Sleep 2s
Enter
Sleep 2s
Type "v"
Sleep 300ms
Alt+l
Sleep 3s
Escape
Sleep 500ms

# Who holds each port, and how long the builds and starts took.
Type "P"
Sleep 2.5s
Escape
Sleep 500ms
Type "D"
Sleep 2.5s
Escape
Sleep 1s

Source docs/demo/end.tape
