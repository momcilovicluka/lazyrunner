# The README's fifth recording, an agent at work: examples/demo/agent.mjs plays one, through `lazyrunner mcp` as Claude
# Code would, and lazyrunner follows it - what failed, one request in full, the events, a Python exception, a test run,
# the migrations, a burst and the stack map - until F takes the keys back. .github/workflows/demo.yml records it.

Output docs/demo/agent.gif

Set FontSize 15
Source docs/demo/settings.tape
# Hidden: it waits until the four apps listen, then 16 s more.
Type "(node agent.mjs 16 > /tmp/lazyrunner-demo/agent.log 2>&1 &)"
Enter
Sleep 500ms
Type "clear"
Enter
Source docs/demo/start.tape
Show

Wait+Screen@60s /following demo-agent/
Wait+Screen@240s /read the stack map/
Sleep 4s

# The keys and the screen back.
Type "F"
Sleep 2.5s

Source docs/demo/end.tape
