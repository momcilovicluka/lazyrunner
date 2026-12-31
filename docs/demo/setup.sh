# What the recordings start from, sourced by docs/demo/settings.tape: the demo shop as a project of its own - its own
# folder and git repo, on main, with a fix in a second worktree - and a lazyrunner with its own settings and state.
# Everything is under one folder, made anew each time.
demo=/tmp/lazyrunner-demo
rm -rf "$demo"
mkdir -p "$demo"
cat > "$demo/config.json" <<'JSON'
{
  "theme": "catppuccin-mocha",
  "nerdIcons": false,
  "autoStartOnOpen": true,
  "autoUpdate": false,
  "startupChecklist": false,
  "profileSeconds": 4
}
JSON
cp -r examples/demo "$demo/demo-shop"
cd "$demo/demo-shop" || return
git init -q -b main
git config user.name demo
git config user.email demo@example.com
git config commit.gpgsign false
git config core.safecrlf false
git add -A
git commit -qm "Demo shop"
git worktree add -q -b fix/vat-rounding ../demo-shop-vat
sed -i 's/Math.Floor(total \* (100 + VatPercent)) \/ 100/Math.Round(total * (100 + VatPercent) \/ 100, 2)/' \
  ../demo-shop-vat/services/Orders/Pricing.cs
git -C ../demo-shop-vat commit -qam "Round the VAT"
(cd web/shop && npm ci --no-audit --no-fund --silent)
# Pricing's packages, and its database one migration behind.
(cd services/pricing && python3 -m venv .venv && .venv/bin/python -m pip install -q --disable-pip-version-check \
  -r requirements.txt && .venv/bin/alembic upgrade 8c52e96b4d31 2> /dev/null)
clear
