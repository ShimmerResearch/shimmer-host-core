package com.shimmerresearch.hostcore.capture;

import java.awt.BorderLayout;
import java.awt.Dimension;
import java.awt.FlowLayout;
import java.awt.event.WindowAdapter;
import java.awt.event.WindowEvent;
import java.io.File;
import java.io.IOException;
import java.text.SimpleDateFormat;
import java.util.Arrays;
import java.util.Collections;
import java.util.Date;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.prefs.Preferences;

import javax.swing.BorderFactory;
import javax.swing.JButton;
import javax.swing.JCheckBox;
import javax.swing.JComboBox;
import javax.swing.JFrame;
import javax.swing.JLabel;
import javax.swing.JPanel;
import javax.swing.JScrollPane;
import javax.swing.JSplitPane;
import javax.swing.JTabbedPane;
import javax.swing.JTable;
import javax.swing.JTextArea;
import javax.swing.JToggleButton;
import javax.swing.SwingUtilities;
import javax.swing.Timer;
import javax.swing.UIManager;
import javax.swing.table.DefaultTableModel;

import com.shimmerresearch.hostcore.Channel;
import com.shimmerresearch.hostcore.RecordedDevice;
import com.shimmerresearch.hostcore.logandstream.LogAndStreamProtocol;
import com.shimmerresearch.hostcore.serial.SerialLink;

/**
 * Java Shimmer Capture: the Capture app of bindings/CAPTURE.md on the Java binding, in Swing. One
 * device at a time, over a serial port (a paired Shimmer's Bluetooth Classic port, or a USB one that
 * speaks the dock protocol) or the recorded sensor: its figures, its stream plotted and recorded, and
 * its commands and views in tabs.
 * <p>
 * The window only shows and asks: the device's work is {@link Device}'s, and every command, which
 * waits for the device's answer, runs off the Swing thread, one at a time.
 */
public final class ShimmerCapture extends JFrame {

	private static final long serialVersionUID = 1L;
	private static final String[] WINDOWS = { "5 s", "10 s", "30 s" };
	private static final long[] WINDOW_MS = { 5_000, 10_000, 30_000 };

	/** A device the list offers: the recorded sensor (over Bluetooth or USB), or a serial port. */
	private static final class Choice {
		final String label;
		final String port;
		final boolean usb;

		Choice(String label, String port, boolean usb) {
			this.label = label;
			this.port = port;
			this.usb = usb;
		}

		@Override
		public String toString() {
			return label;
		}
	}

	private final File traces;
	private final File folder;
	private final JComboBox<Choice> devices = new JComboBox<Choice>();
	private final JButton connect = new JButton("Connect");
	private final JButton disconnect = new JButton("Disconnect");
	private final JButton start = new JButton("Start");
	private final JButton stop = new JButton("Stop");
	private final JToggleButton record = new JToggleButton("Record to CSV");
	private final DefaultTableModel figures = new DefaultTableModel(new Object[] { "Figure", "Value" }, 0) {
		private static final long serialVersionUID = 1L;

		@Override
		public boolean isCellEditable(int row, int column) {
			return false;
		}
	};
	private final PlotView plot = new PlotView();
	private final DeviceTab deviceTab;
	private final ConfigureTab configureTab;
	private final CalibrationTab calibrationTab;
	private final NamesTab namesTab;
	private final MarkersTab markersTab;
	private final SdCardTab sdCardTab;
	private final JTextArea log = new JTextArea(7, 80);
	private volatile Device device;
	/** The recorded sensor, over Bluetooth and on USB: one device each, kept across connections. Made at the first. */
	private RecordedDevice recorded;
	private RecordedDevice recordedUsb;
	/** The setting of bindings/CAPTURE.md, "Reconnecting automatically": on unless turned off, and remembered. */
	private final JCheckBox autoReconnect = new JCheckBox(AutoReconnect.SETTING);
	/** The reconnect's banner: what is happening, and Cancel. Hidden but while one runs, or after one gave up. */
	private final JPanel reconnectBanner = new JPanel(new FlowLayout(FlowLayout.LEFT));
	private final JLabel reconnectText = new JLabel(" ");
	private final JButton reconnectCancel = new JButton("Cancel");
	/** The reconnect under way; null for none. */
	private volatile AutoReconnect reconnect;
	/** A reconnect was cancelled: nothing is reconnected until the next connect the user starts. */
	private volatile boolean reconnectCancelled;
	/** A link being opened, off the Swing thread. */
	private volatile boolean opening;
	/** A command running, off the Swing thread: the others wait. */
	private volatile boolean running;

	ShimmerCapture(File traces, File folder) {
		super("Java Shimmer Capture");
		this.traces = traces;
		this.folder = folder;
		setDefaultCloseOperation(JFrame.DO_NOTHING_ON_CLOSE);
		addWindowListener(new WindowAdapter() {
			@Override
			public void windowClosing(WindowEvent e) {
				quit();
			}
		});

		JButton refresh = new JButton("Refresh");
		refresh.addActionListener(e -> listDevices());
		connect.addActionListener(e -> connect());
		disconnect.addActionListener(e -> {
			// While a reconnect runs, this is its Cancel.
			if (reconnect != null) {
				cancelReconnect();
				return;
			}
			offSwing(() -> {
				Device d = device;
				if (d != null) {
					d.disconnect();
				}
				later(this::refresh);
			});
		});
		Preferences remembered = Preferences.userNodeForPackage(ShimmerCapture.class);
		autoReconnect.setSelected(AutoReconnect.settingOn(remembered.get(AutoReconnect.SETTING_KEY, null)));
		autoReconnect.setToolTipText("A Bluetooth link that drops is connected again, and what was running put back; not a cable");
		autoReconnect.addActionListener(
				e -> remembered.put(AutoReconnect.SETTING_KEY, AutoReconnect.remembered(autoReconnect.isSelected())));
		reconnectCancel.addActionListener(e -> cancelReconnect());
		reconnectBanner.add(reconnectText);
		reconnectBanner.add(reconnectCancel);
		reconnectBanner.setVisible(false);
		JPanel commandRow = new JPanel(new FlowLayout(FlowLayout.LEFT));
		commandRow.add(new JLabel("Device"));
		commandRow.add(devices);
		commandRow.add(refresh);
		commandRow.add(connect);
		commandRow.add(disconnect);
		commandRow.add(autoReconnect);
		JPanel commands = new JPanel(new BorderLayout());
		commands.add(commandRow, BorderLayout.NORTH);
		commands.add(reconnectBanner, BorderLayout.SOUTH);

		start.addActionListener(e -> run(Device::start));
		stop.addActionListener(e -> run(Device::stop));
		record.addActionListener(e -> record(record.isSelected()));
		record.setToolTipText("Records the stream to " + folder);
		JComboBox<String> window = new JComboBox<String>(WINDOWS);
		window.setSelectedIndex(1);
		window.addActionListener(e -> plot.setWindowMs(WINDOW_MS[window.getSelectedIndex()]));
		JComboBox<String> values = new JComboBox<String>(new String[] { "Calibrated", "Raw" });
		values.addActionListener(e -> plot.setFormat(
				values.getSelectedIndex() == 0 ? Channel.Format.CALIBRATED : Channel.Format.RAW));
		JButton clear = new JButton("Clear");
		clear.addActionListener(e -> {
			Device d = device;
			if (d != null) {
				d.plot.clear();
			}
		});
		JPanel streamControls = new JPanel(new FlowLayout(FlowLayout.LEFT));
		streamControls.add(start);
		streamControls.add(stop);
		streamControls.add(record);
		streamControls.add(new JLabel("   Window"));
		streamControls.add(window);
		streamControls.add(new JLabel("Values"));
		streamControls.add(values);
		streamControls.add(clear);
		JPanel streamTab = new JPanel(new BorderLayout());
		streamTab.add(streamControls, BorderLayout.NORTH);
		streamTab.add(plot, BorderLayout.CENTER);

		deviceTab = new DeviceTab(this);
		configureTab = new ConfigureTab(this);
		calibrationTab = new CalibrationTab(this);
		namesTab = new NamesTab(this);
		markersTab = new MarkersTab(this);
		sdCardTab = new SdCardTab(this);
		JTabbedPane tabs = new JTabbedPane();
		tabs.addTab("Stream", streamTab);
		tabs.addTab("Device", deviceTab);
		tabs.addTab("Configure", configureTab);
		tabs.addTab("Calibration", calibrationTab);
		tabs.addTab("Names", namesTab);
		tabs.addTab("Markers and audio", markersTab);
		tabs.addTab("SD card", sdCardTab);

		JTable table = new JTable(figures);
		table.getColumnModel().getColumn(0).setPreferredWidth(120);
		table.getColumnModel().getColumn(1).setPreferredWidth(300);
		JScrollPane tablePane = new JScrollPane(table);
		tablePane.setPreferredSize(new Dimension(420, 400));
		JSplitPane middle = new JSplitPane(JSplitPane.HORIZONTAL_SPLIT, tablePane, tabs);
		middle.setResizeWeight(0);

		log.setEditable(false);
		JScrollPane logPane = new JScrollPane(log);
		logPane.setBorder(BorderFactory.createTitledBorder("Log"));

		getContentPane().add(commands, BorderLayout.NORTH);
		getContentPane().add(middle, BorderLayout.CENTER);
		getContentPane().add(logPane, BorderLayout.SOUTH);
		setSize(1300, 860);
		setLocationByPlatform(true);

		listDevices();
		refresh();
		new Timer(1000, e -> {
			Device d = device;
			if (d != null) {
				d.endWindow();
			}
			refresh();
		}).start();
		new Timer(100, e -> {
			plot.repaint();
			markersTab.list(device);
		}).start();
	}

	/** Where recordings, reports and downloads go. */
	File folder() {
		return folder;
	}

	Device device() {
		return device;
	}

	/**
	 * A command on the device, off the Swing thread; the others wait until it ends. False when it was
	 * not started: no device, or another command is running.
	 */
	boolean run(DeviceCommand command) {
		Device d = device;
		if (d == null || running) {
			return false;
		}
		running = true;
		refresh();
		offSwing(() -> {
			try {
				command.run(d);
			} finally {
				running = false;
				later(this::refresh);
			}
		});
		return true;
	}

	interface DeviceCommand {
		void run(Device d);
	}

	// --- On the Swing thread --------------------------------------------------------------------------

	/** The recorded sensor, over Bluetooth and on USB, then the serial ports the operating system lists; listing opens none. */
	private void listDevices() {
		Object chosen = devices.getSelectedItem();
		devices.removeAllItems();
		devices.addItem(new Choice("Recorded sensor, no hardware (" + RecordedSensor.NAME + ")", null, false));
		devices.addItem(new Choice("Recorded sensor on USB, no hardware (" + RecordedSensor.USB_NAME + ")", null, true));
		try {
			for (SerialLink.Port port : SerialLink.ports()) {
				devices.addItem(new Choice((port.usb ? "USB, " : "Classic, ") + port, port.name, port.usb));
			}
		} catch (RuntimeException | LinkageError e) {
			say("WARN the serial ports could not be listed: " + e);
		}
		for (int i = 0; chosen != null && i < devices.getItemCount(); i++) {
			if (devices.getItemAt(i).toString().equals(chosen.toString())) {
				devices.setSelectedIndex(i);
			}
		}
	}

	private void connect() {
		Choice chosen = (Choice) devices.getSelectedItem();
		Device current = device;
		if (chosen == null || opening || (current != null && current.figures().connected())) {
			return;
		}
		final Device d;
		try {
			d = make(chosen);
		} catch (IOException e) {
			say("ERROR the recorded sensor needs the conformance traces (" + traces + "): " + e.getMessage());
			return;
		}
		reconnectCancelled = false;
		showBanner(null);
		device = d;
		plot.show(d);
		opening = true;
		refresh();
		offSwing(() -> {
			try {
				if (d.connect()) {
					d.onDropped((reason, before) -> later(() -> dropped(d, chosen, reason, before)));
				}
			} catch (RuntimeException | LinkageError e) {
				say("ERROR " + d.name() + " did not connect: " + e.getMessage());
			} finally {
				opening = false;
				later(this::refresh);
			}
		});
	}

	/** A device on what was chosen: a new link to it, as each connect makes one. Not yet connected. */
	private synchronized Device make(Choice chosen) throws IOException {
		if (chosen.port != null) {
			return new Device(chosen.port, new SerialPortLink(chosen.port, chosen.usb), chosen.usb, this::say);
		}
		if (chosen.usb) {
			if (recordedUsb == null) {
				recordedUsb = RecordedSensor.device(traces, true);
			}
			return new Device(RecordedSensor.USB_NAME, new RecordedSensor(recordedUsb, "Recorded USB"), true, this::say);
		}
		if (recorded == null) {
			recorded = RecordedSensor.device(traces, false);
		}
		return new Device(RecordedSensor.NAME, new RecordedSensor(recorded, "Recorded"), false, this::say);
	}

	// --- Reconnecting automatically (bindings/CAPTURE.md) ---------------------------------------------
	//
	// The rules and the timing are AutoReconnect's, over the library's Reconnector. The window gives it a
	// try, which is the connect the button runs on the device or port it kept, shows its banner, and has
	// the device that came back put back what was running (Device.resume).

	/** The link of the device shown dropped: reconnected, unless it is a cable, cancelled, or the setting is off. */
	private void dropped(Device d, Choice chosen, String reason, AutoReconnect.Before before) {
		if (d != device || reconnect != null) {
			return;
		}
		String held = AutoReconnect.heldReason(autoReconnect.isSelected(), d.usb(), false, reconnectCancelled);
		if (held != null) {
			say("the sensor disconnected (" + reason + "); " + held);
			refresh();
			return;
		}
		String link = d.linkDescription();
		say(AutoReconnect.droppedLine(reason, link));
		final Map<Integer, Device> tries = new ConcurrentHashMap<Integer, Device>();
		reconnect = AutoReconnect.start(link, new AutoReconnect.Host() {
			@Override
			public void connect(int attempt) throws Exception {
				Device next = make(chosen);
				tries.put(attempt, next);
				later(() -> {
					// Shown while it connects, unless the reconnect ended meanwhile.
					if (reconnect != null) {
						device = next;
						plot.show(next);
						refresh();
					}
				});
				if (!next.connect()) {
					throw new Exception(next.figures().endReason);
				}
			}

			@Override
			public void release(int attempt, boolean late) {
				Device t = tries.get(attempt);
				if (t != null) {
					offSwing(t::disconnect);
				}
			}

			@Override
			public void banner(String text) {
				later(() -> {
					if (reconnect != null) {
						showBanner(text);
					}
				});
			}

			@Override
			public void log(String line) {
				say(line);
			}

			@Override
			public void finished(AutoReconnect.Result result) {
				later(() -> reconnected(result, tries.get(result.attempts), chosen, before));
			}
		});
		showBanner(AutoReconnect.bannerStart(link));
		refresh();
	}

	/** Cancel, for the whole reconnect: it ends for good, and the link a cancelled try makes after that is closed. */
	private void cancelReconnect() {
		AutoReconnect r = reconnect;
		if (r != null) {
			reconnectCancelled = true;
			r.cancel();
		}
	}

	/** The reconnect is over: connected, what was running is put back; given up, connecting is left to the user. */
	private void reconnected(AutoReconnect.Result result, Device back, Choice chosen, AutoReconnect.Before before) {
		reconnect = null;
		showBanner(null);
		switch (result.outcome) {
		case CONNECTED:
			device = back;
			plot.show(back);
			// The link that came back can be reconnected in its turn.
			back.onDropped((reason, was) -> later(() -> dropped(back, chosen, reason, was)));
			if (!run(d -> say(d.resume(before, folder)))) {
				say("WARN reconnected, but another command is running: what was running was not put back");
			}
			break;
		case GAVE_UP:
			say("ERROR " + AutoReconnect.GAVE_UP);
			showBanner(AutoReconnect.GAVE_UP);
			break;
		default:
			break;
		}
		refresh();
	}

	/** The banner's words, with Cancel while a reconnect runs; null hides it. */
	private void showBanner(String text) {
		reconnectText.setText(text == null ? " " : text);
		reconnectCancel.setVisible(reconnect != null);
		reconnectBanner.setVisible(text != null);
	}

	private void record(boolean on) {
		Device d = device;
		if (d == null) {
			return;
		}
		if (!on) {
			d.stopRecording();
			return;
		}
		try {
			d.startRecording(folder);
		} catch (IOException e) {
			say("ERROR cannot record: " + e.getMessage());
			record.setSelected(false);
		}
	}

	private void quit() {
		Device d = device;
		offSwing(() -> {
			if (d != null) {
				d.disconnect();
			}
			System.exit(0);
		});
	}

	/** The figures, the tabs, and which commands the device's state allows. */
	private void refresh() {
		Device d = device;
		Figures f = d == null ? null : d.figures();
		figures.setRowCount(0);
		if (f != null) {
			for (String[] row : f.rows()) {
				figures.addRow(row);
			}
		}
		boolean connected = f != null && f.connected();
		// For the whole reconnect the connect button is held, and Disconnect reads Cancel.
		boolean reconnecting = reconnect != null;
		connect.setEnabled(!connected && !opening && !reconnecting);
		devices.setEnabled(!connected && !opening && !reconnecting);
		disconnect.setEnabled(connected || reconnecting);
		disconnect.setText(reconnecting ? "Cancel" : "Disconnect");
		String noStream = d != null && d.usb() ? Device.NOT_OVER_USB.get("start") : null;
		start.setEnabled(f != null && f.ready() && !running && noStream == null);
		stop.setEnabled(f != null && f.streaming() && !running);
		record.setEnabled(f != null && (f.streaming() || f.recordingNow) && noStream == null);
		record.setSelected(f != null && f.recordingNow);
		start.setToolTipText(noStream);
		record.setToolTipText(noStream == null ? "Records the stream to " + folder : noStream);
		deviceTab.refresh(d, connected ? f : null, running);
		configureTab.refresh(d, connected ? f : null, running);
		calibrationTab.refresh(d, connected ? f : null, running);
		namesTab.refresh(d, connected ? f : null, running);
		markersTab.refresh(d, connected ? f : null, running);
		sdCardTab.refresh(d, connected ? f : null, running);
	}

	// --- Helpers ---------------------------------------------------------------------------------------

	private static void offSwing(Runnable task) {
		Thread t = new Thread(task, "ShimmerCapture-command");
		t.setDaemon(true);
		t.start();
	}

	private static void later(Runnable task) {
		SwingUtilities.invokeLater(task);
	}

	/** A line in the log, with the time and the device's name; from any thread. */
	private void say(String line) {
		Device d = device;
		String text = new SimpleDateFormat("HH:mm:ss.SSS", Locale.ROOT).format(new Date()) + "  "
				+ (d == null ? "-" : d.name()) + "  " + line + "\n";
		later(() -> {
			log.append(text);
			log.setCaretPosition(log.getDocument().getLength());
		});
	}

	/**
	 * The check of bindings/CAPTURE.md, with no window, on each device named: {@code recorded} (the
	 * recorded sensor), {@code recorded-usb} (the recorded sensor on USB), a serial port over
	 * Bluetooth Classic ({@code COM7}, {@code /dev/cu.Shimmer3R-2F31}), or a USB one ({@code usb:COM5}).
	 * On a real unit it leaves out what changes the unit. Its files go to {@code folder}; the number of
	 * steps that failed.
	 */
	static int check(String[] names, File traces, File folder) throws InterruptedException {
		CaptureCheck.Say say = System.out::println;
		Map<String, List<String>> problems = new LinkedHashMap<String, List<String>>();
		for (String name : names.length == 0 ? new String[] { "recorded", "recorded-usb" } : names) {
			say.line("--- " + name);
			Device.Log log = line -> say.line("  " + line);
			if (name.equals("recorded")) {
				// One device, as the app keeps it: connected again, it is the device the check changed.
				try (RecordedDevice recorded = RecordedSensor.device(traces, false)) {
					problems.put(name, CaptureCheck.bluetooth(
							() -> new Device(RecordedSensor.NAME, new RecordedSensor(recorded, "Recorded"), false, log), folder, 3,
							true, true, say));
				} catch (IOException e) {
					problems.put(name, Collections.singletonList("the recorded sensor needs the conformance traces: " + e.getMessage()));
				}
			} else if (name.equals("recorded-usb")) {
				try {
					problems.put(name, CaptureCheck.usb(
							new Device(RecordedSensor.USB_NAME, RecordedSensor.forUsb(traces), true, log), folder, true, say));
				} catch (IOException e) {
					problems.put(name, Collections.singletonList("the recorded sensor needs the conformance traces: " + e.getMessage()));
				}
			} else if (name.startsWith("usb:")) {
				String port = name.substring(4);
				problems.put(name, CaptureCheck.usb(new Device(port, new SerialPortLink(port, true), true, log), folder, false, say));
			} else {
				problems.put(name, CaptureCheck.bluetooth(() -> new Device(name, new SerialPortLink(name, false), false, log), folder,
						3, false, false, say));
			}
		}
		return CaptureCheck.report(problems, say);
	}

	/**
	 * Starts the app. The recorded sensor answers from the traces in the system property
	 * {@code shimmer.traces} (conformance/traces); recordings, reports and downloads go to
	 * {@code Shimmer Capture} in Documents.
	 */
	public static void main(String[] args) throws InterruptedException {
		File traces = new File(System.getProperty("shimmer.traces", "../../conformance/traces"));
		File folder = new File(new File(System.getProperty("user.home"), "Documents"), "Shimmer Capture");
		if (args.length > 0 && args[0].equals("--check")) {
			System.exit(check(Arrays.copyOfRange(args, 1, args.length), traces, new File(folder, "check")) == 0 ? 0 : 1);
		}
		try {
			System.out.println("shimmer-host-core " + LogAndStreamProtocol.libraryVersion());
		} catch (LinkageError e) {
			// The core is not built, or not where JNA looks: the binding's message says how to fix it.
			System.err.println(e.getMessage());
			System.exit(1);
		}
		SwingUtilities.invokeLater(() -> {
			try {
				UIManager.setLookAndFeel(UIManager.getSystemLookAndFeelClassName());
			} catch (Exception e) {
				// The default look and feel, then.
			}
			new ShimmerCapture(traces, folder).setVisible(true);
		});
	}
}
