// Bluetooth Classic: the serial port macOS makes for a paired Shimmer (/dev/cu.Shimmer3-XXXX),
// opened as the Swift Capture app's SerialLink opens it (115200 baud, raw) and as hil/swift-usb
// reads its port: polled, without blocking, from the host's one loop. Opening the port makes the
// Bluetooth connection, which takes some seconds, or never completes for a unit that is off; so
// it opens on another thread, and is given up after a time.

import Darwin
import Foundation

struct LinkError: Error, CustomStringConvertible {
    let description: String
    init(_ description: String) { self.description = description }
}

private func errnoText() -> String {
    String(cString: strerror(errno))
}

/// A blocking open on another thread, given up after a time. A port that opens after it was given
/// up is closed at once, so that it does not hold the unit.
private final class Opener: @unchecked Sendable {
    private let lock = NSLock()
    private let done = DispatchSemaphore(value: 0)
    private var fd: Int32?
    private var failure = ""
    private var abandoned = false

    func open(_ path: String, timeoutS: Double) throws -> Int32 {
        DispatchQueue.global().async {
            let fd = Darwin.open(path, O_RDWR | O_NOCTTY)
            let failure = fd < 0 ? errnoText() : ""
            self.lock.lock()
            if self.abandoned {
                self.lock.unlock()
                if fd >= 0 {
                    Darwin.close(fd)
                }
                return
            }
            self.fd = fd
            self.failure = failure
            self.lock.unlock()
            self.done.signal()
        }
        _ = done.wait(timeout: .now() + timeoutS)
        lock.lock()
        defer { lock.unlock() }
        guard let fd else {
            abandoned = true
            throw LinkError("\(path) did not open in \(Int(timeoutS)) s")
        }
        guard fd >= 0 else {
            throw LinkError("cannot open \(path): \(failure)")
        }
        return fd
    }
}

final class SerialPort {
    let path: String
    private var fd: Int32 = -1

    init(path: String) {
        self.path = path
    }

    deinit {
        _ = close()
    }

    /// Opens the port, which connects to the unit; raw, 115200 baud, and reads that do not block.
    func open(timeoutS: Double = 45) throws {
        let fd = try Opener().open(path, timeoutS: timeoutS)
        var t = termios()
        guard tcgetattr(fd, &t) == 0 else {
            let why = errnoText()
            Darwin.close(fd)
            throw LinkError("tcgetattr on \(path) failed: \(why)")
        }
        cfmakeraw(&t)
        t.c_cflag |= tcflag_t(CLOCAL | CREAD)
        guard cfsetspeed(&t, speed_t(B115200)) == 0, tcsetattr(fd, TCSANOW, &t) == 0 else {
            let why = errnoText()
            Darwin.close(fd)
            throw LinkError("setting \(path) to 115200 baud failed: \(why)")
        }
        let flags = fcntl(fd, F_GETFL)
        guard flags >= 0, fcntl(fd, F_SETFL, flags | O_NONBLOCK) == 0 else {
            let why = errnoText()
            Darwin.close(fd)
            throw LinkError("making \(path) non-blocking failed: \(why)")
        }
        self.fd = fd
    }

    /// What has arrived since the last read; nil if nothing. Throws if the port has gone: the link
    /// is lost.
    func read() throws -> Data? {
        guard fd >= 0 else { throw LinkError("the port is closed") }
        var buffer = [UInt8](repeating: 0, count: 4096)
        let n = Darwin.read(fd, &buffer, buffer.count)
        if n > 0 {
            return Data(buffer[0..<n])
        }
        if n < 0 && (errno == EAGAIN || errno == EINTR) {
            return nil
        }
        throw LinkError(n == 0 ? "the serial port closed" : "reading the serial port failed: \(errnoText())")
    }

    /// Writes all of `data`, waiting up to `timeoutS` for the port to take it. Throws if it does
    /// not: the link is lost.
    func write(_ data: Data, timeoutS: Double = 2) throws {
        guard fd >= 0 else { throw LinkError("the port is closed") }
        let bytes = [UInt8](data)
        let end = Date().addingTimeInterval(timeoutS)
        var offset = 0
        while offset < bytes.count {
            let n = bytes[offset...].withUnsafeBufferPointer { Darwin.write(fd, $0.baseAddress!, $0.count) }
            if n > 0 {
                offset += n
            } else if n < 0 && (errno == EAGAIN || errno == EINTR) {
                guard Date() < end else { throw LinkError("the serial port took no bytes for \(timeoutS) s") }
                usleep(1_000)
            } else {
                throw LinkError("writing the serial port failed: \(errnoText())")
            }
        }
    }

    /// Closes the port; why it did not close cleanly, or nil. Calling it again does nothing.
    @discardableResult
    func close() -> String? {
        guard fd >= 0 else { return nil }
        let result = Darwin.close(fd)
        fd = -1
        return result == 0 ? nil : errnoText()
    }
}
