package com.shimmerresearch.hostcore.logandstream;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

import com.sun.jna.Pointer;

import com.shimmerresearch.hostcore.FileRecords;
import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * A kind of file the firmware writes beside each SD data file (C ABI 22). Each kind has a root of its
 * own on the card, with the data file's path under it: events/ for the event file, which has the data
 * file's name, and audio/ for the WAV and the fingerprint file, which add .WAV and .AFP to it.
 * {@link LogAndStreamProtocol#sdCompanionPath} gives a data path's companion of a kind, and
 * {@link LogAndStreamProtocol#sdDataPathForCompanion} the data path a companion belongs with;
 * {@link FileRecords} reads the files.
 */
public final class SdCompanionKind {

	/**
	 * {@link LogAndStreamProtocol#sdCompanionPath}'s extension for none: a folder, or a kind whose
	 * files have none.
	 */
	public static final int NO_EXTENSION = NativeLibrary.SD_COMPANION_NO_EXTENSION;

	/** Which kind it is, from 0: {@link LogAndStreamProtocol#sdCompanionPath}'s kind. */
	public final int index;
	/** Its name, the root of its tree on the card ("events", "audio"). */
	public final String name;
	/**
	 * Its files' extensions, each with its dot (".WAV", ".AFP"), one file each, in the order
	 * {@link LogAndStreamProtocol#sdCompanionPath} numbers them; empty for the event file, which has
	 * the data file's own name.
	 */
	public final List<String> extensions;

	private SdCompanionKind(int index, String name, List<String> extensions) {
		this.index = index;
		this.name = name;
		this.extensions = Collections.unmodifiableList(extensions);
	}

	/** Every kind, in order. */
	public static List<SdCompanionKind> all() {
		NativeLibrary lib = NativeLibrary.Holder.LIB;
		int count = lib.shimmer_host_core_logandstream_sd_companion_kind_count();
		List<SdCompanionKind> kinds = new ArrayList<SdCompanionKind>(count);
		for (int kind = 0; kind < count; kind++) {
			int extensionCount = lib.shimmer_host_core_logandstream_sd_companion_extension_count(kind);
			List<String> extensions = new ArrayList<String>(extensionCount);
			for (int i = 0; i < extensionCount; i++) {
				extensions.add(text(lib.shimmer_host_core_logandstream_sd_companion_extension(kind, i)));
			}
			kinds.add(new SdCompanionKind(kind, text(lib.shimmer_host_core_logandstream_sd_companion_kind_name(kind)), extensions));
		}
		return Collections.unmodifiableList(kinds);
	}

	@Override
	public String toString() {
		return name + " " + extensions;
	}

	private static String text(Pointer p) {
		return p == null ? null : p.getString(0, "UTF-8");
	}
}
