# The README's second recording, on the code: the tests, a migration applied, ESLint's findings, the code map and the
# build over it, the packages' audit and the worktrees. .github/workflows/demo.yml records it.

Output docs/demo/code.gif

Source docs/demo/settings.tape
Source docs/demo/start.tape
Show
Sleep 1s

# The tests: every suite, then the failure.
Type "T"
Sleep 1.5s
Type "R"
Wait+Screen@120s /1 failed/
Sleep 1s
Type "j"
Sleep 300ms
Type "j"
Sleep 3.5s
Escape
Sleep 500ms

# Pricing's database is one Alembic migration behind: checked, then applied once asked.
Type "M"
Sleep 1s
Type "R"
Wait+Screen@60s /1 pending/
Sleep 2.5s
Type "u"
Sleep 2.5s
Type "y"
Wait+Screen@60s /up to date/
Sleep 2.5s
Escape
Sleep 500ms

# What ESLint finds: the project, its findings, and by rule.
Type "I"
Sleep 1s
Type "R"
Wait+Screen@60s /5 errors/
Sleep 1.5s
Enter
Sleep 3s
Escape
Sleep 500ms
Tab
Sleep 2.5s
Escape
Sleep 500ms

# The code map, and the last build over it.
Type "K"
Sleep 1s
Tab
Sleep 2.5s
Type "b"
Sleep 3.5s
Escape
Sleep 300ms
Escape
Sleep 500ms

# The packages: what's outdated and what fixes it. The scan asks the package feeds, off camera.
Type "A"
Sleep 1.2s
Type "R"
Sleep 1s
Hide
Wait+Screen@300s /Audit finished/
Show
Sleep 1.5s
Type "l"
Sleep 3s
Escape
Sleep 300ms
Escape
Sleep 500ms

# The repo's worktrees and branches.
Alt+w
Sleep 3s
Tab
Sleep 2.5s
Escape
Sleep 1s

Source docs/demo/end.tape
