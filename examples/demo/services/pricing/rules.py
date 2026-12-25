"""What a basket costs."""

from decimal import ROUND_HALF_UP, Decimal

VAT = Decimal("0.20")
CENT = Decimal("0.01")


def with_vat(net: Decimal) -> Decimal:
    return (net * (1 + VAT)).quantize(CENT, ROUND_HALF_UP)


def discount(quantity: int) -> Decimal:
    """Ten of a kind are 10% off, fifty 20%."""
    if quantity >= 50:
        return Decimal("0.20")
    return Decimal("0.10") if quantity >= 10 else Decimal(0)


def line_total(price: Decimal, quantity: int) -> Decimal:
    if price <= 0:
        raise ValueError(f"a price of {price} can't be quoted")
    return with_vat(price * quantity * (1 - discount(quantity)))
