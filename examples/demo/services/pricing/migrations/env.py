"""Alembic on the service's own database."""

from alembic import context
from sqlalchemy import create_engine

import store

with create_engine(f"sqlite:///{store.FILE}").connect() as connection:
    context.configure(connection=connection, render_as_batch=True)
    with context.begin_transaction():
        context.run_migrations()
