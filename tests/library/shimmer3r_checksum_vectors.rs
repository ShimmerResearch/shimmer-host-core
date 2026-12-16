//! The Shimmer checksum (`crc::crc`, the Java driver's ShimmerCrc) against the known answers of the
//! firmware's own CRC self-test (testCrcDriver, log-and-stream-common CRC/shimmer_crc.c): a CRC-16
//! from the initial value 0xB0CA, a message of odd length padded with a zero byte, sent low byte
//! first. The firmware checksums its replies and data packets with it, and the frames of its SD
//! file transfer.

use shimmer_host_core::common::crc::crc;

#[test]
fn the_checksum_gives_the_firmware_self_tests_known_answers() {
    // The bytes 1 to n, and the checksum the self-test expects.
    for (n, expected) in [(8u8, 0x48AAu16), (9, 0x2A5D), (10, 0x8B17), (11, 0x794E)] {
        let message: Vec<u8> = (1..=n).collect();
        assert_eq!(crc(&message), expected.to_le_bytes(), "1 to {}", n);
    }
}
