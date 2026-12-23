"""The shimmer-host-core library, the one implementation of Shimmer's device protocols that every
platform uses, here through its C ABI. The package is laid out by product family, and this top
level holds what more than one family uses.

    ==============================================  =================================
    Product                                         Package
    ==============================================  =================================
    Shimmer3 and Shimmer3R, and their single docks  ``shimmer_host_core.logandstream``
    Consensys Base6 and Base15 docks                ``shimmer_host_core.smartdock``
    Verisense                                       ``shimmer_host_core.verisense``
    NeuroLynQ (its Span)                            ``shimmer_host_core.neurolynq``
    A Shimmer3R's Bluetooth module (IF820) update   ``shimmer_host_core.if820``
    ==============================================  =================================

    from shimmer_host_core import EventType, State
    from shimmer_host_core.logandstream import LogAndStreamProtocol, Session

Common to them, here:

- What a protocol gives a host: its ``State``, the ``Event``s it reports (``EventType``) and the
  ``Output`` of each call, the ``Battery`` a BATTERY event carries, and the two clocks every call
  takes (``monotonic_ms``, ``wall_ms``).
- A link that is lost (the device out of range or switched off) is reconnected by the host, a new
  link to the same device each try: a ``Reconnector``, made when it is lost, says when to start each
  try, when to release one that overran, and when to give up (``ReconnectPolicy``).
- How fast a device's clock runs against this host's: a ``ClockDriftMonitor`` is given each reading
  of the device's clock, fits the drift in ppm, and tells this host's clock being set from the
  device's clock stepping (``ClockDriftEvent``, ``ClockDriftReading``).
- A Shimmer, a dock, a base or a Verisense with no hardware: ``RecordedSensor``, the library's
  recorded sensor, answers from the conformance traces it is given, and keeps what a device keeps
  across the links (``TraceSensor``) a host opens to it; its test hooks hold, fail, push and drop.
- The report a factory test printed is read test by test by ``FactoryTestReport``
  (``FactoryTestReport.parse`` a Shimmer3's or Shimmer3R's, ``parse_verisense`` a Verisense's); a
  test's ``FactoryTestOutcome`` and the report's ``FactoryTestVerdict`` are here too.
- The records a one-shot file reader returns: ``FileRecords``.
- A ``Setting`` and its ``SettingOption``s, as a configuration lists them.
- A Lab Streaming Layer stream's stamps and outlet: a ``StreamClock`` maps a sample's time on the
  device's clock to the host's, a ``StreamDescription`` is the stream's name, channels and
  metadata, and a ``LslOutlet`` publishes it where the library was built with liblsl
  (``LslOutlet.available()``). A Shimmer3 or Shimmer3R's description is
  ``shimmer_host_core.logandstream.describe_stream(protocol)``.
- Bluetooth LE through bleak (``pip install shimmer-host-core[ble]``): ``BleLink`` reaches a
  device by the serial services (``GattProfile``s) it is given, and ``matches_name`` and
  ``shown_name`` read the names a scan gives.
- A serial port through pyserial (``pip install shimmer-host-core[serial]``): ``SerialLink`` is a
  paired device's Bluetooth Classic port, and ``UsbSerialLink`` a USB port that speaks the dock
  protocol (``shimmer_host_core.serial``).

``library_version()`` says which library is loaded; ``python -m shimmer_host_core`` says where from.
"""

from . import _native
from .ble import BleLink, GattProfile, matches_name, shown_name
from .clock import monotonic_ms, wall_ms
from .clock_drift import ClockDriftEvent, ClockDriftEventKind, ClockDriftMonitor, ClockDriftReading
from .events import Battery, Event, EventType, Output, State
from .factory_test_report import FactoryTestOutcome, FactoryTestReport, FactoryTestVerdict, FailedTest, TestResult
from .file_records import FileRecords
from .lsl import LslOutlet, StreamChannel, StreamClock, StreamDescription, local_clock
from .reconnect import (
    AbandonReason,
    ReconnectAction,
    ReconnectActionKind,
    ReconnectOutcome,
    ReconnectPolicy,
    Reconnector,
)
from .recorded_sensor import HeldReplies, RecordedSensor, RecordedUpdateChannel, TraceSensor
from .serial import SerialLink, UsbSerialLink
from .setting import Setting, SettingOption


def library_version() -> str:
    """The core library's version, e.g. "0.1.0"."""
    return _native.lib().shimmer_host_core_version().decode()


__all__ = [
    "AbandonReason",
    "Battery",
    "BleLink",
    "ClockDriftEvent",
    "ClockDriftEventKind",
    "ClockDriftMonitor",
    "ClockDriftReading",
    "Event",
    "EventType",
    "FactoryTestOutcome",
    "FactoryTestReport",
    "FactoryTestVerdict",
    "FailedTest",
    "FileRecords",
    "GattProfile",
    "HeldReplies",
    "LslOutlet",
    "Output",
    "ReconnectAction",
    "ReconnectActionKind",
    "ReconnectOutcome",
    "ReconnectPolicy",
    "Reconnector",
    "RecordedSensor",
    "RecordedUpdateChannel",
    "SerialLink",
    "Setting",
    "SettingOption",
    "State",
    "StreamChannel",
    "StreamClock",
    "StreamDescription",
    "TestResult",
    "TraceSensor",
    "UsbSerialLink",
    "library_version",
    "matches_name",
    "monotonic_ms",
    "shown_name",
    "wall_ms",
]
__version__ = "0.1.0"
