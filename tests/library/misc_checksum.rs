//! The link checksum on its own: the Shimmer UART CRC (`crc::crc`) against the Java driver's
//! ShimmerCrc. The firmware appends it to every reply and data packet once the handshake has
//! turned checksums on, and its wired dock protocol checksums each packet the same way, so the
//! Java driver's wired packets are vectors for it too. Every expected value here was computed by
//! the Java ShimmerCrc itself. tests/logandstream/framing.rs covers the checksum on the wire.

use shimmer_host_core::common::crc::crc;

/// What the Java ShimmerCrc.shimmerUartCrcCalc gives every one-byte input and then every two-byte
/// input (first byte outer), as checksum LSB | MSB << 8, folded into one Java long in that order
/// as `sum = sum * 31 + checksum`, wrapping. Run on the Java: 65,792 inputs.
const JAVA_ONE_AND_TWO_BYTE_DIGEST: i64 = 2509673483257444352;

#[test]
fn the_java_drivers_wired_packets_carry_the_same_checksum() {
    // AbstractCommsProtocolWired.TEST_ACK: `$`, an ACK, then its checksum.
    assert_eq!(crc(&[0x24, 0xFF]), [0xD9, 0xB2]);
    // The wired commands as the Java driver assembles them: `$`, the command, its length, the
    // component and property, then any value. READ MAC, READ VER, READ BAT.VALUE, and WRITE
    // GSR.RANGE of 2.
    for (packet, expected) in [
        (vec![0x24, 0x03, 0x02, 0x01, 0x02], [0xFB, 0xEF]),
        (vec![0x24, 0x03, 0x02, 0x01, 0x03], [0xCA, 0xDC]),
        (vec![0x24, 0x03, 0x02, 0x02, 0x02], [0xAB, 0xB6]),
        (vec![0x24, 0x01, 0x03, 0x05, 0x03, 0x02], [0x7F, 0x12]),
    ] {
        assert_eq!(crc(&packet), expected, "{:02X?}", packet);
    }
}

#[test]
fn every_one_and_two_byte_input_checks_as_the_java_driver_checks_it() {
    // These are the inputs where the seed (0xB0CA) and the step for each byte show most plainly:
    // a one-byte input is the seed folded with that byte and then the zero pad.
    let mut digest: i64 = 0;
    let mut fold = |checksum: [u8; 2]| {
        digest = digest
            .wrapping_mul(31)
            .wrapping_add(i64::from(u16::from_le_bytes(checksum)));
    };
    for a in 0..=255u8 {
        fold(crc(&[a]));
    }
    for a in 0..=255u8 {
        for b in 0..=255u8 {
            fold(crc(&[a, b]));
        }
    }
    assert_eq!(digest, JAVA_ONE_AND_TWO_BYTE_DIGEST);
}

#[test]
fn the_checksum_goes_low_byte_first_and_any_flipped_bit_breaks_it() {
    // READ MAC: the checksum the Java driver appends is 0xEFFB, low byte first.
    let body = [0x24, 0x03, 0x02, 0x01, 0x02];
    let checksum = crc(&body);
    assert_eq!(u16::from_le_bytes(checksum), 0xEFFB);
    let packet = [&body[..], &checksum[..]].concat();
    let checks = |p: &[u8]| crc(&p[..body.len()])[..] == p[body.len()..];
    assert!(checks(&packet));

    // A single bit flipped anywhere in the packet, in the body or the checksum, fails the check.
    for i in 0..packet.len() {
        for bit in 0..8 {
            let mut bad = packet.clone();
            bad[i] ^= 1 << bit;
            assert!(!checks(&bad), "byte {} bit {}", i, bit);
        }
    }
}

#[test]
fn an_odd_length_input_is_padded_with_one_zero_byte() {
    // ShimmerCrc folds a 0x00 after the last byte of an odd-length input, so it checks the same as
    // the input with that byte written out.
    assert_eq!(crc(&[0x24, 0x03, 0x02]), [0x6A, 0xD2]);
    assert_eq!(crc(&[0x24, 0x03, 0x02, 0x00]), [0x6A, 0xD2]);
    let ramp: Vec<u8> = (1..=25).collect();
    let padded = [&ramp[..], &[0x00]].concat();
    assert_eq!(crc(&ramp), crc(&padded));
    // A bare ACK, one byte: in one-byte mode the device sends the low byte, 0xF4, as the
    // recordings carry it.
    assert_eq!(crc(&[0xFF]), [0xF4, 0x65]);
}
