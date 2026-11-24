package com.shimmerresearch.logandstream.capture;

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

import javax.swing.BorderFactory;
import javax.swing.JButton;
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

import com.shimmerresearch.logandstream.Channel;
import com.shimmerresearch.logandstream.LogAndStreamProtocol;
import com.shimmerresearch.logandstream.RecordedDevice;
import com.shimmerresearch.logandstream.serial.SerialLink;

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
		disconnect.addActionListener(e -> offSwing(() -> {
			Device d = device;
			if (d != null) {
				d.disconnect();
			}
			later(this::refresh);
		}));
		JPanel commands = new JPanel(new FlowLayout(FlowLayout.LEFT));
		commands.add(new JLabel("Device"));
		commands.add(devices);
		commands.add(refresh);
		commands.add(connect);
		commands.add(disconnect);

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
		if (chosen.port != null) {
			d = new Device(chosen.port, new SerialPortLink(chosen.port, chosen.usb), chosen.usb, this::say);
		} else {
			try {
				if (chosen.usb) {
					if (recordedUsb == null) {
						recordedUsb = RecordedSensor.device(traces, true);
					}
					d = new Device(RecordedSensor.USB_NAME, new RecordedSensor(recordedUsb, "Recorded USB"), true, this::say);
				} else {
					if (recorded == null) {
						recorded = RecordedSensor.device(traces, false);
					}
					d = new Device(RecordedSensor.NAME, new RecordedSensor(recorded, "Recorded"), false, this::say);
				}
			} catch (IOException e) {
				say("ERROR the recorded sensor needs the conformance traces (" + traces + "): " + e.getMessage());
				return;
			}
		}
		device = d;
		plot.show(d);
		opening = true;
		refresh();
		offSwing(() -> {
			try {
				d.connect();
			} catch (RuntimeException | LinkageError e) {
				say("ERROR " + d.name() + " did not connect: " + e.getMessage());
			} finally {
				opening = false;
				later(this::refresh);
			}
		});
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
		connect.setEnabled(!connected && !opening);
		devices.setEnabled(!connected && !opening);
		disconnect.setEnabled(connected);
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
			System.out.println("shimmer-logandstream " + LogAndStreamProtocol.libraryVersion());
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
