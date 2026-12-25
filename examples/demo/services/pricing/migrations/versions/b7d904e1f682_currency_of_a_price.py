"""currency of a price"""

import sqlalchemy as sa
from alembic import op

revision = "b7d904e1f682"
down_revision = "8c52e96b4d31"


def upgrade() -> None:
    op.add_column("prices", sa.Column("currency", sa.String(3), nullable=False, server_default="EUR"))


def downgrade() -> None:
    with op.batch_alter_table("prices") as prices:
        prices.drop_column("currency")
