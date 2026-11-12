package com.shimmerresearch.logandstream.capture;

import java.io.File;
import java.io.IOException;
import java.io.RandomAccessFile;
import java.nio.file.Files;
import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Date;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.function.BiConsumer;

import com.shimmerresearch.logandstream.LogAndStreamProtocol;
import com.shimmerresearch.logandstream.SdDataFile;
import com.shimmerresearch.logandstream.SdDataFileException;
import com.shimmerresearch.logandstream.SdEntry;
import com.shimmerresearch.logandstream.SdResult;

/**
 * The SD card view's state (bindings/CAPTURE.md, "The SD card"): a Shimmer3R's card over Bluetooth,
 * its folders and free space; the files ticked downloaded into a folder, under Consensys' backup
 * layout or as the card lays them out, with progress, abort and resume; each verified; and the
 * verified deleted from the card with the folders they leave empty. The library does the work. Its
 * calls block; the view runs them off the Swing thread, one at a time.
 */
final class SdCard {

	/** A file to download, with its size on the card. */
	static final class SdFile {
		final String path;
		final long size;

		SdFile(String path, long size) {
			this.path = path;
			this.size = size;
		}
	}

	/** A download: the device's MAC, where it goes, its files, those done and those verified. Kept after it ends, to resume and to delete from. */
	static final class Run {
		final String mac;
		final File folder;
		/** The import's folder for Consensys: this host's local time, yyyy-MM-dd_HH.mm.ss. */
		final String stamp;
		final boolean consensys;
		final List<SdFile> files;
		final Set<String> done = new HashSet<String>();
		final List<String> verified = new ArrayList<String>();

		Run(String mac, File folder, String stamp, boolean consensys, List<SdFile> files) {
			this.mac = mac;
			this.folder = folder;
			this.stamp = stamp;
			this.consensys = consensys;
			this.files = files;
		}

		boolean finished() {
			return done.size() == files.size();
		}
	}

	/** The download under way: the file, which of how many, the bytes done of all, the rate and the time left. */
	static final class Progress {
		volatile int index;
		volatile int count;
		volatile String path = "";
		volatile long total;
		volatile long done;
		/** Held already when it started: not counted in the rate. */
		volatile long resumedFrom;
		final long startedMs = System.nanoTime() / 1_000_000;

		double bytesPerSecond() {
			double s = (System.nanoTime() / 1_000_000 - startedMs) / 1000.0;
			return s > 0 ? (done - Math.min(done, resumedFrom)) / s : 0;
		}

		double secondsLeft() {
			double rate = bytesPerSecond();
			return rate > 0 ? (total - Math.min(total, done)) / rate : Double.NaN;
		}
	}

	private final Map<String, List<SdEntry>> folders = new HashMap<String, List<SdEntry>>();
	private Device device;
	/** The free and total KiB; null until read. */
	private volatile double[] free;
	/** The folder shown ("/" the root). */
	private volatile String at = "/";
	/** The paths ticked in it. */
	final Set<String> selected = Collections.synchronizedSet(new LinkedHashSet<String>());
	private volatile Run run;
	private volatile Progress progress;
	/** Consensys' backup layout: {@code <stamp>/<MAC>/<the card's path>}; on unless turned off. */
	volatile boolean consensys = true;

	SdCard(Device device) {
		this.device = device;
	}

	/** The device now: a new one (a reconnection) reads the card afresh, and keeps the download, to resume. */
	synchronized void attach(Device d) {
		if (d == device) {
			return;
		}
		device = d;
		free = null;
		folders.clear();
		at = "/";
		selected.clear();
	}

	Device device() {
		return device;
	}

	double[] free() {
		return free;
	}

	String at() {
		return at;
	}

	Run run() {
		return run;
	}

	Progress progress() {
		return progress;
	}

	/** The folder shown's entries. */
	synchronized List<SdEntry> entries() {
		List<SdEntry> e = folders.get(at);
		return e == null ? Collections.<SdEntry>emptyList() : new ArrayList<SdEntry>(e);
	}

	/** Whether there is a download to resume, with this device (by its MAC). */
	boolean resumable() {
		Run r = run;
		String mac = device == null ? null : device.figures().macAddress;
		return r != null && !r.finished() && (r.mac == null ? mac == null : r.mac.equals(mac));
	}

	static String child(String dir, String name) {
		return dir.equals("/") ? name : dir + "/" + name;
	}

	static String parent(String path) {
		int i = path.lastIndexOf('/');
		return i < 0 ? "/" : path.substring(0, i);
	}

	/** This host's local time as Consensys names an import's folder: 2026-11-03_14.25.01. */
	static String importStamp(long ms) {
		return new SimpleDateFormat("yyyy-MM-dd_HH.mm.ss", Locale.ROOT).format(new Date(ms));
	}

	// --- Reading the card ----------------------------------------------------------------------------

	/** The free space and the card's root. What failed, or null. */
	String open() {
		Answer space = sd(LogAndStreamProtocol::sdFreeSpace, Device.SD_FREE_SPACE_MS, "the SD free space");
		if (!space.complete) {
			return space.message;
		}
		free = space.figures;
		synchronized (this) {
			folders.clear();
			at = "/";
			selected.clear();
		}
		return list("/");
	}

	/** Shows a folder, listing it the first time. What failed, or null. */
	String openFolder(String path) {
		boolean listed;
		synchronized (this) {
			listed = folders.containsKey(path);
		}
		if (!listed) {
			String problem = list(path);
			if (problem != null) {
				return problem;
			}
		}
		at = path;
		selected.clear();
		return null;
	}

	/** Every entry of a folder, 16 at a time, asking again from the next while more follow. */
	private String list(String path) {
		List<SdEntry> entries = new ArrayList<SdEntry>();
		while (true) {
			int start = entries.size();
			Answer r = sd((p, m, w) -> p.sdListDirectory(path, start, m, w), Device.STEP_MS, "the SD listing of " + path);
			if (!r.complete) {
				return r.message;
			}
			entries.addAll(r.entries);
			if (r.figures.length < 2 || r.figures[1] != 1 || r.entries.isEmpty()) {
				break;
			}
		}
		synchronized (this) {
			folders.put(path, entries);
		}
		return null;
	}

	// --- Downloading ---------------------------------------------------------------------------------

	/** The files ticked, folders walked (listing what has not been listed), downloaded into {@code folder}. What failed, or null. */
	String download(File folder) {
		List<SdFile> files = new ArrayList<SdFile>();
		for (SdEntry e : entries()) {
			String path = child(at, e.name);
			if (!selected.contains(path) || e.nameTruncated) {
				continue;
			}
			if (e.directory) {
				String problem = walk(path, files);
				if (problem != null) {
					return problem;
				}
			} else {
				files.add(new SdFile(path, e.size));
			}
		}
		if (files.isEmpty()) {
			return "nothing ticked to download";
		}
		long total = 0;
		for (SdFile f : files) {
			total += f.size;
		}
		run = new Run(device.figures().macAddress, folder, importStamp(System.currentTimeMillis()), consensys, files);
		device.note("downloading " + files.size() + " file(s), " + Text.bytes(total));
		return resume();
	}

	private String walk(String dir, List<SdFile> files) {
		boolean listed;
		synchronized (this) {
			listed = folders.containsKey(dir);
		}
		if (!listed) {
			String problem = list(dir);
			if (problem != null) {
				return problem;
			}
		}
		List<SdEntry> entries;
		synchronized (this) {
			entries = new ArrayList<SdEntry>(folders.get(dir));
		}
		for (SdEntry e : entries) {
			if (e.nameTruncated) {
				continue;
			}
			String path = child(dir, e.name);
			if (e.directory) {
				String problem = walk(path, files);
				if (problem != null) {
					return problem;
				}
			} else {
				files.add(new SdFile(path, e.size));
			}
		}
		return null;
	}

	/**
	 * Carries on with the download: a file already whole in the folder is not read again, one part
	 * held resumes from its size. Stops at the first that does not finish (aborted, the link lost).
	 * What failed, or null.
	 */
	String resume() {
		Run r = run;
		if (r == null) {
			return "nothing to resume";
		}
		Progress p = new Progress();
		p.count = r.files.size();
		for (SdFile f : r.files) {
			p.total += f.size;
		}
		progress = p;
		try {
			for (int index = 0; index < r.files.size(); index++) {
				SdFile f = r.files.get(index);
				p.index = index;
				p.path = f.path;
				if (r.done.contains(f.path)) {
					p.done += f.size;
					continue;
				}
				String target = r.consensys ? device.sdBackupPath(f.path, r.stamp) : f.path;
				File file = new File(r.folder, target.replace('/', File.separatorChar));
				File dir = file.getParentFile();
				if (!dir.isDirectory() && !dir.mkdirs()) {
					return "cannot make " + dir;
				}
				long held = file.exists() ? file.length() : -1;
				long offset = held >= 0 && held <= f.size ? held : 0;
				long start = p.done;
				p.done += offset;
				p.resumedFrom += offset;
				if (offset < f.size) {
					final boolean[] failed = new boolean[1];
					Answer result;
					try (RandomAccessFile out = new RandomAccessFile(file, "rw")) {
						out.setLength(offset);
						result = download(f.path, offset, (at, bytes) -> {
							try {
								out.seek(at);
								out.write(bytes);
							} catch (IOException e) {
								failed[0] = true;
							}
							p.done = start + at + bytes.length;
						});
					} catch (IOException e) {
						return target + ": " + e.getMessage();
					}
					if (!result.complete) {
						return result.message;
					}
					if (failed[0]) {
						return target + ": a write to the file failed";
					}
				} else {
					device.note(f.path + ": already whole in the folder");
				}
				r.done.add(f.path);
				String why = unverified(file, f.size);
				if (why != null) {
					device.note("WARN " + f.path + ": not verified, so not to be deleted (" + why + ")");
				} else {
					r.verified.add(f.path);
					device.note(f.path + ": verified, " + Text.bytes(f.size));
				}
				p.done = start + f.size;
			}
			device.note("downloaded " + r.done.size() + " file(s), " + r.verified.size() + " verified, into "
					+ (r.consensys ? new File(r.folder, r.stamp) : r.folder));
			return null;
		} finally {
			progress = null;
		}
	}

	/** Stops the download under way. */
	void abort() {
		device.note("aborting the download");
		device.sdAbort();
	}

	/**
	 * A file downloaded whole and read by the library as a logged file: its size the size the card
	 * listed, its header parsed, at least one record. Why not, or null if it is.
	 */
	static String unverified(File file, long size) {
		byte[] data;
		try {
			data = Files.readAllBytes(file.toPath());
		} catch (IOException e) {
			return "it cannot be read back";
		}
		if (data.length != size) {
			return data.length + " bytes where the card has " + size;
		}
		try (SdDataFile reader = new SdDataFile()) {
			reader.receive(data);
			reader.finish();
			return reader.getRecords() > 0 ? null : "no records";
		} catch (SdDataFileException e) {
			return e.getMessage();
		}
	}

	// --- Deleting ------------------------------------------------------------------------------------

	/**
	 * Deletes the verified files from the card, then the folders they leave empty, deepest first,
	 * inside data/ only (the firmware deletes nothing else); a folder not listed here is left alone,
	 * and the card refuses one that is not empty. The view goes up to the nearest folder still there.
	 * What failed, or null.
	 */
	String deleteVerified() {
		Run r = run;
		if (r == null || r.verified.isEmpty()) {
			return "nothing verified to delete";
		}
		String problem = null;
		List<String> emptied = new ArrayList<String>();
		for (String path : new ArrayList<String>(r.verified)) {
			Answer result = sd((p, m, w) -> p.sdDelete(path, m, w), Device.STEP_MS, "the SD delete of " + path);
			if (!result.complete) {
				problem = problem == null ? result.message : problem;
				continue;
			}
			r.verified.remove(path);
			String dir = parent(path);
			remove(dir, path);
			if (!emptied.contains(dir)) {
				emptied.add(dir);
			}
		}
		while (!emptied.isEmpty()) {
			String dir = emptied.get(0);
			for (String d : emptied) {
				if (d.split("/").length > dir.split("/").length) {
					dir = d;
				}
			}
			emptied.remove(dir);
			List<SdEntry> left;
			synchronized (this) {
				left = folders.get(dir);
			}
			if (!dir.startsWith("data/") || left == null || !left.isEmpty()) {
				continue;
			}
			String folder = dir;
			Answer result = sd((p, m, w) -> p.sdDelete(folder, m, w), Device.STEP_MS, "the SD delete of " + folder);
			if (!result.complete) {
				problem = problem == null ? result.message : problem;
				continue;
			}
			String up = parent(dir);
			synchronized (this) {
				folders.remove(dir);
			}
			remove(up, dir);
			if (!emptied.contains(up)) {
				emptied.add(up);
			}
		}
		synchronized (this) {
			while (!at.equals("/") && !folders.containsKey(at)) {
				at = parent(at);
			}
		}
		selected.clear();
		return problem;
	}

	/** Drops {@code path} from its folder's listing. */
	private synchronized void remove(String dir, String path) {
		List<SdEntry> listed = folders.get(dir);
		if (listed != null) {
			listed.removeIf(e -> child(dir, e.name).equals(path));
		}
	}

	/** How an SD call ended: the library's result, or not complete, saying why the session could not finish it. */
	private static final class Answer {
		final boolean complete;
		final String message;
		final double[] figures;
		final List<SdEntry> entries;

		Answer(SdResult r) {
			complete = r.complete;
			message = r.message;
			figures = r.figures;
			entries = r.entries;
		}

		Answer(Session.Failed e) {
			complete = false;
			message = "SD card: " + e.getMessage();
			figures = new double[0];
			entries = Collections.emptyList();
		}
	}

	private Answer sd(Session.Call<LogAndStreamProtocol> call, long ms, String what) {
		try {
			return new Answer(device.sd(call, ms, what));
		} catch (Session.Failed e) {
			return new Answer(e);
		}
	}

	private Answer download(String path, long offset, BiConsumer<Long, byte[]> onData) {
		try {
			return new Answer(device.sdDownload(path, offset, onData));
		} catch (Session.Failed e) {
			return new Answer(e);
		}
	}
}
