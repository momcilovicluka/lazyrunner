# The README's fourth recording, on making it yours: the themes, the layouts, an app's menu and what it's started with,
# the settings editor, the keys and what's new. .github/workflows/demo.yml records it.

Output docs/demo/yours.gif

Set FontSize 15
Source docs/demo/settings.tape
Source docs/demo/start.tape
Show
Sleep 1s

# The themes, each drawn as it's picked; Esc keeps the one before.
Type "t"
Sleep 1.2s
Down
Sleep 700ms
Down
Sleep 700ms
Down
Sleep 700ms
Down
Sleep 700ms
Down
Sleep 1s
Escape
Sleep 800ms

# The columns stacked, side by side again, and one alone.
Type "|"
Sleep 1.2s
Type "|"
Sleep 1.5s
Type "|"
Sleep 800ms
Type "z"
Sleep 1.8s
Type "z"
Sleep 800ms

# The focused app's menu, and what it's started with.
Type "x"
Sleep 2s
Escape
Sleep 400ms
Type "e"
Sleep 3s
Escape
Sleep 500ms

# Every setting and the project's profile, then its keys.
Type ","
Sleep 1.2s
Tab
Sleep 1.5s
Type "j"
Sleep 400ms
Type "j"
Sleep 400ms
Type "l"
Sleep 2s
Escape
Sleep 300ms
Tab
Sleep 2.5s
Escape
Sleep 300ms
Escape
Sleep 500ms

# The keys, filtered - all of them need a taller terminal than this one - and what's new.
Type "?"
Sleep 300ms
Type "/"
Sleep 300ms
Type "log"
Sleep 2s
Escape
Sleep 200ms
Escape
Sleep 500ms
Type ","
Sleep 400ms
Type "c"
Sleep 2.5s
Escape
Sleep 1s

Source docs/demo/end.tape
