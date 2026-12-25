"""The prices, in a SQLite file that Alembic's migrations make (`M` in lazyrunner)."""

import os
import sqlite3
from contextlib import closing
from decimal import Decimal
from pathlib import Path

FILE = Path(os.environ.get("PRICING_DB", Path(__file__).with_name("pricing.db")))


class NotMigrated(Exception):
    """The database has no prices table yet."""


def _rows(sql: str, *values: str) -> list[tuple]:
    with closing(sqlite3.connect(FILE)) as database:
        try:
            return database.execute(sql, values).fetchall()
        except sqlite3.OperationalError as error:
            if "no such table" in str(error):
                raise NotMigrated from error
            raise


def prices() -> dict[str, Decimal]:
    return {sku: Decimal(price) for sku, price in _rows("SELECT sku, price FROM prices ORDER BY sku")}


def price(sku: str) -> Decimal | None:
    found = _rows("SELECT price FROM prices WHERE sku = ?", sku)
    return Decimal(found[0][0]) if found else None
