package com.shimmerresearch.protocolcore;

import java.util.Collections;

import com.sun.jna.Library;
import com.sun.jna.Native;
import com.sun.jna.Pointer;
import com.sun.jna.ptr.IntByReference;

/**
 * The C ABI, as declared in include/shimmer_protocol.h, mapped one to one. uint32_t is int,
 * uint64_t is long; a protocol is an opaque Pointer. Strings from the core are read as UTF-8 from
 * the returned pointers; the one string passed in (link_lost's reason) is encoded as UTF-8 by JNA.
 */
interface NativeCore extends Library {

	String LIBRARY = "shimmer_protocol";

	int shimmer_abi_version();

	String shimmer_version();

	Pointer shimmer_protocol_new();

	void shimmer_protocol_free(Pointer protocol);

	int shimmer_protocol_connect(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_protocol_receive(Pointer protocol, byte[] data, int len, long monotonicMs, long wallMs);

	int shimmer_protocol_tick(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_protocol_start_streaming(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_protocol_stop_streaming(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_protocol_link_lost(Pointer protocol, String reason, long monotonicMs, long wallMs);

	int shimmer_protocol_state(Pointer protocol);

	long shimmer_protocol_next_deadline(Pointer protocol);

	double shimmer_protocol_sampling_rate(Pointer protocol);

	int shimmer_protocol_channel_count(Pointer protocol);

	Pointer shimmer_protocol_channel_name(Pointer protocol, int i);

	Pointer shimmer_protocol_channel_units(Pointer protocol, int i);

	int shimmer_protocol_channel_format(Pointer protocol, int i);

	Pointer shimmer_protocol_next_write(Pointer protocol, IntByReference len);

	int shimmer_protocol_next_event(Pointer protocol);

	int shimmer_protocol_event_state(Pointer protocol);

	Pointer shimmer_protocol_event_text(Pointer protocol);

	Pointer shimmer_protocol_event_values(Pointer protocol, IntByReference count);

	Pointer shimmer_protocol_event_packet(Pointer protocol, IntByReference len);

	int ABI_VERSION = 1;

	int OK = 0;
	int ERROR_ARGUMENT = -1;
	int ERROR_INTERNAL = -2;

	int EVENT_NONE = 0;
	int EVENT_STATE_CHANGED = 1;
	int EVENT_INITIALISED = 2;
	int EVENT_SAMPLE = 3;
	int EVENT_ERROR = 4;
	int EVENT_DISCARDED = 5;
	int EVENT_LINK_LOST = 6;

	/** The library, loaded once: from jna.library.path, or from this jar's platform folder. */
	final class Holder {
		static final NativeCore LIB = load();

		private static NativeCore load() {
			NativeCore lib;
			try {
				lib = Native.load(LIBRARY, NativeCore.class,
						Collections.singletonMap(Library.OPTION_STRING_ENCODING, "UTF-8"));
			} catch (UnsatisfiedLinkError e) {
				throw new UnsatisfiedLinkError("the protocol core's library (" + LIBRARY + ") was not found for "
						+ com.sun.jna.Platform.RESOURCE_PREFIX + ": build it with 'cargo build --release' and set"
						+ " jna.library.path to target/release, or use a jar that carries it (" + e.getMessage() + ")");
			}
			int abi = lib.shimmer_abi_version();
			if (abi != ABI_VERSION) {
				throw new UnsatisfiedLinkError("the protocol core's library has ABI version " + abi
						+ ", this binding needs " + ABI_VERSION);
			}
			return lib;
		}
	}
}
