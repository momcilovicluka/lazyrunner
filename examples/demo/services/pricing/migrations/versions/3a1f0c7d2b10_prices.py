"""prices"""

import sqlalchemy as sa
from alembic import op

revision = "3a1f0c7d2b10"
down_revision = None

# VASE-09 costs nothing, on purpose: quoting it fails.
PRICES = {"MUG-01": "12.50", "TEE-07": "24.60", "CAP-03": "18.00", "BAG-11": "39.90", "VASE-09": "0.00"}


def upgrade() -> None:
    prices = op.create_table(
        "prices",
        sa.Column("sku", sa.String(20), primary_key=True),
        sa.Column("price", sa.String(12), nullable=False),
    )
    op.bulk_insert(prices, [{"sku": sku, "price": price} for sku, price in PRICES.items()])


def downgrade() -> None:
    op.drop_table("prices")
