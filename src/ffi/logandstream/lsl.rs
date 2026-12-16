//! A Shimmer3 or Shimmer3R's LSL stream, in the C ABI: the description a connected device becomes.
//! The description's accessors, the clock and the outlet are in `ffi::common::lsl`.

use std::ffi::c_char;
use std::ptr;

use super::super::common::ShimmerStreamDescription;
use crate::ffi::*;
use crate::logandstream::lsl::{describe, DescribeInput};

/// The stream a device with a finished handshake becomes in LSL: its calibrated channels but the
/// timing and host-side ones, named `Shimmer_XXXX` from the last four digits of its MAC address
/// and typed `Sensor_Data` as Consensys names its streams, with the MAC as `source_id`, each
/// channel with its label (the Java driver's name), unit and type, and the `desc/acquisition`
/// fields: manufacturer, model (the hardware's name, e.g. "Shimmer3R GSR+ (SR48-8-1)"), the MAC
/// as serial_number, and the firmware ("LogAndStream v1.01.016"). `name` and `stream_type`
/// replace the first two where not null.
///
/// Null for a null handle, and until the handshake has read the channel list. Free it with
/// `shimmer_host_core_stream_description_free`. The description holds the channel indices, the
/// count and the rate as they are now: after a configuration write that changes them, describe
/// again and reopen the outlet.
///
/// # Safety
/// `name` and `stream_type` must each be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_stream_describe(
    p: *mut ShimmerLogAndStream,
    name: *const c_char,
    stream_type: *const c_char,
) -> *mut ShimmerStreamDescription {
    let (name, stream_type) = (host_str(name), host_str(stream_type));
    with(p, ptr::null_mut(), |p| {
        let channels = p.protocol.channels();
        if channels.is_empty() {
            return ptr::null_mut();
        }
        let model = p.protocol.model();
        let (identity, firmware, mac) = (
            model.hardware_text(),
            model.firmware_version_text(),
            model.mac_address(),
        );
        let description = describe(
            channels,
            &DescribeInput {
                mac: mac.as_deref(),
                sampling_rate: p.protocol.sampling_rate(),
                identity: Some(&identity),
                firmware: Some(&firmware),
                name,
                stream_type,
            },
        );
        ShimmerStreamDescription::boxed(description)
    })
}
