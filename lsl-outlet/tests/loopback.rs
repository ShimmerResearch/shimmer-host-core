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

/// liblsl reads a timestamp of -1 as "deduced from the last sample" and replaces it, so it is not a
/// time: refused, as a timestamp that is not finite is. Other negative times are times.
#[test]
fn a_timestamp_liblsl_would_replace_is_refused() {
    let name = format!("ShimmerDeduced_{}", std::process::id());
    let o = Outlet::open(&Description {
        name: &name,
        stream_type: "t",
        source_id: "s",
        nominal_rate: 1.0,
        channels: &[("x", "", "")],
        acquisition: &[],
    })
    .unwrap();
    for t in [-1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(o.push(&[1.0], t), Err(Error::Timestamp), "{t}");
    }
    assert_eq!(o.push(&[1.0], -2.0), Ok(()));
    assert_eq!(o.push(&[1.0], 0.0), Ok(()));
}

/// liblsl's push takes a sample from the outlet's factory before it takes the send buffer's lock, and
/// that factory is for one thread at a time, so an `Outlet` can move to another thread but two threads
/// must not share one. This stops compiling if `Outlet` becomes `Sync` (the call is ambiguous then).
#[test]
fn an_outlet_is_send_but_not_sync() {
    trait AmbiguousIfSync<A> {
        fn check() {}
    }
    impl<T: ?Sized> AmbiguousIfSync<()> for T {}
    impl<T: ?Sized + Sync> AmbiguousIfSync<u8> for T {}
    <Outlet as AmbiguousIfSync<_>>::check();
    fn is_send<T: Send>() {}
    is_send::<Outlet>();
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
    // Beyond MAX_RATE_HZ liblsl's buffer size (the rate times 360 s) is gigabytes, and from about
    // 6 MHz it overflows the 32-bit integer liblsl converts it to.
    for rate in [f64::INFINITY, f64::NAN, -1.0, 6.0e6, 1.0e12, shimmer_lsl_outlet::MAX_RATE_HZ * 1.001] {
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

/// liblsl puts the name, type and source id in single quotes, unescaped, in the one-line query that finds
/// a stream again, so an apostrophe or a line break in any of the three is refused before liblsl sees it.
#[test]
fn a_name_type_or_source_id_that_breaks_liblsls_query_is_refused() {
    for bad in ["O'Brien", "a\nb", "a\rb"] {
        for field in 0..3 {
            let pick = |i: usize, ok: &'static str| if i == field { bad } else { ok };
            let d = Description {
                name: pick(0, "ShimmerQuery"),
                stream_type: pick(1, "Sensor_Data"),
                source_id: pick(2, "ShimmerQuery"),
                nominal_rate: 1.0,
                channels: &[("x", "", "")],
                acquisition: &[],
            };
            assert!(matches!(Outlet::open(&d), Err(Error::Invalid)), "{bad:?} in field {field}");
        }
    }
}

/// liblsl's discovery drops a text of only whitespace: a name of spaces reads as an empty name there.
#[test]
fn a_blank_name_or_a_type_or_source_id_of_only_whitespace_is_refused() {
    for (name, ty, source) in [("   ", "Sensor_Data", "x"), ("", "Sensor_Data", "x"), ("n", " \t", "x"), ("n", "Sensor_Data", "  ")] {
        let d = Description {
            name,
            stream_type: ty,
            source_id: source,
            nominal_rate: 1.0,
            channels: &[("x", "", "")],
            acquisition: &[],
        };
        assert!(matches!(Outlet::open(&d), Err(Error::Invalid)), "{name:?} {ty:?} {source:?}");
    }
}

/// liblsl writes every string into an XML 1.0 header, which cannot hold most control characters.
#[test]
fn a_string_xml_cannot_hold_is_refused_wherever_it_is() {
    for bad in ["a\u{1}b", "a\u{b}b", "a\u{1f}b", "a\u{fffe}b"] {
        let base = Description {
            name: "ShimmerXml",
            stream_type: "Sensor_Data",
            source_id: "ShimmerXml",
            nominal_rate: 1.0,
            channels: &[("x", "", "")],
            acquisition: &[("k", "v")],
        };
        let cases = [
            Description { name: bad, ..base },
            Description { channels: &[(bad, "", "")], ..base },
            Description { channels: &[("x", bad, "")], ..base },
            Description { channels: &[("x", "", bad)], ..base },
            Description { acquisition: &[("k", bad)], ..base },
        ];
        for d in &cases {
            assert!(matches!(Outlet::open(d), Err(Error::Invalid)), "{bad:?} {:?}", d.name);
        }
    }
    // Tab, line feed and carriage return are legal XML and stay legal in a value.
    let d = Description {
        name: "ShimmerXmlOk",
        stream_type: "Sensor_Data",
        source_id: "ShimmerXmlOk",
        nominal_rate: 1.0,
        channels: &[("x", "", "")],
        acquisition: &[("k", "a\tb\nc\rd")],
    };
    assert!(Outlet::open(&d).is_ok());
}

/// An acquisition key is an XML element name in the header: liblsl appends it unchecked.
#[test]
fn an_acquisition_key_that_is_not_an_xml_element_name_is_refused() {
    for key in ["", "device model", "1st", "a<b", "a>b", "a&b", "a/b", "a=b", "é"] {
        let d = Description {
            name: "ShimmerKey",
            stream_type: "Sensor_Data",
            source_id: "ShimmerKey",
            nominal_rate: 1.0,
            channels: &[("x", "", "")],
            acquisition: &[(key, "v")],
        };
        assert!(matches!(Outlet::open(&d), Err(Error::Invalid)), "{key:?}");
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
