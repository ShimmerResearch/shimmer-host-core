package com.shimmerresearch.hostcore.capture;

import java.io.File;
import java.io.IOException;
import java.io.RandomAccessFile;
import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Date;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Iterator;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.function.Consumer;

import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.logandstream.LogAndStreamSession;
import com.shimmerresearch.hostcore.logandstream.SdCompanionKind;
import com.shimmerresearch.hostcore.logandstream.SdDataFile;
import com.shimmerresearch.hostcore.logandstream.SdDataFileException;
import com.shimmerresearch.hostcore.logandstream.SdEntry;
import com.shimmerresearch.hostcore.logandstream.SdResult;

/**
 * The SD card view's state (bindings/CAPTURE.md, The SD card): a Shimmer3R's card over Bluetooth,
 * its folders and free space; the files ticked downloaded into a folder, under Consensys' backup
 * layout or as the card lays them out, with progress, abort and resume; each verified, and the
 * verified deleted from the card with the folders they leave empty. The files the firmware writes
 * beside a data file (events/ and audio/), where the device has them, go with their session: listed
 * before anything is downloaded, then, as the card lays them out, each downloaded after its data file
 * and verified by the library's reader for its kind; in Consensys' layout they stay on the card, and
 * the view says how many. The library does the work; its calls block: off the main thread.
 */
final class SdCard {

	/** A file to download, with its size on the card. */
	static final class SdFile {
		final String path;
		final long size;
		/** Null for a data file; for a file written beside one, the reader for its kind. */
		final OpenedFile.Kind companion;

		SdFile(String path, long size) {
			this(path, size, null);
		}

		SdFile(String path, long size, OpenedFile.Kind companion) {
			this.path = path;
			this.size = size;
			this.companion = companion;
		}
	}

	/** The FatFs results of a listing refused as not found, FR_NO_FILE and FR_NO_PATH: that session has none of that kind. */
	static final int FR_NO_FILE = 4;
	static final int FR_NO_PATH = 5;

	/** A download: the device's MAC, where it goes, its files, those done and those verified. Kept after it ends, to resume and to delete from. */
	static final class Run {
		final String mac;
		final File folder;
		/** The import's folder for Consensys: this host's local time, yyyy-MM-dd_HH.mm.ss. */
		final String stamp;
		final boolean consensys;
		final List<SdFile> files;
		final Set<String> done = Collections.synchronizedSet(new HashSet<String>());
		final List<String> verified = Collections.synchronizedList(new ArrayList<String>());
		/** In Consensys' layout, the files written beside the data files taken that stay on the card; 0 otherwise. */
		volatile int companionsLeft;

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

	/** The download under way, for its progress. */
	static final class Progress {
		volatile int index;
		final int count;
		volatile String path = "";
		final long total;
		volatile long done;
		/** Held already when it started: not counted in the rate. */
		volatile long resumedFrom;
		final double started = Device.now();

		Progress(int count, long total) {
			this.count = count;
			this.total = total;
		}

		double bytesPerSecond() {
			double s = Device.now() - started;
			return s > 0 ? (done - Math.min(done, resumedFrom)) / s : 0;
		}

		/** The file, which of how many, the bytes done of all, the rate, and the time left. */
		String describe() {
			double rate = bytesPerSecond();
			double left = rate > 0 ? (total - Math.min(total, done)) / rate : Double.NaN;
			return path + " (" + (index + 1) + " of " + count + "), " + Text.bytes(done) + " of " + Text.bytes(total) + ", "
					+ Text.bytes((long) rate) + "/s, " + (Double.isNaN(left) ? "-" : Text.number(left, 0) + " s") + " left";
		}
	}

	private final Map<String, List<SdEntry>> mFolders = new HashMap<String, List<SdEntry>>();
	private volatile Device mDevice;
	/** The free and total KiB; null until read. */
	volatile double[] free;
	/** The folder shown ("/" the root). */
	volatile String at = "/";
	/** The paths ticked in it. */
	final Set<String> selected = Collections.synchronizedSet(new LinkedHashSet<String>());
	volatile Run run;
	volatile Progress progress;
	volatile boolean busy;
	/** Consensys' backup layout: {@code <stamp>/<MAC>/<the card's path>}. */
	volatile boolean consensys = true;

	SdCard(Device device) {
		mDevice = device;
	}

	Device device() {
		return mDevice;
	}

	/** The entries of the folder shown, as listed. */
	List<SdEntry> entries() {
		synchronized (mFolders) {
			List<SdEntry> e = mFolders.get(at);
			return e == null ? Collections.<SdEntry>emptyList() : new ArrayList<SdEntry>(e);
		}
	}

	/** A download stopped before its end, with the same device (by its MAC), to carry on. */
	boolean resumable() {
		Run r = run;
		String mac = mDevice.figures().macAddress;
		return r != null && !r.finished() && (r.mac == null ? mac == null : r.mac.equals(mac));
	}

	/** The device now: a new one (a reconnection) reads the card afresh, and keeps the download, to resume. */
	void attach(Device device) {
		if (device == mDevice) {
			return;
		}
		mDevice = device;
		free = null;
		synchronized (mFolders) {
			mFolders.clear();
		}
		at = "/";
		selected.clear();
	}

	/**
	 * The file {@code relative} (a path on the card, or its backup path) names under {@code folder},
	 * or null where it would lie anywhere else: {@code ..} or a link taking it out
	 * (bindings/CAPTURE.md). A file is made only inside the folder chosen.
	 */
	static File inside(File folder, String relative) {
		if (relative.isEmpty()) {
			return null;
		}
		try {
			String base = folder.getCanonicalPath();
			File target = new File(folder, relative).getCanonicalFile();
			return target.getPath().startsWith(base + File.separator) ? target : null;
		} catch (IOException e) {
			return null;
		}
	}

	static String child(String dir, String name) {
		return dir.equals("/") ? name : dir + "/" + name;
	}

	static String parent(String path) {
		int i = path.lastIndexOf('/');
		return i < 0 ? "/" : path.substring(0, i);
	}

	/** This host's local time as Consensys names an import's folder: 2026-11-03_14.25.01. */
	static String importStamp(long atMs) {
		return new SimpleDateFormat("yyyy-MM-dd_HH.mm.ss", Locale.ROOT).format(new Date(atMs));
	}

	/** An entry's last write, in this host's local time (the card's FAT time is the device's clock, which keeps UTC). */
	static String modified(SdEntry e) {
		return e.modifiedMs <= 0 ? "-" : new SimpleDateFormat("yyyy-MM-dd HH:mm:ss", Locale.ROOT).format(new Date(e.modifiedMs));
	}

	// --- Reading the card -------------------------------------------------------------------------

	/** The free space and the card's root. What failed, or null. */
	String open() {
		busy = true;
		try {
			SdResult space = sd("the SD free space", SdResult.FREE_SPACE, Device.SD_FREE_SPACE_MS, LogAndStreamSession::sdFreeSpace);
			if (space == null || !space.complete) {
				return why(space, "the SD free space");
			}
			free = space.figures;
			synchronized (mFolders) {
				mFolders.clear();
			}
			at = "/";
			selected.clear();
			return list("/");
		} finally {
			busy = false;
		}
	}

	/** Shows a folder, listing it the first time. What failed, or null. */
	String openFolder(String path) {
		synchronized (mFolders) {
			if (mFolders.containsKey(path)) {
				at = path;
				selected.clear();
				return null;
			}
		}
		busy = true;
		try {
			String problem = list(path);
			if (problem != null) {
				return problem;
			}
			at = path;
			selected.clear();
			return null;
		} finally {
			busy = false;
		}
	}

	/** Every entry of a folder, 16 at a time, asking again from the next while more follow. What failed, or null. */
	private String list(String path) {
		Refusal refused = listing(path);
		return refused == null ? null : refused.why;
	}

	/** A listing the card or the session did not finish: the card's result (null if none came), and why. */
	private static final class Refusal {
		final SdResult result;
		final String why;

		Refusal(SdResult result, String why) {
			this.result = result;
			this.why = why;
		}

		/** The card found no such folder: FR_NO_FILE or FR_NO_PATH. */
		boolean notFound() {
			return result != null && result.status != null && (result.status == FR_NO_FILE || result.status == FR_NO_PATH);
		}
	}

	/** {@link #list}, its refusal whole; null if listed. */
	private Refusal listing(String path) {
		List<SdEntry> entries = new ArrayList<SdEntry>();
		while (true) {
			int start = entries.size();
			SdResult r = sd("the SD listing of " + path, SdResult.LIST_DIRECTORY, Device.STEP_MS,
					s -> s.sdListDirectory(path, start));
			if (r == null || !r.complete) {
				return new Refusal(r, why(r, "the SD listing of " + path));
			}
			entries.addAll(r.entries);
			if (r.figures.length < 2 || r.figures[1] != 1 || r.entries.isEmpty()) {
				break;
			}
		}
		synchronized (mFolders) {
			mFolders.put(path, entries);
		}
		return null;
	}

	// --- Downloading -----------------------------------------------------------------------------

	/** The files ticked, folders walked (listing what has not been listed), downloaded into {@code folder}. What failed, or null. */
	String download(File folder) {
		List<SdFile> files = new ArrayList<SdFile>();
		busy = true;
		try {
			String here = at;
			for (SdEntry e : entries()) {
				String path = child(here, e.name);
				if (!selected.contains(path) || e.nameTruncated) {
					continue;
				}
				if (e.directory) {
					String p = walk(path, files);
					if (p != null) {
						return p;
					}
				} else {
					files.add(new SdFile(path, e.size));
				}
			}
		} finally {
			busy = false;
		}
		if (files.isEmpty()) {
			return "nothing ticked to download";
		}
		// The files written beside them: their sessions' folders listed first, then, as the card lays
		// them out, each after its data file; in Consensys' layout they stay, and are counted.
		Map<String, List<SdEntry>> companions;
		busy = true;
		try {
			companions = listCompanions(files);
		} finally {
			busy = false;
		}
		Plan plan = plan(files, consensys, path -> mDevice.query(proto -> proto.sdDataPathForCompanion(path)) != null,
				path -> companionsOf(path, companions));
		List<SdFile> taken = plan.files;
		int left = plan.left;
		if (taken.isEmpty()) {
			return "in Consensys' layout, the files written beside a data file stay on the card";
		}
		long total = 0;
		for (SdFile f : taken) {
			total += f.size;
		}
		Run r = new Run(mDevice.figures().macAddress, folder, importStamp(System.currentTimeMillis()), consensys, taken);
		r.companionsLeft = left;
		run = r;
		mDevice.note(LogEntry.Level.INFO, "downloading " + taken.size() + " file(s), " + Text.bytes(total)
				+ (left > 0 ? "; " + left + " file(s) written beside them left on the card, which Consensys does not read" : ""));
		return resume();
	}

	/** The kinds of file written beside a data file that the device has, in the library's order: where it said yes when asked. */
	private List<SdCompanionKind> kindsHad() {
		DeviceFigures f = mDevice.figures();
		List<SdCompanionKind> kinds = new ArrayList<SdCompanionKind>();
		for (SdCompanionKind kind : SdCompanionKind.all()) {
			if (kind.name.equals("events") ? Boolean.TRUE.equals(f.eventChannel)
					: kind.name.equals("audio") && Boolean.TRUE.equals(f.audio)) {
				kinds.add(kind);
			}
		}
		return kinds;
	}


	/** What a download takes, and how many files written beside its data files stay on the card. */
	static final class Plan {
		final List<SdFile> files = new ArrayList<SdFile>();
		int left;
	}

	/**
	 * What a download takes of the files ticked (bindings/CAPTURE.md): each data file followed by its
	 * companions ({@code companionsOf} its path), or, in Consensys' layout, the data files alone with
	 * the companions counted as left. A companion ticked itself ({@code companion} says so of its
	 * path) goes as one: at its path, read by its kind's reader; in Consensys' layout it stays on the
	 * card. No file is taken twice.
	 */
	static Plan plan(List<SdFile> files, boolean consensys, java.util.function.Predicate<String> companion,
			java.util.function.Function<String, List<SdFile>> companionsOf) {
		Plan plan = new Plan();
		Set<String> seen = new java.util.HashSet<String>();
		for (SdFile f : files) {
			if (companion.test(f.path)) {
				if (!consensys && seen.add(f.path)) {
					plan.files.add(new SdFile(f.path, f.size, OpenedFile.kindOf(f.path)));
				}
				continue;
			}
			if (seen.add(f.path)) {
				plan.files.add(f);
			}
			for (SdFile c : companionsOf.apply(f.path)) {
				if (consensys) {
					plan.left++;
				} else if (seen.add(c.path)) {
					plan.files.add(c);
				}
			}
		}
		return plan;
	}

	/** A data path's companion of a kind, from the library: the file (an extension's index, or none) or the folder. */
	private String companionPath(String dataPath, int kind, int extension) {
		return mDevice.query(proto -> proto.sdCompanionPath(dataPath, kind, extension));
	}

	/**
	 * Lists, before anything is downloaded, the folder of each session a file under data/ is taken
	 * from, under each kind's root the device has: the sessions in the order their first files come,
	 * and for each the kinds in the library's order. Listed as a folder is, and kept. A listing
	 * refused as not found means that session has none of that kind; any other refusal is shown, and
	 * that session has none of that kind in this download. Each listing by its folder's path.
	 */
	private Map<String, List<SdEntry>> listCompanions(List<SdFile> files) {
		Map<String, List<SdEntry>> listed = new HashMap<String, List<SdEntry>>();
		List<SdCompanionKind> kinds = kindsHad();
		if (kinds.isEmpty()) {
			return listed;
		}
		Set<String> sessions = new LinkedHashSet<String>();
		for (SdFile f : files) {
			if (f.path.startsWith("data/")) {
				sessions.add(parent(f.path));
			}
		}
		for (String session : sessions) {
			for (SdCompanionKind kind : kinds) {
				String dir = companionPath(session, kind.index, SdCompanionKind.NO_EXTENSION);
				if (dir == null || listed.containsKey(dir)) {
					continue;
				}
				boolean known;
				synchronized (mFolders) {
					known = mFolders.containsKey(dir);
				}
				Refusal refused = known ? null : listing(dir);
				if (refused == null) {
					synchronized (mFolders) {
						listed.put(dir, new ArrayList<SdEntry>(mFolders.get(dir)));
					}
				} else if (!refused.notFound()) {
					mDevice.note(LogEntry.Level.WARNING, refused.why + ": none of " + dir + " in this download");
				}
			}
		}
		return listed;
	}

	/**
	 * The files written beside a data file that its session's listings have, in the library's order of
	 * kinds and extensions: the event file; the WAV, then the fingerprint file.
	 */
	private List<SdFile> companionsOf(String dataPath, Map<String, List<SdEntry>> listed) {
		List<SdFile> out = new ArrayList<SdFile>();
		if (!dataPath.startsWith("data/")) {
			return out;
		}
		for (SdCompanionKind kind : kindsHad()) {
			int extensions = Math.max(1, kind.extensions.size());
			for (int e = 0; e < extensions; e++) {
				String path = companionPath(dataPath, kind.index, kind.extensions.isEmpty() ? SdCompanionKind.NO_EXTENSION : e);
				List<SdEntry> entries = path == null ? null : listed.get(parent(path));
				if (entries == null) {
					continue;
				}
				for (SdEntry entry : entries) {
					if (!entry.directory && !entry.nameTruncated && child(parent(path), entry.name).equals(path)) {
						out.add(new SdFile(path, entry.size, OpenedFile.kindOf(path)));
					}
				}
			}
		}
		return out;
	}

	private String walk(String dir, List<SdFile> files) {
		boolean listed;
		synchronized (mFolders) {
			listed = mFolders.containsKey(dir);
		}
		if (!listed) {
			String p = list(dir);
			if (p != null) {
				return p;
			}
		}
		List<SdEntry> entries;
		synchronized (mFolders) {
			entries = new ArrayList<SdEntry>(mFolders.get(dir));
		}
		for (SdEntry e : entries) {
			if (e.nameTruncated) {
				continue;
			}
			String path = child(dir, e.name);
			if (e.directory) {
				String p = walk(path, files);
				if (p != null) {
					return p;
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
		busy = true;
		long total = 0;
		for (SdFile f : r.files) {
			total += f.size;
		}
		Progress p = new Progress(r.files.size(), total);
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
				// The library's backup path is empty for a card path that would leave the folder: it
				// is asked in both layouts, as the library's word on the path. Then the file itself
				// must lie inside the folder. Both before anything is made on disk.
				String accepted = backupPath(f.path, r.stamp);
				if (accepted == null) {
					return "not connected";
				}
				File file = accepted.isEmpty() ? null : inside(r.folder, r.consensys ? accepted : f.path);
				if (file == null) {
					return "SD card: " + f.path + ": not downloaded: it would be written outside " + r.folder;
				}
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
					String problem = downloadFile(f, file, offset, start, p);
					if (problem != null) {
						return problem;
					}
				} else {
					mDevice.note(LogEntry.Level.INFO, f.path + ": already whole in the folder");
				}
				r.done.add(f.path);
				String why = f.companion == null ? unverified(file, f.size) : unverified(file, f.size, f.companion);
				if (why != null) {
					mDevice.note(LogEntry.Level.WARNING, f.path + ": not verified, so not to be deleted (" + why + ")");
				} else {
					r.verified.add(f.path);
					mDevice.note(LogEntry.Level.INFO, f.path + ": verified, " + Text.bytes(f.size));
				}
				p.done = start + f.size;
			}
			mDevice.note(LogEntry.Level.INFO, "downloaded " + r.done.size() + " file(s), " + r.verified.size() + " verified, into "
					+ (r.consensys ? new File(r.folder, r.stamp) : r.folder));
			return null;
		} finally {
			progress = null;
			busy = false;
		}
	}

	/** Where a file goes in Consensys' layout, from the library; null without a session. */
	private String backupPath(String cardPath, String stamp) {
		return mDevice.query(proto -> proto.sdBackupPath(cardPath, stamp));
	}

	/** One file from {@code offset}, each verified run of bytes written as it comes. What failed, or null. */
	private String downloadFile(SdFile f, File file, long offset, long start, Progress p) {
		final IOException[] failed = { null };
		try (RandomAccessFile out = new RandomAccessFile(file, "rw")) {
			out.setLength(offset);
			Consumer<Event> data = e -> {
				if (e.type != Event.Type.SD_DATA) {
					return;
				}
				try {
					out.seek(e.sdOffset);
					out.write(e.packet);
				} catch (IOException x) {
					failed[0] = x;
				}
				p.done = start + e.sdOffset + e.packet.length;
			};
			mDevice.tap(data);
			SdResult result;
			try {
				result = sd("the SD download of " + f.path, SdResult.DOWNLOAD, Long.MAX_VALUE / 4,
						s -> s.sdDownload(f.path, offset));
			} finally {
				mDevice.tap(null);
			}
			// The download's result comes before the protocol is READY again.
			mDevice.waitFor(5, x -> x.ready() || !x.connected());
			if (result == null || !result.complete) {
				return why(result, "the SD download of " + f.path);
			}
			if (failed[0] != null) {
				return file.getName() + ": a write to the file failed: " + failed[0].getMessage();
			}
			return null;
		} catch (IOException e) {
			return file.getName() + ": " + e.getMessage();
		}
	}

	/** Stops the download under way. */
	void abort() {
		mDevice.note(LogEntry.Level.INFO, "aborting the download");
		LogAndStreamSession s = mDevice.session();
		if (s != null) {
			s.sdAbort();
		}
	}

	/**
	 * A file downloaded whole and read by the library as a logged file: its header parses, its records
	 * decode. Why not, or null if it is.
	 */
	static String unverified(File file, long size) {
		byte[] data;
		try {
			data = CsvFiles.readAll(file);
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

	/**
	 * A file written beside a data file, downloaded whole and read by the library's reader for its
	 * kind (the WAV by its header, with its length) as a data file is by SdDataFile: its size the size
	 * the card listed, and read without a refusal. Why not, or null if it is.
	 */
	static String unverified(File file, long size, OpenedFile.Kind kind) {
		byte[] data;
		try {
			data = CsvFiles.readAll(file);
		} catch (IOException e) {
			return "it cannot be read back";
		}
		if (data.length != size) {
			return data.length + " bytes where the card has " + size;
		}
		return OpenedFile.read(file.getName(), data, kind).refusal;
	}

	// --- Deleting --------------------------------------------------------------------------------

	/**
	 * Deletes the verified files from the card, in the order they were downloaded, then the folders
	 * they leave empty, deepest first, inside data/ and, where the device has them, events/ and audio/
	 * (the firmware deletes nothing else); at one depth, in the order their files were downloaded,
	 * which puts a folder under data/ before its companions'. A folder not listed here is left alone,
	 * and the card refuses one that is not empty. What failed, or null.
	 */
	String deleteVerified() {
		Run r = run;
		if (r == null || r.verified.isEmpty()) {
			return "nothing verified to delete";
		}
		busy = true;
		try {
			String problem = null;
			List<String> roots = new ArrayList<String>();
			roots.add("data/");
			for (SdCompanionKind kind : kindsHad()) {
				roots.add(kind.name + "/");
			}
			List<String> emptied = new ArrayList<String>();
			for (String path : new ArrayList<String>(r.verified)) {
				SdResult result = sd("the SD delete of " + path, SdResult.DELETE, Device.STEP_MS, s -> s.sdDelete(path));
				if (result == null || !result.complete) {
					if (problem == null) {
						problem = why(result, "the SD delete of " + path);
					}
					continue;
				}
				r.verified.remove(path);
				String dir = parent(path);
				removeListed(dir, path);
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
				boolean empty;
				synchronized (mFolders) {
					List<SdEntry> left = mFolders.get(dir);
					empty = left != null && left.isEmpty();
				}
				if (!under(dir, roots) || !empty) {
					continue;
				}
				final String folder = dir;
				SdResult result = sd("the SD delete of " + dir, SdResult.DELETE, Device.STEP_MS, s -> s.sdDelete(folder));
				if (result == null || !result.complete) {
					if (problem == null) {
						problem = why(result, "the SD delete of " + dir);
					}
					continue;
				}
				synchronized (mFolders) {
					mFolders.remove(dir);
				}
				String parent = parent(dir);
				removeListed(parent, dir);
				if (!emptied.contains(parent)) {
					emptied.add(parent);
				}
			}
			synchronized (mFolders) {
				while (!at.equals("/") && !mFolders.containsKey(at)) {
					at = parent(at);
				}
			}
			selected.clear();
			return problem;
		} finally {
			busy = false;
		}
	}

	private static boolean under(String path, List<String> roots) {
		for (String root : roots) {
			if (path.startsWith(root)) {
				return true;
			}
		}
		return false;
	}

	private void removeListed(String dir, String path) {
		synchronized (mFolders) {
			List<SdEntry> listed = mFolders.get(dir);
			if (listed == null) {
				return;
			}
			for (Iterator<SdEntry> i = listed.iterator(); i.hasNext();) {
				if (child(dir, i.next().name).equals(path)) {
					i.remove();
				}
			}
		}
	}

	/** An SD call: its result, or null if the session could not finish it. */
	private SdResult sd(String what, int command, long timeoutMs, Consumer<LogAndStreamSession> call) {
		Event e = mDevice.await(what, x -> x.type == Event.Type.SD_RESULT && SdResult.of(x).command == command, timeoutMs, call);
		return e == null ? null : SdResult.of(e);
	}

	/** Why an SD call did not complete: its result's message, or why the session could not finish it. */
	private String why(SdResult result, String what) {
		if (result != null) {
			return result.message;
		}
		String error = mDevice.figures().lastError;
		return "SD card: " + (error == null ? what + " did not finish" : error);
	}
}
