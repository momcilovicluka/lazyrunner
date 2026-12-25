"""The demo shop's prices: a FastAPI service on a SQLite database."""

import logging
from decimal import Decimal

from fastapi import FastAPI, HTTPException, Request
from fastapi.responses import JSONResponse
from pydantic import BaseModel, Field

import rules
import store
import telemetry

telemetry.setup()
log = logging.getLogger("pricing.api")
app = FastAPI(title="Pricing")


class Line(BaseModel):
    sku: str
    quantity: int = Field(gt=0)


@app.exception_handler(store.NotMigrated)
def not_migrated(request: Request, _: store.NotMigrated) -> JSONResponse:
    log.warning("No prices yet: M, then u, applies the migrations", extra={"Path": request.url.path})
    return JSONResponse({"detail": "the database isn't migrated yet"}, status_code=503)


@app.get("/")
def root() -> str:
    return "Pricing API"


@app.get("/api/prices")
def every_price() -> dict[str, Decimal]:
    """Every price"""
    found = store.prices()
    log.info("Listed %d prices", len(found), extra={"Count": len(found)})
    return found


@app.get("/api/quotes/{sku}")
def quote(sku: str, quantity: int = 1) -> dict[str, str | int | Decimal]:
    """What so many of one cost, with VAT"""
    price = store.price(sku)
    if price is None:
        log.warning("No price for %s", sku, extra={"Sku": sku})
        raise HTTPException(404, f"no price for {sku}")
    total = rules.line_total(price, quantity)
    log.info("Quoted %d x %s: %s", quantity, sku, total, extra={"Sku": sku, "Quantity": quantity, "Total": str(total)})
    return {"sku": sku, "quantity": quantity, "total": total}


@app.post("/api/quotes")
def basket(lines: list[Line]) -> dict[str, Decimal]:
    """What a basket costs"""
    prices = store.prices()
    return {"total": sum((rules.line_total(prices[line.sku], line.quantity) for line in lines), Decimal(0))}
