"""The service's log: on its console and, when something says where to, as structured events over OpenTelemetry."""

import logging
import os

LOGS_ENDPOINT = "OTEL_EXPORTER_OTLP_LOGS_ENDPOINT"


def setup() -> None:
    logging.basicConfig(level=logging.INFO, format="%(levelname)s:     %(message)s")
    if LOGS_ENDPOINT not in os.environ:
        return
    from opentelemetry.exporter.otlp.proto.http._log_exporter import OTLPLogExporter
    from opentelemetry.sdk._logs import LoggerProvider, LoggingHandler
    from opentelemetry.sdk._logs.export import BatchLogRecordProcessor
    from opentelemetry.sdk.resources import Resource

    provider = LoggerProvider(Resource.create({"service.name": "pricing"}))
    provider.add_log_record_processor(BatchLogRecordProcessor(OTLPLogExporter()))
    handler = LoggingHandler(logger_provider=provider)
    for name in ("pricing", "uvicorn.error"):  # the second logs a request's unhandled exception
        logging.getLogger(name).addHandler(handler)
