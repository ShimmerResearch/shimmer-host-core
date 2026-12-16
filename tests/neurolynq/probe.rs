//! What is at the other end of a serial port (`neurolynq::probe`), including the test that exists
//! for safety rather than correctness: **no `$` byte reaches a Nordic port before READ STATUS has
//! gone unanswered**, since a Verisense reads 0x24 as a write to its operational configuration.
//!
//! The RX_DATA frame and the ACK are captures, a Span (SR9) relaying a ShimmerGQ's status and
//! acknowledging a write on 18 to 19 Sep 2026; the other frames are built as the firmware builds
//! them (shimmerGQ-firmware `SR9_SPAN/main.c`, `UartTx` and the POR at :466-473; a Verisense's
//! reply as `verisense::message::encode` does).

use shimmer_host_core::common::frame::{request_frame, DATA_RESPONSE};
use shimmer_host_core::neurolynq::probe::{
    hex_text, ver_request, PortProbe, ProbeOptions, ProbeRole, UsbHint, UsbPortKind,
    FRAME_ARRIVAL_MS, PROBE_TIMEOUT_MS, USB_FTDI_FT2232H, USB_FTDI_FT4232H, USB_SPAN_NRF52840,
};
use shimmer_host_core::neurolynq::radio::PROPERTY_POR;
use shimmer_host_core::verisense::dfu::{USB_APPLICATION_PORT, USB_DFU_PORT};
use shimmer_host_core::verisense::message::{encode, read_status};

fn unhex(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .map(|h| u8::from_str_radix(h, 16).unwrap())
        .collect()
}

/// A Span relaying node 0x0001's status (captured).
const CAPTURED_RX_DATA: &str = "24 02 10 09 06 00 00 00 01 9D 00 FB 09 C0 C0 08 00 00 E9 CA 6C";

fn por() -> Vec<u8> {
    request_frame(DATA_RESPONSE, 0x01, PROPERTY_POR, &[0x00])
}

/// READ VER's reply: the hardware, the firmware identifier, then v1.1.0.
fn ver_reply(hardware: u8, firmware_id: u8) -> Vec<u8> {
    ver_reply_version(hardware, firmware_id, 1)
}

fn ver_reply_version(hardware: u8, firmware_id: u8, major: u8) -> Vec<u8> {
    request_frame(
        DATA_RESPONSE,
        0x01,
        0x03,
        &[hardware, firmware_id, 0, major, 0, 1, 0],
    )
}

/// A Verisense's reply to READ STATUS: a response (0x30) of the status (0x01), eight bytes.
fn status_reply() -> Vec<u8> {
    encode(0x31, &[0; 8])
}

fn hint(id: shimmer_host_core::verisense::dfu::UsbId) -> UsbHint {
    UsbHint::new(id.vendor, id.product)
}

fn options(usb: UsbHint) -> ProbeOptions {
    ProbeOptions {
        usb,
        ..ProbeOptions::default()
    }
}

/// A device that answers each frame it is sent with `answer(frame)`, 5 ms later, in chunks of
/// `chunk` bytes. The probe is run until it decides; every frame it wrote, in order.
fn run(probe: &mut PortProbe, answer: impl Fn(&[u8]) -> Vec<u8>, chunk: usize) -> Vec<Vec<u8>> {
    let mut now = 1000;
    let mut written = Vec::new();
    let mut pending = probe.start(now);
    while probe.role().is_none() {
        if pending.is_empty() {
            now = probe.next_deadline().expect("a deadline while undecided");
            pending = probe.tick(now);
            continue;
        }
        for frame in std::mem::take(&mut pending) {
            written.push(frame.clone());
            now += 5;
            let reply = answer(&frame);
            for part in reply.chunks(chunk.max(1)) {
                pending.extend(probe.receive(part, now));
            }
        }
    }
    assert!(pending.is_empty());
    assert_eq!(probe.next_deadline(), None);
    written
}

fn dollar_device(hardware: u8, firmware_id: u8) -> impl Fn(&[u8]) -> Vec<u8> {
    move |frame| {
        if frame == ver_request() {
            ver_reply(hardware, firmware_id)
        } else {
            Vec::new()
        }
    }
}

fn all_bytes(written: &[Vec<u8>]) -> Vec<u8> {
    written.concat()
}

#[test]
fn usb_ids_name_the_bridges_and_the_verisenses_two_modes() {
    let ftdi = hint(USB_FTDI_FT2232H);
    let app = hint(USB_APPLICATION_PORT);
    let dfu = hint(USB_DFU_PORT);
    assert!(ftdi.is_shimmer_bridge());
    assert!(hint(USB_FTDI_FT4232H).is_shimmer_bridge());
    assert!(!app.is_shimmer_bridge());
    assert!(app.is_nordic());
    assert!(dfu.is_verisense_dfu());
    assert!(!app.is_verisense_dfu());
    assert!(!UsbHint::default().is_verisense_dfu());
    assert_eq!(ftdi.kind(), UsbPortKind::ShimmerBridge);
    assert_eq!(dfu.kind(), UsbPortKind::VerisenseDfu);
    assert_eq!(app.kind(), UsbPortKind::Nordic);
    assert_eq!(UsbHint::default().kind(), UsbPortKind::Unknown);
    assert_eq!(UsbHint::new(0x0403, 0x6001).kind(), UsbPortKind::Unknown);
}

#[test]
fn the_nrf52840_span_is_a_nordic_port_not_a_bridge() {
    // So READ STATUS goes first, exactly as to a Verisense.
    let span = hint(USB_SPAN_NRF52840);
    assert!(span.is_nordic());
    assert!(!span.is_shimmer_bridge());
    assert!(!span.is_verisense_dfu());
    assert_ne!(USB_SPAN_NRF52840.product, USB_APPLICATION_PORT.product);
}

#[test]
fn a_power_on_reset_just_before_the_ver_reply_is_passed_over() {
    // A POR parsed as the reply would read DEVICE_VER from its 00.
    let mut probe = PortProbe::new(options(hint(USB_FTDI_FT2232H)));
    run(
        &mut probe,
        |f| {
            if f == ver_request() {
                [por(), ver_reply_version(7, 11, 2)].concat()
            } else {
                Vec::new()
            }
        },
        64,
    );
    assert_eq!(probe.role(), Some(ProbeRole::Span));
    assert_eq!(probe.version().unwrap().hardware, 7);
}

#[test]
fn relayed_rx_data_split_across_reads_is_passed_over() {
    let mut probe = PortProbe::new(options(hint(USB_FTDI_FT2232H)));
    run(
        &mut probe,
        |f| {
            if f == ver_request() {
                [unhex(CAPTURED_RX_DATA), por(), ver_reply_version(7, 11, 3)].concat()
            } else {
                Vec::new()
            }
        },
        5,
    );
    assert_eq!(probe.role(), Some(ProbeRole::Span));
    assert_eq!(probe.version().unwrap().major, 3);
}

#[test]
fn the_nrf52840_span_ignores_read_status_then_answers_ver() {
    // It ignores 11 00 00 as any `$` parser does, holds a POR from its start and answers
    // hardware 7, firmware identifier 11 (verisense-firmware SR9_SPAN_NRF52840/span_config.h).
    let mut probe = PortProbe::new(options(hint(USB_SPAN_NRF52840)));
    let written = run(
        &mut probe,
        |f| {
            if f == ver_request() {
                [por(), ver_reply_version(7, 11, 3)].concat()
            } else {
                Vec::new()
            }
        },
        64,
    );
    assert_eq!(written[0][0], 0x11);
    assert_eq!(probe.role(), Some(ProbeRole::Span));
}

#[test]
fn a_port_that_sends_only_unsolicited_frames_is_silent() {
    let mut probe = PortProbe::new(options(hint(USB_FTDI_FT2232H)));
    run(
        &mut probe,
        |f| {
            if f == ver_request() {
                por()
            } else {
                Vec::new()
            }
        },
        64,
    );
    assert_eq!(probe.role(), Some(ProbeRole::Silent));
}

#[test]
fn behind_a_bridge_ver_names_a_span_or_a_gq() {
    let mut span = PortProbe::new(options(hint(USB_FTDI_FT2232H)));
    let written = run(&mut span, dollar_device(7, 11), 64);
    assert_eq!(span.role(), Some(ProbeRole::Span));
    assert_eq!(span.version().unwrap().firmware_id, 11);
    // No READ STATUS behind a bridge: there is no Verisense there to ask.
    assert_eq!(written[0][0], 0x24);
    assert_eq!(written.len(), 1);

    let mut gq = PortProbe::new(options(hint(USB_FTDI_FT2232H)));
    run(&mut gq, dollar_device(57, 9), 64);
    assert_eq!(gq.role(), Some(ProbeRole::Gq));
    let mut long_range = PortProbe::new(options(hint(USB_FTDI_FT2232H)));
    run(&mut long_range, dollar_device(56, 9), 64);
    assert_eq!(long_range.role(), Some(ProbeRole::Gq));
}

#[test]
fn a_silent_port_is_reported_silent_rather_than_guessed() {
    let mut probe = PortProbe::new(ProbeOptions {
        usb: hint(USB_FTDI_FT2232H),
        timeout_ms: 60,
        native_first: None,
    });
    run(&mut probe, |_| Vec::new(), 64);
    assert_eq!(probe.role(), Some(ProbeRole::Silent));
    let last = probe.steps().last().unwrap();
    assert!(last.received.is_empty());
    assert_eq!(last.note, "no $ reply either");
}

#[test]
fn a_nordic_port_that_answers_read_status_is_never_sent_a_dollar() {
    let mut probe = PortProbe::new(options(hint(USB_APPLICATION_PORT)));
    let written = run(
        &mut probe,
        |f| {
            if f[0] == 0x11 {
                status_reply()
            } else {
                ver_reply(7, 11)
            }
        },
        64,
    );
    assert_eq!(probe.role(), Some(ProbeRole::VerisenseNative));
    // The safety property: 0x24 never reached a device that reads it as a configuration write.
    assert!(!all_bytes(&written).contains(&0x24));
    assert_eq!(written, vec![read_status()]);
    assert_eq!(probe.steps().len(), 1);
    assert_eq!(probe.steps()[0].received, status_reply());
}

#[test]
fn a_nordic_port_is_sent_a_dollar_only_once_read_status_has_gone_unanswered() {
    let mut probe = PortProbe::new(options(hint(USB_APPLICATION_PORT)));
    let written = run(
        &mut probe,
        |f| {
            if f[0] == 0x11 {
                Vec::new()
            } else {
                dollar_device(68, 9)(f)
            }
        },
        64,
    );
    assert_eq!(written[0], read_status());
    assert_eq!(written[1][0], 0x24);
    assert_eq!(probe.role(), Some(ProbeRole::VerisenseNeuroLynq));
    assert_eq!(probe.steps().len(), 2);
    assert_eq!(
        probe.steps()[0].note,
        "no native reply: safe to try the $ protocol"
    );
}

#[test]
fn a_verisense_hardware_with_another_firmware_id_is_not_taken_for_a_node() {
    // node::NodeKind::of: a node answers firmware identifier 9.
    let mut probe = PortProbe::new(options(hint(USB_APPLICATION_PORT)));
    run(
        &mut probe,
        |f| {
            if f[0] == 0x11 {
                Vec::new()
            } else {
                dollar_device(68, 30)(f)
            }
        },
        64,
    );
    assert_eq!(probe.role(), Some(ProbeRole::Unknown));
    assert_eq!(probe.version().unwrap().hardware, 68);
    let note = &probe.steps().last().unwrap().note;
    assert!(
        note.starts_with("DEVICE_VER 68 (Verisense), FW id 30"),
        "{note}"
    );
}

#[test]
fn a_bootloader_is_sent_nothing_at_all() {
    let mut probe = PortProbe::new(options(hint(USB_DFU_PORT)));
    let written = run(&mut probe, |_| panic!("nothing is sent"), 64);
    assert!(written.is_empty());
    assert_eq!(probe.role(), Some(ProbeRole::VerisenseDfu));
    assert_eq!(probe.steps().len(), 1);
    assert!(probe.steps()[0].sent.is_empty());
}

#[test]
fn a_port_with_no_ids_is_asked_read_status_first() {
    // An unknown port may be a Verisense.
    let mut probe = PortProbe::new(ProbeOptions {
        timeout_ms: 40,
        ..ProbeOptions::default()
    });
    let written = run(&mut probe, |_| Vec::new(), 64);
    assert_eq!(written[0][0], 0x11);
    assert_eq!(probe.role(), Some(ProbeRole::Silent));
}

#[test]
fn a_nordic_port_is_asked_read_status_first_whatever_the_host_says() {
    let mut probe = PortProbe::new(ProbeOptions {
        usb: hint(USB_APPLICATION_PORT),
        timeout_ms: PROBE_TIMEOUT_MS,
        native_first: Some(false),
    });
    let written = run(
        &mut probe,
        |f| {
            if f[0] == 0x11 {
                status_reply()
            } else {
                Vec::new()
            }
        },
        64,
    );
    assert_eq!(written, vec![read_status()]);
    assert_eq!(probe.role(), Some(ProbeRole::VerisenseNative));
    // Behind a bridge the host may ask for it.
    let mut bridge = PortProbe::new(ProbeOptions {
        usb: hint(USB_FTDI_FT2232H),
        timeout_ms: PROBE_TIMEOUT_MS,
        native_first: Some(true),
    });
    let written = run(&mut bridge, dollar_device(7, 11), 64);
    assert_eq!(written[0], read_status());
    assert_eq!(bridge.role(), Some(ProbeRole::Span));
}

#[test]
fn an_unrecognised_device_ver_is_unknown_with_the_evidence() {
    let mut probe = PortProbe::new(options(hint(USB_FTDI_FT2232H)));
    run(&mut probe, dollar_device(3, 3), 64);
    assert_eq!(probe.role(), Some(ProbeRole::Unknown));
    assert_eq!(probe.version().unwrap().hardware, 3);
    assert!(probe.steps().last().unwrap().note.contains("unrecognised"));
}

#[test]
fn a_dollar_frame_that_is_not_ver_is_unknown() {
    let mut probe = PortProbe::new(options(hint(USB_FTDI_FT2232H)));
    // An ACK as a Span sent one (captured).
    let ack = unhex("24 FF D9 B2");
    run(
        &mut probe,
        |f| {
            if f == ver_request() {
                ack.clone()
            } else {
                Vec::new()
            }
        },
        64,
    );
    assert_eq!(probe.role(), Some(ProbeRole::Unknown));
    assert_eq!(probe.version(), None);
    assert_eq!(
        probe.steps().last().unwrap().note,
        "a $ frame, but not a VER response"
    );
}

#[test]
fn bytes_that_start_no_frame_and_frames_whose_crc_fails_are_passed_over() {
    let mut damaged = ver_reply(57, 9);
    let last = damaged.len() - 1;
    damaged[last] ^= 0xFF;
    let mut probe = PortProbe::new(options(hint(USB_FTDI_FT2232H)));
    run(
        &mut probe,
        |f| {
            if f == ver_request() {
                [vec![0x00, 0xFF, 0x24], damaged.clone(), ver_reply(7, 11)].concat()
            } else {
                Vec::new()
            }
        },
        3,
    );
    assert_eq!(probe.role(), Some(ProbeRole::Span));
}

#[test]
fn a_late_native_reply_still_keeps_the_dollar_back() {
    // It came after the step's deadline but before the host's tick: still a Verisense.
    let mut probe = PortProbe::new(options(hint(USB_APPLICATION_PORT)));
    assert_eq!(probe.start(0), vec![read_status()]);
    assert_eq!(probe.next_deadline(), Some(PROBE_TIMEOUT_MS));
    assert!(probe
        .receive(&status_reply(), PROBE_TIMEOUT_MS + 50)
        .is_empty());
    assert_eq!(probe.role(), Some(ProbeRole::VerisenseNative));
    assert!(probe.tick(PROBE_TIMEOUT_MS + 60).is_empty());
}

#[test]
fn each_step_waits_its_timeout_from_when_it_was_sent() {
    let mut probe = PortProbe::new(options(UsbHint::default()));
    assert_eq!(probe.next_deadline(), None);
    assert_eq!(probe.start(100), vec![read_status()]);
    assert!(probe.start(101).is_empty(), "a second start sends nothing");
    assert_eq!(probe.next_deadline(), Some(700));
    assert!(probe.tick(699).is_empty());
    // Bytes that are no reply leave it waiting; once due, it moves on.
    assert!(probe.receive(&[0x00], 650).is_empty());
    assert_eq!(probe.tick(710), vec![ver_request()]);
    assert_eq!(probe.next_deadline(), Some(1310));
    assert!(probe.tick(1310).is_empty());
    assert_eq!(probe.role(), Some(ProbeRole::Silent));
    assert_eq!(probe.next_deadline(), None);
    assert!(probe.receive(&ver_reply(7, 11), 1400).is_empty());
    assert_eq!(probe.role(), Some(ProbeRole::Silent));
}

#[test]
fn steps_read_as_the_bytes_were() {
    assert_eq!(hex_text(&read_status()), "11 00 00");
    assert_eq!(hex_text(&ver_request()), "24 03 02 01 03 CA DC");
    assert_eq!(hex_text(&[]), "");
    let mut probe = PortProbe::new(options(hint(USB_FTDI_FT2232H)));
    run(&mut probe, dollar_device(7, 11), 64);
    let step = &probe.steps()[0];
    assert_eq!(step.sent, ver_request());
    assert_eq!(step.received, ver_reply(7, 11));
    assert_eq!(step.note, "DEVICE_VER 7 (Span), FW id 11");
    assert_eq!(ProbeRole::Span.name(), "span");
    assert_eq!(ProbeRole::VerisenseNeuroLynq.name(), "verisense-neurolynq");
}

/// No `$` while anything a Verisense might be saying is still coming: a reply that has begun when
/// READ STATUS's deadline passes is a Verisense's, not silence (review of DEV-1726).
#[test]
fn a_native_reply_begun_at_the_deadline_keeps_dollar_from_the_port() {
    let mut probe = PortProbe::new(options(hint(USB_APPLICATION_PORT)));
    let first = probe.start(1000);
    assert_eq!(first, vec![read_status()]);
    let deadline = probe.next_deadline().unwrap();
    // Two bytes of the reply come in at the deadline, the rest not yet.
    let reply = status_reply();
    let out = probe.receive(&reply[..2], deadline);
    assert!(out.iter().all(|f| !f.contains(&b'$')), "{out:?}");
    let out = probe.tick(deadline + 1);
    assert!(out.iter().all(|f| !f.contains(&b'$')), "{out:?}");
    assert_eq!(probe.role(), Some(ProbeRole::VerisenseNative));
}

/// A reply after a node's power-on frame, or after a stray byte, is still found: the check passes
/// over whole `$` frames and bytes that start no reply.
#[test]
fn a_native_reply_after_a_power_on_frame_or_a_stray_byte_is_found() {
    for lead in [por(), vec![0x00], unhex(CAPTURED_RX_DATA)] {
        let mut probe = PortProbe::new(options(hint(USB_APPLICATION_PORT)));
        probe.start(1000);
        let mut bytes = lead.clone();
        bytes.extend(status_reply());
        let out = probe.receive(&bytes, 1005);
        assert!(out.is_empty(), "{out:?}");
        assert_eq!(
            probe.role(),
            Some(ProbeRole::VerisenseNative),
            "after {}",
            hex_text(&lead)
        );
    }
    // A power-on frame alone is a node's: `$` follows once READ STATUS goes unanswered.
    let mut probe = PortProbe::new(options(hint(USB_APPLICATION_PORT)));
    probe.start(1000);
    assert!(probe.receive(&por(), 1005).is_empty());
    let deadline = probe.next_deadline().unwrap();
    assert_eq!(probe.tick(deadline), vec![ver_request()]);
}

/// However short a host asks the wait to be, READ STATUS is given `PROBE_TIMEOUT_MS` before `$`.
#[test]
fn the_wait_for_a_native_reply_has_a_floor() {
    for usb in [hint(USB_APPLICATION_PORT), UsbHint::default()] {
        let mut probe = PortProbe::new(ProbeOptions {
            usb,
            timeout_ms: 1,
            native_first: None,
        });
        probe.start(1000);
        assert_eq!(probe.next_deadline(), Some(1000 + PROBE_TIMEOUT_MS));
        assert!(probe.tick(1001).is_empty());
    }
}

/// On Nordic's vendor ID with the product unknown, the port may be a Verisense's bootloader: it is
/// sent READ STATUS, never `$`.
#[test]
fn a_nordic_port_whose_product_is_unknown_is_never_sent_dollar() {
    let mut probe = PortProbe::new(options(UsbHint {
        vendor: Some(USB_APPLICATION_PORT.vendor),
        product: None,
    }));
    let written = run(&mut probe, |_| Vec::new(), 64);
    assert!(!all_bytes(&written).contains(&b'$'), "{written:?}");
    assert_eq!(probe.role(), Some(ProbeRole::Silent));
}

/// A Span relaying a node's samples: an RX_DATA whose payload holds bytes that would each read as
/// a Verisense reply's header (0x30 to 0x7F), as samples do.
fn rx_data_of_samples() -> Vec<u8> {
    request_frame(
        DATA_RESPONSE,
        0x09,
        0x06,
        &[
            0x00, 0x00, 0x00, 0x01, 0x9D, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0xC0,
        ],
    )
}

fn nrf52840_span() -> PortProbe {
    PortProbe::new(options(hint(USB_SPAN_NRF52840)))
}

#[test]
fn rx_data_split_across_reads_while_read_status_waits_is_no_native_reply() {
    let mut probe = nrf52840_span();
    assert_eq!(probe.start(1000), vec![read_status()]);
    let frame = rx_data_of_samples();
    let (head, tail) = frame.split_at(14);
    assert!(probe.receive(head, 1010).is_empty());
    assert_eq!(probe.role(), None);
    assert!(probe.receive(tail, 1012).is_empty());
    assert_eq!(probe.role(), None);
    let deadline = probe.next_deadline().unwrap();
    assert_eq!(deadline, 1000 + PROBE_TIMEOUT_MS);
    assert_eq!(probe.tick(deadline), vec![ver_request()]);
    probe.receive(&ver_reply_version(7, 11, 3), deadline + 5);
    assert_eq!(probe.role(), Some(ProbeRole::Span));
}

#[test]
fn a_frame_still_arriving_at_the_deadline_is_given_time_to_finish() {
    let mut probe = nrf52840_span();
    probe.start(1000);
    let deadline = probe.next_deadline().unwrap();
    let frame = rx_data_of_samples();
    let (head, tail) = frame.split_at(14);
    assert!(probe.receive(head, deadline - 1).is_empty());
    assert!(probe.tick(deadline).is_empty());
    assert_eq!(probe.role(), None);
    assert_eq!(probe.next_deadline(), Some(deadline + FRAME_ARRIVAL_MS));
    assert!(probe.receive(tail, deadline + 3).is_empty());
    assert_eq!(probe.tick(deadline + FRAME_ARRIVAL_MS), vec![ver_request()]);
    probe.receive(
        &ver_reply_version(7, 11, 3),
        deadline + FRAME_ARRIVAL_MS + 5,
    );
    assert_eq!(probe.role(), Some(ProbeRole::Span));
}

#[test]
fn a_span_relaying_frame_after_frame_is_still_asked_ver() {
    // Another frame has begun each time the probe looks: after whole frames, it is one more.
    let mut probe = nrf52840_span();
    probe.start(1000);
    let deadline = probe.next_deadline().unwrap();
    let frame = rx_data_of_samples();
    let stream = [frame.clone(), frame[..14].to_vec()].concat();
    assert!(probe.receive(&stream, deadline - 1).is_empty());
    assert!(probe.tick(deadline).is_empty());
    let stream = [frame[14..].to_vec(), frame[..14].to_vec()].concat();
    assert!(probe.receive(&stream, deadline + 3).is_empty());
    assert_eq!(probe.tick(deadline + FRAME_ARRIVAL_MS), vec![ver_request()]);
}

#[test]
fn bytes_that_look_like_a_frame_begun_do_not_hide_a_native_reply() {
    // `24 02 20` reads as a frame of 0x20 bytes that never comes. Given its time, it is no frame,
    // and the Verisense reply after it keeps `$` from the port.
    let mut probe = PortProbe::new(options(hint(USB_APPLICATION_PORT)));
    assert_eq!(probe.start(1000), vec![read_status()]);
    let bytes = [vec![0x24, 0x02, 0x20], status_reply()].concat();
    assert!(probe.receive(&bytes, 1010).is_empty());
    let deadline = probe.next_deadline().unwrap();
    assert!(probe.tick(deadline).is_empty());
    assert_eq!(probe.role(), None);
    assert!(probe.tick(deadline + FRAME_ARRIVAL_MS).is_empty());
    assert_eq!(probe.role(), Some(ProbeRole::VerisenseNative));
    assert_eq!(probe.next_deadline(), None);
}
