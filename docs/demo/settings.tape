# What every recording shares: how it looks (but its FontSize, which each tape sets before this), lazyrunner's own
# settings and state, and the demo shop (setup.sh). It ends hidden, at the shell's prompt in the shop's folder.

Require lazyrunner
Require dotnet
Require node
Require python3

Set Shell "bash"
Set Width 1600
Set Height 900
Set Padding 18
Set Theme "Catppuccin Mocha"
Set WindowBar Colorful
Set TypingSpeed 70ms
Set Framerate 24

Env LAZYRUNNER_CONFIG_PATH "/tmp/lazyrunner-demo/config.json"
Env LAZYRUNNER_STATE_DIR "/tmp/lazyrunner-demo/state"

Hide
Type "source docs/demo/setup.sh"
Enter
Wait@240s
