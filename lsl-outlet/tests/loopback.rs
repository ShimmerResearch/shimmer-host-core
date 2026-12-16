//! Opens an outlet from a description, connects a liblsl inlet to it in the same process, and
//! checks the metadata, the values and the stamps arrive as pushed.

use std::ffi::{c_char, c_double, c_float, c_int, c_void, CStr, CString};

use shimmer_lsl_outlet::{local_clock, Description, Error, Outlet};

type Ptr = *mut c_void;

extern "C" {
    fn lsl_resolve_byprop(
        buffer: *mut Ptr,
        buffer_elements: u32,
        prop: *const c_char,
        value: *const c_char,
        minimum: i32,
        timeout: c_double,
    ) -> i32;
    fn lsl_create_inlet(info: Ptr, max_buflen: i32, max_chunklen: i32, recover: i32) -> Ptr;
    fn lsl_open_stream(inlet: Ptr, timeout: c_double, ec: *mut c_int);
    fn lsl_get_fullinfo(inlet: Ptr, timeout: c_double, ec: *mut c_int) -> Ptr;
    fn lsl_get_xml(info: Ptr) -> *mut c_char;
    fn lsl_destroy_string(s: *mut c_char);
    fn lsl_pull_sample_f(
        inlet: Ptr,
        buffer: *mut c_float,
        n: i32,
        timeout: c_double,
        ec: *mut c_int,
    ) -> c_double;
    fn lsl_destroy_inlet(inlet: Ptr);
    fn lsl_destroy_streaminfo(info: Ptr);
}

#[test]
fn metadata_values_and_stamps_arrive_as_pushed() {
    // A name no other run on this machine shares, so a stale outlet cannot answer.
    let name = format!("ShimmerLoopback_{}", std::process::id());
    let channels = [
        ("Accel_LN_X", "m/(s^2)", "Accel"),
        ("GSR_Skin_Conductance", "uS", "GSR"),
        ("Battery", "", "Battery"),
    ];
    let acquisition = [
        ("manufacturer", "Shimmer"),
        ("firmware", "LogAndStream v1.01.016"),
    ];
    let outlet = Outlet::open(&Description {
        name: &name,
        stream_type: "Sensor_Data",
        source_id: "00066681AB12",
        nominal_rate: 128.0,
        channels: &channels,
        acquisition: &acquisition,
    })
    .expect("open");
    assert_eq!(outlet.channel_count(), 3);

    unsafe {
        let (prop, value) = (
            CString::new("name").unwrap(),
            CString::new(name.as_str()).unwrap(),
        );
        let mut found: [Ptr; 4] = [std::ptr::null_mut(); 4];
        let n = lsl_resolve_byprop(
            found.as_mut_ptr(),
            4,
            prop.as_ptr(),
            value.as_ptr(),
            1,
            10.0,
        );
        assert_eq!(n, 1, "the stream was not found on the network");
        let inlet = lsl_create_inlet(found[0], 360, 0, 1);
        let mut ec: c_int = 0;
        lsl_open_stream(inlet, 10.0, &mut ec);
        assert_eq!(ec, 0, "open_stream");
        // The outlet registers the inlet a moment after open_stream returns.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !outlet.has_consumers() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(outlet.has_consumers());

        let full = lsl_get_fullinfo(inlet, 10.0, &mut ec);
        let xml_ptr = lsl_get_xml(full);
        let xml = CStr::from_ptr(xml_ptr).to_string_lossy().into_owned();
        lsl_destroy_string(xml_ptr);
        lsl_destroy_streaminfo(full);
        for expect in [
            "<type>Sensor_Data</type>",
            "<channel_format>float32</channel_format>",
            "<source_id>00066681AB12</source_id>",
            "<label>Accel_LN_X</label>",
            "<unit>m/(s^2)</unit>",
            "<type>GSR</type>",
            "<manufacturer>Shimmer</manufacturer>",
            "<firmware>LogAndStream v1.01.016</firmware>",
        ] {
            assert!(xml.contains(expect), "{expect} missing from {xml}");
        }
        // A channel without a unit has no unit element: two units in all, not three.
        assert_eq!(xml.matches("<unit>").count(), 2, "{xml}");

        let t0 = local_clock();
        for i in 0..5 {
            let s = [i as f32, i as f32 * 0.5, -(i as f32)];
            outlet.push(&s, t0 + i as f64 * 0.01).expect("push");
        }
        for i in 0..5 {
            let mut buf = [0f32; 3];
            let ts = lsl_pull_sample_f(inlet, buf.as_mut_ptr(), 3, 5.0, &mut ec);
            assert!(ts > 0.0 && ec == 0, "pull {i}: ts {ts}, ec {ec}");
            assert_eq!(buf, [i as f32, i as f32 * 0.5, -(i as f32)]);
            // Same process: the inlet's clock correction is a few milliseconds at most.
            assert!(
                (ts - (t0 + i as f64 * 0.01)).abs() < 0.05,
                "stamp {i}: {ts}"
            );
        }
        lsl_destroy_inlet(inlet);
        lsl_destroy_streaminfo(found[0]);
    }
}

#[test]
fn rejects_bad_input() {
    let bad = Outlet::open(&Description {
        name: "n",
        stream_type: "t",
        source_id: "s",
        nominal_rate: 1.0,
        channels: &[],
        acquisition: &[],
    });
    assert_eq!(bad.err(), Some(Error::Invalid));

    let nul = Outlet::open(&Description {
        name: "a\0b",
        stream_type: "t",
        source_id: "s",
        nominal_rate: 1.0,
        channels: &[("x", "", "")],
        acquisition: &[],
    });
    assert_eq!(nul.err(), Some(Error::Invalid));

    let name = format!("ShimmerLen_{}", std::process::id());
    let o = Outlet::open(&Description {
        name: &name,
        stream_type: "t",
        source_id: "s",
        nominal_rate: 1.0,
        channels: &[("x", "", "")],
        acquisition: &[],
    })
    .unwrap();
    assert_eq!(
        o.push(&[1.0, 2.0], 0.0),
        Err(Error::Length {
            expected: 1,
            got: 2
        })
    );
}

/// The stream's header as an inlet reads it.
fn header_of(name: &str) -> String {
    unsafe {
        let (prop, value) = (CString::new("name").unwrap(), CString::new(name).unwrap());
        let mut found: [Ptr; 4] = [std::ptr::null_mut(); 4];
        let n = lsl_resolve_byprop(
            found.as_mut_ptr(),
            4,
            prop.as_ptr(),
            value.as_ptr(),
            1,
            10.0,
        );
        assert_eq!(n, 1, "the stream was not found on the network");
        let inlet = lsl_create_inlet(found[0], 360, 0, 1);
        let mut ec: c_int = 0;
        let full = lsl_get_fullinfo(inlet, 10.0, &mut ec);
        let xml_ptr = lsl_get_xml(full);
        let xml = CStr::from_ptr(xml_ptr).to_string_lossy().into_owned();
        lsl_destroy_string(xml_ptr);
        lsl_destroy_streaminfo(full);
        lsl_destroy_inlet(inlet);
        lsl_destroy_streaminfo(found[0]);
        xml
    }
}

#[test]
fn a_rate_that_is_not_a_finite_number_from_0_is_refused() {
    for rate in [f64::INFINITY, f64::NAN, -1.0] {
        let d = Description {
            name: "ShimmerBadRate",
            stream_type: "Sensor_Data",
            source_id: "ShimmerBadRate",
            nominal_rate: rate,
            channels: &[("x", "", "")],
            acquisition: &[],
        };
        assert!(matches!(Outlet::open(&d), Err(Error::Invalid)), "{rate}");
    }
}

/// The stamps already include the user's clock offset, so the header must not carry
/// `desc/synchronization/offset_mean`: LSL readers subtract it from the timestamps.
#[test]
fn the_header_carries_no_synchronization_block() {
    let name = format!("ShimmerHeader_{}", std::process::id());
    let _outlet = Outlet::open(&Description {
        name: &name,
        stream_type: "Sensor_Data",
        source_id: &name,
        nominal_rate: 1.0,
        channels: &[("x", "", "")],
        acquisition: &[("manufacturer", "Shimmer")],
    })
    .unwrap();
    let xml = header_of(&name);
    assert!(xml.contains("<acquisition>"), "{xml}");
    assert!(
        !xml.contains("synchronization") && !xml.contains("offset_mean"),
        "{xml}"
    );
}
