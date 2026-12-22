# The README's third recording, on what the apps do as they run: the timeline, the Health tab, a CPU profile as a flame
# chart, the endpoints, the OpenAPI documents and the heatmap, the parsed log, the log levels, the ports and the durations.
# .github/workflows/demo.yml records it.

Output docs/demo/runtime.gif

Source docs/demo/settings.tape
Source docs/demo/start.tape
Show
Sleep 1s

# Every app's output in the order it came.
Type "~"
Sleep 3s
Escape
Sleep 500ms

# Each app against its targets, a .NET one's heap and thread pool too; v draws another chart.
Type "K"
Sleep 700ms
Tab
Sleep 300ms
Tab
Sleep 2.5s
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

# Orders' output read as log entries, and its log levels.
Type "1"
Sleep 500ms
Type "v"
Sleep 2.5s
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
