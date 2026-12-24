//! Python's side of the code map: its projects and modules, and which imports are links.

use super::super::shop::Shop;
use super::*;

const PYTHON: &str = "python";

fn imports(text: &str) -> Vec<String> {
    parse(text).imports.into_iter().map(|(import, _)| import).collect()
}

fn orders() -> Shop {
    let files = [
        ("orders/pyproject.toml", "[project]\nname = \"orders\"\n[tool.ruff]\nline-length = 100"),
        ("orders/src/orders/__init__.py", ""),
        ("orders/src/orders/main.py", "from fastapi import FastAPI\nfrom orders.cart import rate\nfrom . import db\n"),
        ("orders/src/orders/db.py", "import sqlalchemy"),
        ("orders/src/orders/cart/__init__.py", ""),
        ("orders/src/orders/cart/rate.py", "from ..db import session\nfrom shop_money.round import up"),
        ("orders/tests/test_rate.py", "from orders.cart.rate import rate"),
        ("money/pyproject.toml", "[tool.poetry]\nname = \"shop-money\""),
        ("money/shop_money/__init__.py", ""),
        ("money/shop_money/round.py", ""),
    ];
    Shop::new("code-python", &files).app("orders", PYTHON, "orders", "uvicorn orders.main:app")
}

#[test]
fn imports_are_read_in_every_form_and_not_from_text() {
    let text = "\"\"\"Rates.\n\nimport a_docstring\n\"\"\"\nimport os, shop.cart as cart\n# import a_comment\ntry: import fast\nexcept ImportError: pass\nfrom shop.db import (\n    session,  # the session\n    Base as B,\n)\nfrom .. import tax, \\\n    round\nfrom .a import *\nx = 'import a_string'; import json\ndef f():\n    from ...far import thing\n";
    let expected = [
        "...far:thing",
        "..:round",
        "..:tax",
        ".a:*",
        "fast",
        "json",
        "os",
        "shop.cart",
        "shop.db:Base",
        "shop.db:session",
    ];
    assert_eq!(imports(text), expected);
    assert_eq!(imports("importlib.reload(x)\nfrom_import = 1\nimported = 2\nyield from x"), [""; 0]);
    assert_eq!(imports(&text.replace('\n', "\r\n")), expected, "with Windows' line ends");
}

#[test]
fn projects_are_linked_by_the_packages_they_import_and_their_modules_inside_them() {
    let map = orders().map();
    assert_eq!(map.projects(), ["orders app 6", "shop-money library 2"]);
    assert_eq!(map.links(), ["orders > shop-money"]);
    assert_eq!(map.inside("orders"), ["orders", "orders.cart", "orders.db", "orders.main", "tests"]);
    let expected = [
        "orders.cart > orders.db",
        "orders.cart > shop-money*",
        "orders.main > orders.cart",
        "orders.main > orders.db",
        "tests > orders.cart",
    ];
    assert_eq!(map.uses("orders"), expected);
    assert_eq!(map.of("orders"), ["orders", "shop-money"]);
}

#[test]
fn a_file_goes_to_its_module_and_a_part_opens_its_file_or_folder() {
    let shop = orders();
    let map = shop.map().0;
    let named = |file: &str| map.by_file(file).map(|at| map.parts[at].name.as_str());
    assert_eq!((named("rate.py"), named("db.py")), (Some("orders.cart"), Some("orders.db")));
    let path = |name: &str| relative(&shop.root, &map.parts[map.named(name).expect(name)].path);
    assert_eq!(path("orders.db"), "orders/src/orders/db.py");
    assert_eq!(path("orders.cart"), "orders/src/orders/cart");
    assert_eq!(path("shop-money"), "money/pyproject.toml");
}

#[test]
fn without_a_pyproject_an_apps_packages_are_projects_and_so_is_the_rest() {
    let files = [
        ("site/manage.py", "import settings"),
        ("site/settings.py", ""),
        ("site/cart/__init__.py", ""),
        ("site/cart/views.py", "from cart.models import Cart\nfrom stock import models as stock"),
        ("site/cart/models.py", ""),
        ("site/stock/__init__.py", ""),
        ("site/stock/models.py", "import settings\nfrom cart import missing"),
        ("scripts/clean.py", "import cart"),
    ];
    let map = Shop::new("code-python-plain", &files).app("site", PYTHON, "site", "python manage.py runserver").map();
    assert_eq!(map.projects(), ["cart library 3", "site app 2", "stock library 2"], "scripts/ is no app's");
    assert_eq!(map.links(), ["cart > stock", "stock > cart", "stock > site"]);
    assert_eq!(map.uses("cart"), ["cart.views > cart.models", "cart.views > stock*"]);
    assert_eq!(map.of("site"), ["cart", "site", "stock"]);
}

#[test]
fn a_name_two_services_have_is_each_ones_own_and_a_module_no_project_has_is_left_out() {
    let service = |name: &str| {
        [
            (format!("{name}/main.py"), "import app.db\nimport redis\nimport app.gone"),
            (format!("{name}/app/__init__.py"), ""),
            (format!("{name}/app/db.py"), ""),
        ]
    };
    let mail = Shop::new("code-python-two", &[("mail/redis.py", ""), ("mail/main.py", "from app import db")]);
    let shop = ["orders", "payments"]
        .iter()
        .flat_map(|name| service(name))
        .fold(mail, |shop, (file, text)| shop.with(&file, text));
    let shop =
        ["orders", "payments", "mail"].iter().fold(shop, |shop, name| shop.app(name, PYTHON, name, "python main.py"));
    let map = shop.map();
    let expected = ["mail app 2", "orders app 1", "orders/app library 2", "payments app 1", "payments/app library 2"];
    assert_eq!(map.projects(), expected);
    assert_eq!(map.links(), ["orders > orders/app", "payments > payments/app"]);
    assert_eq!(map.apps(), [""; 0], "none uses another's");
}

#[test]
fn a_package_two_projects_have_is_neithers_and_tests_make_no_link_between_projects() {
    let map = orders()
        .with("money/tests/test_round.py", "import orders.db")
        .with("mail/pyproject.toml", "[project]\nname = \"mail\"")
        .with("mail/mail/__init__.py", "import common")
        .with("a/pyproject.toml", "[project]\nname = \"a\"")
        .with("a/common/__init__.py", "")
        .with("b/pyproject.toml", "[project]\nname = \"b\"")
        .with("b/common/__init__.py", "")
        .with("linter/pyproject.toml", "[tool.ruff]\nline-length = 100")
        .with("linter/x.py", "")
        .map();
    assert_eq!(map.links(), ["orders > shop-money"]);
    assert_eq!(map.uses("shop-money"), ["tests > orders*"], "inside, it shows");
    assert!(map.0.named("linter").is_none(), "it only sets up a tool");
}

#[test]
fn an_app_at_the_root_has_the_files_no_project_has_and_a_script_finds_its_folder() {
    let map = orders()
        .with("tools/load.py", "import helper\nimport nothing")
        .with("tools/helper.py", "")
        .app("jobs", PYTHON, "", "python tools/load.py")
        .map();
    assert_eq!(map.of("jobs"), ["shop"]);
    assert_eq!(map.inside("shop"), ["tools.helper", "tools.load"]);
    assert_eq!(map.uses("shop"), ["tools.load > tools.helper"]);
}

#[test]
fn nothing_outside_the_repo_is_read() {
    let map = Shop::new("code-python-out", &[("app/main.py", "from ....outside import a\nimport outside")])
        .beside("outside/pyproject.toml", "[project]\nname = \"outside\"")
        .beside("outside/outside/__init__.py", "")
        .app("app", PYTHON, "app", "python main.py")
        .app("out", PYTHON, "../outside", "python -m outside")
        .map();
    assert_eq!(map.projects(), ["app app 1"]);
    assert_eq!((map.links(), map.of("out")), (Vec::new(), Vec::new()));
}

#[test]
fn a_rule_and_a_cycle_are_told_for_python_as_for_the_others() {
    let map = orders().with("money/shop_money/back.py", "import orders.db").layer("shop-*", "orders").map().0;
    let (projects, links) = map.level(None);
    assert_eq!(map.cycles(&projects, &links).len(), 1);
    assert_eq!(map.breaks.len(), 1);
    assert_eq!(map.breaks[0].why, "shop-money must not reference orders (the profile's layers)");
}
