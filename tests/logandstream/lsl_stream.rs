//! The LSL stream a Shimmer3 or Shimmer3R becomes (`shimmer_host_core::logandstream::lsl`): the
//! description of a device's channels.

use shimmer_host_core::logandstream::lsl::{channel_type, describe, DescribeInput, STREAM_TYPE};
use shimmer_host_core::logandstream::model::{Channel, Format};

#[test]
fn a_channels_type_is_its_sensors_gui_label() {
    for (name, expected) in [
        ("Accel_LN_X", "Low-Noise Accelerometer"),
        ("Accel_WR_Z", "Wide-Range Accelerometer"),
        ("Accel_HighG_X", "High-G Accelerometer"),
        ("Accel_MPU_X", "Alternative Accel"),
        ("Gyro_Y", "Gyroscope"),
        ("Mag_Z", "Magnetometer"),
        ("Mag_Alt_Y", "Alternate Magnetometer"),
        ("Mag_MPU_Y", "Alternative Mag"),
        ("GSR_Skin_Conductance", "GSR"),
        ("PPG_A13", "PPG A13"),
        ("PPG2_A14", "PPG2 A14"),
        ("Resistance_Amp", "Resistance Amp"),
        ("Skin_Temperature", "Skin Temperature"),
        ("Bridge_Amp_High", "Bridge Amplifier+"),
        ("ECG_RESP_24BIT", "Respiration"),
        ("Test_CHIP1_CH1_16BIT", "ExG Test"),
        ("ECGtoHR_FW", "ECG To HR"),
        ("Sound_Level", "Sound_Level"),
        ("ECG_LL-RA_24BIT", "ECG"),
        ("EMG_CH1_24BIT", "EMG"),
        ("ExG1_CH1_24BIT", "Custom"),
        ("Batt_Percentage", "Battery Voltage"),
        ("Battery", "Battery Voltage"),
        ("Ext_Exp_A7", "Ext A7"),
        ("Ext_Exp_A0", "Ext A0"),
        ("Int_Exp_A12", "Int A12"),
        ("Pressure_BMP280", "Pressure & Temperature"),
        ("Temperature_BMP280", "Pressure & Temperature"),
    ] {
        assert_eq!(channel_type(name), expected, "{name}");
    }
}

/// What Consensys wrote for a Shimmer3R's ExG channels in each mode (its recordings, one per mode):
/// every ExG channel, a chip's status included, carries the mode's label, and respiration's ECG
/// channels are respiration too.
#[test]
fn every_exg_channel_is_typed_by_the_chips_mode() {
    use Format::Calibrated as C;
    let types = |names: &[&'static str]| {
        let channels: Vec<Channel> = names.iter().map(|n| ch(n, C, "mV")).collect();
        describe(&channels, &DescribeInput::default())
            .channels
            .iter()
            .map(|c| (c.label, c.channel_type))
            .collect::<Vec<_>>()
    };
    let all = |names: &[&'static str], label: &'static str| {
        names.iter().map(|n| (*n, label)).collect::<Vec<_>>()
    };

    let ecg = [
        "ECG_EMG_Status1",
        "ECG_EMG_Status2",
        "ECG_LL-RA_24BIT",
        "ECG_LA-RA_24BIT",
        "ECG_LL-LA_24BIT",
        "ECG_Vx-RL_24BIT",
    ];
    assert_eq!(types(&ecg), all(&ecg, "ECG"));
    let emg = ["ECG_EMG_Status1", "EMG_CH1_24BIT", "EMG_CH2_24BIT"];
    assert_eq!(types(&emg), all(&emg, "EMG"));
    let test = [
        "ECG_EMG_Status1",
        "Test_CHIP1_CH1_24BIT",
        "Test_CHIP1_CH2_24BIT",
        "ECG_EMG_Status2",
        "Test_CHIP2_CH1_24BIT",
        "Test_CHIP2_CH2_24BIT",
    ];
    assert_eq!(types(&test), all(&test, "ExG Test"));
    let resp = [
        "ECG_EMG_Status1",
        "ECG_EMG_Status2",
        "ECG_LL-RA_24BIT",
        "ECG_LA-RA_24BIT",
        "ECG_LL-LA_24BIT",
        "ECG_Vx-RL_24BIT",
        "ECG_RESP_24BIT",
    ];
    assert_eq!(types(&resp), all(&resp, "Respiration"));

    // Only ExG channels follow the mode: the others keep their sensor's label.
    let mixed = ["Accel_LN_X", "ECG_EMG_Status1", "ECG_RESP_24BIT"];
    assert_eq!(
        types(&mixed),
        [
            ("Accel_LN_X", "Low-Noise Accelerometer"),
            ("ECG_EMG_Status1", "Respiration"),
            ("ECG_RESP_24BIT", "Respiration"),
        ]
    );
}

fn ch(name: &'static str, format: Format, units: &'static str) -> Channel {
    Channel {
        name,
        format,
        units,
    }
}

/// Consensys leaves the device's tick counter in its Shimmer3R streams, as a `Timestamp` channel
/// in `Ticks`, so a stream keeps it; the timing channels it does remove stay out.
#[test]
fn a_stream_keeps_the_tick_counter_as_consensys_does() {
    use Format::{Calibrated as C, Raw as R};
    let channels = [
        ch("Clock 3_LSB", C, "Ticks"),
        ch("Clock 3_LSB", R, "Ticks"),
        ch("Timestamp", C, "ms"),
        ch("Accel_LN_X", C, "m/(s^2)"),
    ];
    let d = describe(&channels, &DescribeInput::default());
    let picked: Vec<_> = d
        .channels
        .iter()
        .map(|c| (c.index, c.label, c.unit, c.channel_type))
        .collect();
    assert_eq!(
        picked,
        [
            (0, "Clock 3_LSB", "Ticks", "Timestamp"),
            (3, "Accel_LN_X", "m/(s^2)", "Low-Noise Accelerometer"),
        ]
    );
}

#[test]
fn a_shimmer3r_becomes_a_stream_named_as_consensys_names_it() {
    use Format::{Calibrated as C, Raw as R};
    let channels = [
        ch("Timestamp", C, "ms"),
        ch("Accel_LN_X", C, "m/(s^2)"),
        ch("Gyro_X", C, "deg/s"),
        ch("Battery", C, "mV"),
        ch("Batt_Percentage", C, "%"),
        ch("System_Timestamp", C, "ms"),
        ch("Event_Marker", C, "no_units"),
        ch("Accel_LN_X", R, "u12"),
    ];
    let d = describe(
        &channels,
        &DescribeInput {
            mac: Some("e747aa7d2f31"),
            sampling_rate: 51.2,
            identity: Some("Shimmer3R GSR+ (SR48-8-1), hardware 10"),
            firmware: Some("firmware 3 v1.01.016"),
            ..Default::default()
        },
    );
    assert_eq!(d.name, "Shimmer_2F31");
    assert_eq!(d.stream_type, STREAM_TYPE);
    assert_eq!(d.source_id, "E747AA7D2F31");
    assert_eq!(d.nominal_rate, 51.2);
    let picked: Vec<_> = d
        .channels
        .iter()
        .map(|c| (c.index, c.label, c.unit, c.channel_type))
        .collect();
    assert_eq!(
        picked,
        [
            (1, "Accel_LN_X", "m/(s^2)", "Low-Noise Accelerometer"),
            (2, "Gyro_X", "deg/s", "Gyroscope"),
            (3, "Battery", "mV", "Battery Voltage"),
            (4, "Batt_Percentage", "%", "Battery Voltage"),
        ]
    );
    let acquisition: Vec<_> = d
        .acquisition
        .iter()
        .map(|(k, v)| (*k, v.as_str()))
        .collect();
    assert_eq!(
        acquisition,
        [
            ("manufacturer", "Shimmer"),
            ("model", "Shimmer3R GSR+ (SR48-8-1)"),
            ("serial_number", "E747AA7D2F31"),
            ("firmware", "firmware 3 v1.01.016"),
        ]
    );
}

#[test]
fn a_device_with_no_mac_is_named_for_itself() {
    let d = describe(
        &[],
        &DescribeInput {
            sampling_rate: 128.0,
            ..Default::default()
        },
    );
    assert_eq!(
        (d.name.as_str(), d.source_id.as_str()),
        ("Shimmer", "Shimmer")
    );
    let d = describe(
        &[],
        &DescribeInput {
            name: Some("Lab"),
            mac: Some(""),
            ..Default::default()
        },
    );
    assert_eq!((d.name.as_str(), d.source_id.as_str()), ("Lab", "Lab"));
    assert_eq!(d.acquisition, [("manufacturer", "Shimmer".to_string())]);
}

/// An empty name or type is "not given", as an empty MAC is: a stream is never named "".
#[test]
fn an_empty_name_or_type_is_not_given() {
    let d = describe(
        &[],
        &DescribeInput {
            mac: Some("e747aa7d2f31"),
            name: Some(""),
            stream_type: Some(""),
            ..Default::default()
        },
    );
    assert_eq!(
        (
            d.name.as_str(),
            d.stream_type.as_str(),
            d.source_id.as_str()
        ),
        ("Shimmer_2F31", STREAM_TYPE, "E747AA7D2F31")
    );
}

/// A MAC with separators is the same device: the name and source_id carry the digits only.
#[test]
fn a_mac_with_separators_names_the_same_stream() {
    for mac in ["e7:47:aa:7d:2f:31", "E7-47-AA-7D-2F-31", "e747aa7d2f31"] {
        let d = describe(
            &[],
            &DescribeInput {
                mac: Some(mac),
                ..Default::default()
            },
        );
        assert_eq!(
            (d.name.as_str(), d.source_id.as_str()),
            ("Shimmer_2F31", "E747AA7D2F31"),
            "{mac}"
        );
    }
    // Nothing but separators is no MAC at all.
    let d = describe(
        &[],
        &DescribeInput {
            mac: Some(":::"),
            ..Default::default()
        },
    );
    assert_eq!(
        (d.name.as_str(), d.source_id.as_str()),
        ("Shimmer", "Shimmer")
    );
}
