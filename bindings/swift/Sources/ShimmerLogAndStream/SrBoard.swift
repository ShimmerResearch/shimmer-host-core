import CShimmerHostCore
import Foundation
import ShimmerHostCore

/// A board a host offers when it programs a sensor's SR number, its identity (C ABI 24):
/// `LogAndStreamProtocol.writeExpansionBoard` and `DockProtocol.writeExpansionBoard` program one.
public struct SrBoard: Equatable, Sendable {
    /// The SR number, e.g. 47.
    public var id: Int
    /// "ECG/EMG/Resp" (the Java driver's ShimmerVerDetails.mMapOfShimmerHardware).
    public var name: String
    /// "ECG/EMG/Resp (SR47)", as Consensys lists the boards.
    public var label: String

    public init(id: Int, name: String, label: String) {
        self.id = id
        self.name = name
        self.label = label
    }

    /// The boards to offer for a device of `hardwareVersion`, in SR order: for a Shimmer3R (10) its
    /// five fourth-generation boards (SR31, SR38, SR47, SR48, SR49); for any other value, a Shimmer3
    /// or a hardware not known, the Shimmer3's sensor boards, never a dock or the Span.
    public static func list(forHardwareVersion hardwareVersion: UInt32) -> [SrBoard] {
        (0..<shimmer_host_core_logandstream_sr_board_count(hardwareVersion)).map { i in
            SrBoard(
                id: Int(shimmer_host_core_logandstream_sr_board_id(hardwareVersion, i)),
                name: string(shimmer_host_core_logandstream_sr_board_name(hardwareVersion, i)) ?? "",
                label: string(shimmer_host_core_logandstream_sr_board_label(hardwareVersion, i)) ?? ""
            )
        }
    }
}
