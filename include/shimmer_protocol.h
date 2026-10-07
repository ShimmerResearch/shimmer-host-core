/*
 * shimmer_protocol.h: the C interface to the Shimmer protocol core (ABI version 2).
 *
 * The Shimmer LogAndStream protocol (Shimmer3 from LogAndStream v1.01.003, and Shimmer3R) as an
 * I/O-free state machine, with the device model behind it: configuration, calibration and
 * decoding. Every language binds this one interface; the core itself is Rust (src/ffi.rs).
 *
 * The host owns the transport and the clocks. It creates one protocol per link and calls:
 *
 *   connect         once the link is open
 *   receive         with every chunk of bytes the device sends, in order
 *   tick            whenever next_deadline is due
 *   start_streaming / stop_streaming
 *   start_data_rate_test
 *   link_lost       if the link goes; the protocol then stays DISCONNECTED
 *
 * After each of those calls it drains what the call produced: every write, which it sends to the
 * device as one write each (next_write until it returns NULL); then every event (next_event until
 * it returns SHIMMER_EVENT_NONE, reading each event with the event_ accessors). Nothing calls back
 * into the host, and nothing blocks, sleeps or reads a clock.
 *
 * Time. Every input takes the time on two clocks:
 *   monotonic_ms  a clock that never jumps (e.g. QueryPerformanceCounter, CLOCK_MONOTONIC,
 *                 System.nanoTime, performance.now), in milliseconds from any origin. Timeouts and
 *                 next_deadline use it.
 *   wall_ms       milliseconds since the Unix epoch. The device's clock is set from it (SET_RWC),
 *                 and it is each sample's PC timestamp.
 *
 * Samples. Once the handshake has read the device's channel list (from the INITIALISED event on),
 * channel_count/_name/_units/_format describe the columns of every sample, and they do not change.
 * A SAMPLE event's values are one double per column, in that order. The names, units and order are
 * the Java driver's (ObjectCluster's channels, each calibrated and then raw).
 *
 * The data-rate test. From READY, start_data_rate_test runs the firmware's SET_DATA_RATE_TEST for
 * the given time: the device sends test packets as fast as the link carries them and the core
 * counts what arrives, to measure the link itself. The state is TESTING meanwhile. DATA_RATE_PROGRESS
 * events come every 250 ms, then exactly one DATA_RATE_RESULT, and the state is READY again (unless
 * the link was lost or the protocol failed). Both events' event_values are seven doubles: bytes,
 * elapsed ms, KiB/s (bytes / 1024 per second), whole packets, packets missing by their counters,
 * bytes not in a whole packet, and complete (1 if the test measured for its whole duration and the
 * device then stopped, else 0; always 0 in progress). DATA_RATE_RESULT's event_text gives the
 * figures, or why the test ended early: the device refuses it (a NACK) while logging to its SD card.
 *
 * Memory. The protocol owns everything it returns. A returned pointer stays valid until the next
 * call that replaces it (next_write for a write; next_event for an event's text, values and
 * packet) or until shimmer_protocol_free. Copy what you keep.
 *
 * Lengths, counts and indices are uint32_t, the same width on every platform.
 *
 * Threads. A protocol is not thread-safe: call it from one thread at a time. Separate protocols
 * are independent.
 *
 * Errors. Input calls and shimmer_protocol_state return SHIMMER_OK (0) or a negative code. A
 * protocol failure (a timeout, an unsupported device) is not an error code: it is an ERROR event
 * and the FAILED state. SHIMMER_ERROR_INTERNAL means a bug in the core; that protocol refuses all
 * further calls (queries return their "none" value). No panic or exception crosses this interface.
 */

#ifndef SHIMMER_PROTOCOL_H
#define SHIMMER_PROTOCOL_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define SHIMMER_PROTOCOL_ABI_VERSION 2

#define SHIMMER_OK 0
#define SHIMMER_ERROR_ARGUMENT (-1) /* a null protocol or pointer */
#define SHIMMER_ERROR_INTERNAL (-2) /* a bug in the core; the protocol can no longer be used */

/* States, as returned by shimmer_protocol_state and shimmer_protocol_event_state. */
#define SHIMMER_STATE_DISCONNECTED 0
#define SHIMMER_STATE_CONNECTING 1 /* the handshake is in progress */
#define SHIMMER_STATE_READY 2      /* configured, not streaming */
#define SHIMMER_STATE_STARTING 3
#define SHIMMER_STATE_STREAMING 4
#define SHIMMER_STATE_STOPPING 5
#define SHIMMER_STATE_FAILED 6
#define SHIMMER_STATE_TESTING 7 /* the data-rate test is running */

/* Events, as returned by shimmer_protocol_next_event. */
#define SHIMMER_EVENT_NONE 0
#define SHIMMER_EVENT_STATE_CHANGED 1 /* event_state: the new state */
#define SHIMMER_EVENT_INITIALISED 2   /* event_text: a summary; the channels are known */
#define SHIMMER_EVENT_SAMPLE 3        /* event_values, event_packet */
#define SHIMMER_EVENT_ERROR 4         /* event_text: why the protocol failed */
#define SHIMMER_EVENT_DISCARDED 5     /* event_text: what was dropped or ignored, for information */
#define SHIMMER_EVENT_LINK_LOST 6     /* event_text: the reason given to link_lost */
#define SHIMMER_EVENT_DATA_RATE_PROGRESS 7 /* event_values: the data-rate test so far (see above) */
#define SHIMMER_EVENT_DATA_RATE_RESULT 8   /* event_values, event_text: how the test ended */

/* Channel formats, as returned by shimmer_protocol_channel_format. */
#define SHIMMER_FORMAT_CALIBRATED 0
#define SHIMMER_FORMAT_RAW 1 /* as the device sent it */

typedef struct ShimmerProtocol ShimmerProtocol;

/* The library */
uint32_t shimmer_abi_version(void); /* SHIMMER_PROTOCOL_ABI_VERSION of the library loaded */
const char *shimmer_version(void);  /* the core's version, e.g. "0.1.0" */
/* A buffer in the library's memory, for hosts that must place input there (WebAssembly). */
uint8_t *shimmer_buffer_alloc(uint32_t len);
void shimmer_buffer_free(uint8_t *buffer, uint32_t len); /* the same len; NULL is ignored */

/* A protocol's life */
ShimmerProtocol *shimmer_protocol_new(void);
void shimmer_protocol_free(ShimmerProtocol *protocol); /* NULL is ignored */

/* Input */
int32_t shimmer_protocol_connect(ShimmerProtocol *protocol, uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_protocol_receive(ShimmerProtocol *protocol, const uint8_t *data, uint32_t len,
                                 uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_protocol_tick(ShimmerProtocol *protocol, uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_protocol_start_streaming(ShimmerProtocol *protocol, uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_protocol_stop_streaming(ShimmerProtocol *protocol, uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_protocol_start_data_rate_test(ShimmerProtocol *protocol, uint32_t duration_ms, uint64_t monotonic_ms,
                                              uint64_t wall_ms);
/* reason: UTF-8, NULL-terminated, or NULL */
int32_t shimmer_protocol_link_lost(ShimmerProtocol *protocol, const char *reason, uint64_t monotonic_ms,
                                   uint64_t wall_ms);

/* Queries */
int32_t shimmer_protocol_state(ShimmerProtocol *protocol);
int64_t shimmer_protocol_next_deadline(ShimmerProtocol *protocol); /* monotonic ms, or -1: none */
double shimmer_protocol_sampling_rate(ShimmerProtocol *protocol);  /* Hz; NaN before the handshake */
uint32_t shimmer_protocol_channel_count(ShimmerProtocol *protocol); /* 0 before the channel list */
const char *shimmer_protocol_channel_name(ShimmerProtocol *protocol, uint32_t i);  /* NULL if out of range */
const char *shimmer_protocol_channel_units(ShimmerProtocol *protocol, uint32_t i); /* NULL if out of range */
int32_t shimmer_protocol_channel_format(ShimmerProtocol *protocol, uint32_t i);    /* -1 if out of range */

/* Output: writes first, then events */
const uint8_t *shimmer_protocol_next_write(ShimmerProtocol *protocol, uint32_t *len); /* NULL: none */
int32_t shimmer_protocol_next_event(ShimmerProtocol *protocol); /* makes it current; NONE: none */
int32_t shimmer_protocol_event_state(ShimmerProtocol *protocol);                   /* -1: not STATE_CHANGED */
const char *shimmer_protocol_event_text(ShimmerProtocol *protocol);                /* NULL: no text */
const double *shimmer_protocol_event_values(ShimmerProtocol *protocol, uint32_t *count); /* NULL: none */
const uint8_t *shimmer_protocol_event_packet(ShimmerProtocol *protocol, uint32_t *len);  /* NULL: not SAMPLE */

#ifdef __cplusplus
}
#endif

#endif /* SHIMMER_PROTOCOL_H */
