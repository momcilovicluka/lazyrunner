from decimal import Decimal

import pytest

import rules


def test_adds_the_vat():
    assert rules.with_vat(Decimal("12.50")) == Decimal("15.00")


@pytest.mark.parametrize(("quantity", "off"), [(1, "0"), (10, "0.10"), (50, "0.20")])
def test_more_of_a_kind_cost_less(quantity, off):
    assert rules.discount(quantity) == Decimal(off)


def test_a_line_is_discounted_before_the_vat():
    assert rules.line_total(Decimal("10"), 10) == Decimal("108.00")


def test_refuses_a_price_of_nothing():
    with pytest.raises(ValueError, match="can't be quoted"):
        rules.line_total(Decimal(0), 1)
