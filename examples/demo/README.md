# Demo shop

A small made-up project for trying lazyrunner, and the one the README's recordings show (`docs/demo.tape`,
`docs/demo/*.tape`): two ASP.NET APIs, a Python service and a frontend.

- **Orders** (`services/Orders`, port 47211): lists and loads orders; `/api/orders/report` is slow on purpose.
- **Billing** (`services/Billing`, port 47212): loads invoices; every seventh one fails, on purpose.
- **Pricing** (`services/pricing`, port 47213): a FastAPI service on a SQLite database that Alembic's migrations make;
  quoting `VASE-09` fails, on purpose.
- **Shop** (`web/shop`, port 47311): a dev server that also plays a shopper - it calls the APIs every moment, so the
  requests view (`H`) and the stack map (`K`) have something to show.

The APIs serve an OpenAPI document (`H Tab Tab`) and send their logs to lazyrunner as structured events (`V`, by `"logs"`
in the profile). Each has a suite (`T`): one of Orders' tests fails and one is skipped, on purpose. `web/shop/src` has a
few findings for ESLint (`I`), on purpose too.

Needs the .NET SDK (10), Node.js and Python (3.10 or later). In lazyrunner, `i` on Pricing makes its `.venv` and
installs its packages, and `M`, then `u`, makes its database; until then it answers 503. ESLint is the shop's only
package and only the Lint view needs it: `i` installs it (`npm ci`). In this folder:

```
lazyrunner
```

lazyrunner finds `.lazyrunner.json` here, asks whether to trust it, checks the tools, builds the APIs and starts all
four. Its ports (472xx, 473xx) are below Windows' dynamic range, so Hyper-V and WSL don't reserve them.

With it open, `node agent.mjs` in another terminal plays an agent: it looks into what fails through `lazyrunner mcp`, and
lazyrunner's screen follows it (`F` takes the keys back).
