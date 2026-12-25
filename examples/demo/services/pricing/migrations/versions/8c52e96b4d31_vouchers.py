"""vouchers"""

import sqlalchemy as sa
from alembic import op

revision = "8c52e96b4d31"
down_revision = "3a1f0c7d2b10"


def upgrade() -> None:
    op.create_table(
        "vouchers",
        sa.Column("code", sa.String(20), primary_key=True),
        sa.Column("percent", sa.Integer, nullable=False),
    )


def downgrade() -> None:
    op.drop_table("vouchers")
