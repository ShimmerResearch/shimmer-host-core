//! The LSL stream a Shimmer3 or Shimmer3R becomes: which channels are in it, how each is named and
//! typed, and the name and type of the stream, so that a Python, a Java and a C# outlet publish the
//! same stream.
//!
//! [`describe`]: a device's calibrated channels but [`is_excluded`] ones, named `Shimmer_XXXX` from
//! the MAC, of type [`STREAM_TYPE`] and with the MAC as `source_id`, as Consensys names its LSL
//! streams, so that consumers written for those find these. Each channel has its label (the Java
//! driver's name), unit and [`channel_type`]. The clock that stamps the samples is
//! `common::lsl::StreamClock`.

use crate::common::lsl::{StreamChannel, StreamDescription};
use crate::logandstream::model::{Channel, Format};

/// The stream's type: Consensys's for its LSL streams.
pub const STREAM_TYPE: &str = "Sensor_Data";

/// The `manufacturer` of `desc/acquisition`.
pub const MANUFACTURER: &str = "Shimmer";

/// Channels a stream leaves out: the timing ones, which the stream's timestamps carry, and the
/// host-side ones, which a host adds to every packet it receives and the device did not measure.
///
/// These are the names Consensys's `removeTimestampChannels` drops before it builds an LSL
/// stream (`Real_Time_Clock`, `Timestamp`, `System_Timestamp` and the two sync ones), with the
/// host-side ones added. `Clock 3_LSB`, the device's raw tick counter, is not on the list: Consensys
/// leaves it in its Shimmer3R streams as a `Timestamp` channel in `Ticks`, so a stream keeps it.
/// It is a 24-bit count at 32,768 Hz and wraps about every 8.5 minutes; float32 holds it exactly.
pub const EXCLUDED_CHANNELS: [&str; 10] = [
    "Timestamp",
    "Offset",
    "RealTime",
    "Real_Time_Clock",
    "Packet_Reception_Rate_Current",
    "Packet_Reception_Rate_Trial",
    "System_Timestamp",
    "Event_Marker",
    "System_Timestamp_Plot",
    "System_Timestamp_Plot_Zeroed",
];

/// Whether a stream leaves this channel out.
pub fn is_excluded(name: &str) -> bool {
    EXCLUDED_CHANNELS.contains(&name)
}

/// A channel's type for its LSL metadata: the GUI label of the sensor it belongs to, as Consensys
/// types its LSL channels (`AbstractConsensysApi.getMapOfChannelToSensorLabel`, which gives each
/// channel its enabled sensor's `mGuiFriendlyLabel`): `Low-Noise Accelerometer` for `Accel_LN_X`,
/// `Gyroscope`, `Magnetometer`, `Battery Voltage`, `GSR`, `ECG`, `Ext A7`, `PPG A12` and so on, the
/// labels of the Java driver's `GuiLabelSensors`.
///
/// The core names each channel for its sensor, so the name decides; where the driver has no
/// sensor for a channel (`Sound_Level`, the firmware's) the type is its name's first word.
/// Three unipolar inputs are named as custom by the decoder, so they are typed `Custom`. An ExG
/// channel's type is its chip's mode, which [`describe`] gives it; here it is the name's own.
pub fn channel_type(name: &'static str) -> &'static str {
    const LABELS: [(&str, &str); 24] = [
        ("Clock", "Timestamp"),
        ("Accel_LN_", "Low-Noise Accelerometer"),
        ("Accel_WR_", "Wide-Range Accelerometer"),
        ("Accel_HighG_", "High-G Accelerometer"),
        ("Accel_MPU_", "Alternative Accel"),
        ("Mag_Alt_", "Alternate Magnetometer"),
        ("Mag_MPU_", "Alternative Mag"),
        ("Mag_", "Magnetometer"),
        ("Gyro_", "Gyroscope"),
        ("Battery", "Battery Voltage"),
        ("Batt_Percentage", "Battery Voltage"),
        ("GSR_", "GSR"),
        ("Pressure_", "Pressure & Temperature"),
        ("Temperature_", "Pressure & Temperature"),
        ("Bridge_Amp_", "Bridge Amplifier+"),
        ("Resistance_Amp", "Resistance Amp"),
        ("Skin_Temperature", "Skin Temperature"),
        ("ECGtoHR", "ECG To HR"),
        ("ECG_RESP_", "Respiration"),
        ("ECG_", "ECG"),
        ("EMG_", "EMG"),
        ("Test_", "ExG Test"),
        ("ExG", "Custom"),
        ("Sound_Level", "Sound_Level"),
    ];
    // The ADCs and the PPGs on them are labelled with their pin: "Ext A7", "Int A12", "PPG1 A13".
    // The Shimmer3R's pins are its own (A0 to A3), and its PPG labels follow the same pattern.
    const PINS: [(&str, &str); 25] = [
        ("Ext_Exp_A7", "Ext A7"),
        ("Ext_Exp_A6", "Ext A6"),
        ("Ext_Exp_A15", "Ext A15"),
        ("Ext_Exp_A0", "Ext A0"),
        ("Ext_Exp_A1", "Ext A1"),
        ("Ext_Exp_A2", "Ext A2"),
        ("Int_Exp_A1", "Int A1"),
        ("Int_Exp_A12", "Int A12"),
        ("Int_Exp_A13", "Int A13"),
        ("Int_Exp_A14", "Int A14"),
        ("Int_Exp_A0", "Int A0"),
        ("Int_Exp_A2", "Int A2"),
        ("Int_Exp_A3", "Int A3"),
        ("PPG_A12", "PPG A12"),
        ("PPG_A13", "PPG A13"),
        ("PPG1_A12", "PPG1 A12"),
        ("PPG1_A13", "PPG1 A13"),
        ("PPG2_A1", "PPG2 A1"),
        ("PPG2_A14", "PPG2 A14"),
        ("PPG_A0", "PPG A0"),
        ("PPG_A1", "PPG A1"),
        ("PPG1_A0", "PPG1 A0"),
        ("PPG1_A1", "PPG1 A1"),
        ("PPG2_A3", "PPG2 A3"),
        ("PPG2_A2", "PPG2 A2"),
    ];
    if let Some(&(_, label)) = PINS.iter().find(|(n, _)| *n == name) {
        return label;
    }
    LABELS
        .iter()
        .find(|(prefix, _)| name.starts_with(prefix))
        .map(|&(_, label)| label)
        .unwrap_or_else(|| name.split(['_', ' ']).next().unwrap_or(name))
}

/// Whether a channel is one of an ExG chip's: its status or a decoded channel.
fn is_exg_channel(name: &str) -> bool {
    ["ECG_", "EMG_", "Test_", "ExG"]
        .iter()
        .any(|prefix| name.starts_with(prefix))
}

/// The ExG sensor's label for a stream whose channels are these: the mode the chips are in, which
/// the decoder's channel names show. Consensys types every ExG channel with it, a chip's status
/// channel and, in respiration, the ECG channels too (recordings of a Shimmer3R in each mode).
/// `None` where the stream has no ExG channel.
fn exg_mode_label(names: &[&str]) -> Option<&'static str> {
    let has = |prefix: &str| names.iter().any(|n| n.starts_with(prefix));
    if has("ECG_RESP_") {
        Some("Respiration")
    } else if has("EMG_") {
        Some("EMG")
    } else if has("Test_") {
        Some("ExG Test")
    } else if has("ExG") {
        Some("Custom")
    } else if has("ECG_") {
        Some("ECG")
    } else {
        None
    }
}

/// What [`describe`] is given beyond the channels.
#[derive(Debug, Clone, Default)]
pub struct DescribeInput<'a> {
    /// The device's MAC address, any case, with or without `:` or `-` separators; empty or `None`
    /// where unknown.
    pub mac: Option<&'a str>,
    pub sampling_rate: f64,
    /// The handshake's summary, whose first comma-separated part names the model.
    pub identity: Option<&'a str>,
    pub firmware: Option<&'a str>,
    /// The stream's name where not `Shimmer_XXXX` from the MAC.
    pub name: Option<&'a str>,
    /// The stream's type where not [`STREAM_TYPE`].
    pub stream_type: Option<&'a str>,
}

/// The stream for a device with these channels (`DeviceModel::channels`): its calibrated channels
/// but [`is_excluded`] ones, named `Shimmer_XXXX` from the last four characters of the MAC unless
/// a name is given, with the MAC as its source_id (the name where there is none).
pub fn describe(channels: &[Channel], input: &DescribeInput) -> StreamDescription {
    let mut picked: Vec<StreamChannel> = channels
        .iter()
        .enumerate()
        .filter(|(_, c)| c.format == Format::Calibrated && !is_excluded(c.name))
        .map(|(index, c)| StreamChannel {
            index,
            label: c.name,
            unit: c.units,
            channel_type: channel_type(c.name),
        })
        .collect();
    let names: Vec<&str> = picked.iter().map(|c| c.label).collect();
    if let Some(label) = exg_mode_label(&names) {
        for c in picked.iter_mut().filter(|c| is_exg_channel(c.label)) {
            c.channel_type = label;
        }
    }
    // Hex digits only, upper case: a MAC given as 00:06:66:6E:24:AB or 00-06-66-6E-24-AB is the same
    // device, and its name and source_id must not carry the separators.
    let mac = input
        .mac
        .map(|m| {
            m.chars()
                .filter(char::is_ascii_hexdigit)
                .collect::<String>()
                .to_uppercase()
        })
        .filter(|m| !m.is_empty());
    // An empty name or type is "not given", as an empty MAC or firmware is.
    let given = input.name.filter(|n| !n.is_empty());
    let name = match (given, &mac) {
        (Some(n), _) => n.to_string(),
        (None, Some(m)) => {
            let tail: Vec<char> = m.chars().rev().take(4).collect();
            format!("Shimmer_{}", tail.into_iter().rev().collect::<String>())
        }
        (None, None) => "Shimmer".to_string(),
    };
    let mut acquisition = vec![("manufacturer", MANUFACTURER.to_string())];
    if let Some(identity) = input.identity.filter(|s| !s.is_empty()) {
        acquisition.push((
            "model",
            identity.split(',').next().unwrap_or("").trim().to_string(),
        ));
    }
    if let Some(m) = &mac {
        acquisition.push(("serial_number", m.clone()));
    }
    if let Some(f) = input.firmware.filter(|s| !s.is_empty()) {
        acquisition.push(("firmware", f.to_string()));
    }
    StreamDescription {
        source_id: mac.unwrap_or_else(|| name.clone()),
        name,
        stream_type: input
            .stream_type
            .filter(|t| !t.is_empty())
            .unwrap_or(STREAM_TYPE)
            .to_string(),
        // 0 is LSL's irregular rate: a device whose configuration holds a divider of 0 has no rate.
        nominal_rate: if input.sampling_rate.is_finite() {
            input.sampling_rate
        } else {
            0.0
        },
        channels: picked,
        acquisition,
    }
}
