//! SD data files logged on an older Shimmer3 release, read as Consensys reads them: the 30 GSR
//! calibration sessions of the Java Advance API's ADV_API_00003_ParseBinaryFiles_Shimmer3
//! (Test_002_Gsr_Calibration), each a precision resistor on a GSR+ (SR48-3-0) logged on
//! LogAndStream v0.11.0. Every record's skin resistance, skin conductance and range are the
//! values Consensys exported, to the last bit: the first ten rows of each session compared as
//! written, and every row through a hash of the values' bits (tests/data/README.md).

use shimmer_host_core::logandstream::model::Format;
use shimmer_host_core::logandstream::protocol::Event;
use shimmer_host_core::logandstream::sd_data_file::SdDataFile;

const DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/data/sd/logandstream_v0_11_0_gsr"
);

fn fnv(h: u64, bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(h, |h, &b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

#[test]
fn every_gsr_session_logged_on_v0_11_0_reads_as_consensys_exported_it() {
    let reference = std::fs::read_to_string(format!("{}/java_consensys_gsr.txt", DIR)).unwrap();
    let mut sessions = 0;
    for line in reference.lines().filter(|l| !l.starts_with('#')) {
        let fields: Vec<&str> = line.split('\t').collect();
        let (session, rows) = (fields[0], fields[1].parse::<usize>().unwrap());
        let hash = u64::from_str_radix(fields[2], 16).unwrap();
        let first: Vec<[f64; 3]> = fields[3..]
            .iter()
            .map(|r| {
                let v: Vec<f64> = r.split(',').map(|x| x.parse().unwrap()).collect();
                [v[0], v[1], v[2]]
            })
            .collect();

        let bytes = std::fs::read(format!("{}/{}.bin", DIR, session)).unwrap();
        let mut sd = SdDataFile::new();
        let mut events = sd.receive(&bytes);
        events.extend(sd.finish());
        let m = sd.model();
        assert_eq!(m.firmware_version_text(), "LogAndStream v0.11.000");
        let at = |name| m.channel_index(name, Format::Calibrated).unwrap();
        let columns = [
            at("GSR_Skin_Resistance"),
            at("GSR_Skin_Conductance"),
            at("GSR_Range"),
        ];
        let got: Vec<[f64; 3]> = events
            .iter()
            .filter_map(|e| match e {
                Event::Sample(s) => Some(columns.map(|c| s.values[c])),
                Event::Error(m) => panic!("{}: {}", session, m),
                _ => None,
            })
            .collect();
        assert_eq!(got.len(), rows, "session {}", session);
        assert_eq!(got[..first.len()], first[..], "session {}", session);
        let h = got
            .iter()
            .flatten()
            .fold(0xcbf29ce484222325, |h, v| fnv(h, &v.to_le_bytes()));
        assert_eq!(h, hash, "session {}", session);
        sessions += 1;
    }
    assert_eq!(sessions, 30);
}
