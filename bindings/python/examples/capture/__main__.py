"""LogAndStream Capture: Shimmer3 and Shimmer3R devices over BLE or Bluetooth Classic, several at
once, through shimmer-logandstream, the way Shimmer Capture and shimmer-capture-web do it.

    pip install -e .[capture]
    python examples/capture

BLE comes from a scan. Bluetooth Classic uses the serial port the operating system made for a
paired device (on Windows a COM port, on macOS /dev/cu.<name>, on Linux /dev/rfcomm<n> once bound).
Each device's row shows how its samples are arriving; the Reception tab charts it each second.

With --self-test it checks, with no device and no Bluetooth, that the window builds and draws and
that the serial ports can be listed, then exits: 0 if so. CI runs it off-screen on every OS
(QT_QPA_PLATFORM=offscreen).
"""

import sys
import traceback

from PySide6.QtCore import QTimer
from PySide6.QtWidgets import QApplication

from links import list_classic_ports
from window import CaptureWindow


def main() -> int:
    app = QApplication(sys.argv)
    app.setApplicationName("LogAndStream Capture")
    window = CaptureWindow()
    window.show()
    if "--self-test" in sys.argv[1:]:
        QTimer.singleShot(1000, lambda: app.exit(self_test(window)))
    return app.exec()


def self_test(window: CaptureWindow) -> int:
    try:
        if window.grab().isNull():
            raise RuntimeError("the window did not draw")
        ports = list_classic_ports()
        print(f"self-test: the window drew; {len(ports)} Bluetooth Classic port(s) listed", flush=True)
        print(window.summary(), flush=True)
        window.close()
        return 0
    except Exception:
        traceback.print_exc()
        return 1


if __name__ == "__main__":
    sys.exit(main())
