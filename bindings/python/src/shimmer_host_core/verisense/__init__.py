"""Verisense: its own protocol over BLE, its session, its firmware update, its data and calibration,
and what a host does around one.

    from shimmer_host_core.verisense import VerisenseMessages, VerisenseSession

A Verisense speaks its own protocol over BLE: ``VerisenseMessages`` builds its requests, joins the
messages it sends from its notifications, and reads their payloads as named fields
(``VerisensePayload``); ``VerisenseOperationalConfig`` edits its operational configuration. Its data
is decoded into ``VerisenseDataBlock``s of samples: streamed, by ``VerisenseDataStream``; logged, in
the files ``VerisenseDataFile`` reads.

A Verisense on one link is driven by ``VerisenseSession`` (its bootstrap, streaming, the operational
configuration's write and the logged data's transfer), its connection retried by
``VerisenseConnectRetry``; its firmware updated by ``VerisenseDfu`` (and its bootloader entered by
``VerisenseDfu.buttonless``), the attempts weighed by ``VerisenseDfuAttempts``; and its calibration
blob read by ``VerisenseCalibration``, which a stream and a file's reader then calibrate with. From
READY a session also reads and writes the calibration blob, runs the MAX86xxx PPG LED test, sends
the debug commands (``VerisenseDebugCommand``) and runs the factory test report, each ending with
an OPERATION_RESULT; and it asks the device for its status, its clock and its BLE link's parameters
(``VerisenseQuery``) and sets its clock, each ending with a QUERY_RESULT. For production and service
it writes the production configuration ``VerisenseMessages.build_production_config`` builds, runs the
single hardware tests (``VerisenseHardwareTest``), asks for DFU mode, measures the link's throughput
and gives a Pulse+'s algorithm hub its firmware. What a host does around a Verisense (its advertised
name, its pairing PIN, the names of the files it syncs) is in ``utilities``.

The modules: ``messages`` (the protocol's messages, the operational configuration, the data and
the calibration), ``session``, ``dfu`` and ``utilities``.
"""

from . import utilities
from .dfu import (
    VerisenseDfu,
    VerisenseDfuAttempts,
    VerisenseDfuOutcome,
    VerisenseDfuRetry,
    VerisenseDfuStep,
)
from .messages import (
    VerisenseCalibration,
    VerisenseCalibrationBlock,
    VerisenseDataBlock,
    VerisenseDataChannel,
    VerisenseDataFile,
    VerisenseDataStream,
    VerisenseFilePayload,
    VerisenseImuCalibration,
    VerisenseMessages,
    VerisenseOperationalConfig,
    VerisensePayload,
    VerisensePayloadKind,
    VerisenseReceived,
    VerisenseRequest,
)
from .session import (
    VerisenseCause,
    VerisenseConnectRetry,
    VerisenseDebugCommand,
    VerisenseEventType,
    VerisenseHardwareTest,
    VerisenseLink,
    VerisenseOperation,
    VerisensePpgLedTestFailure,
    VerisenseQuery,
    VerisenseRetry,
    VerisenseSession,
    VerisenseSessionEvent,
    VerisenseSessionOutput,
    VerisenseSessionRequest,
    VerisenseThroughput,
    VerisenseWrite,
)
from .utilities import VerisenseAdvertisedName

__all__ = [
    "VerisenseAdvertisedName",
    "VerisenseCalibration",
    "VerisenseCalibrationBlock",
    "VerisenseCause",
    "VerisenseConnectRetry",
    "VerisenseDataBlock",
    "VerisenseDataChannel",
    "VerisenseDataFile",
    "VerisenseDataStream",
    "VerisenseDebugCommand",
    "VerisenseDfu",
    "VerisenseDfuAttempts",
    "VerisenseDfuOutcome",
    "VerisenseDfuRetry",
    "VerisenseDfuStep",
    "VerisenseEventType",
    "VerisenseFilePayload",
    "VerisenseHardwareTest",
    "VerisenseImuCalibration",
    "VerisenseLink",
    "VerisenseMessages",
    "VerisenseOperation",
    "VerisenseOperationalConfig",
    "VerisensePayload",
    "VerisensePayloadKind",
    "VerisensePpgLedTestFailure",
    "VerisenseQuery",
    "VerisenseReceived",
    "VerisenseRequest",
    "VerisenseRetry",
    "VerisenseSession",
    "VerisenseSessionEvent",
    "VerisenseSessionOutput",
    "VerisenseSessionRequest",
    "VerisenseThroughput",
    "VerisenseWrite",
    "utilities",
]
