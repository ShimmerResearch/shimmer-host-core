package com.shimmerresearch.logandstream.capture;

import java.awt.BorderLayout;
import java.awt.Dimension;
import java.awt.FlowLayout;
import java.awt.event.WindowAdapter;
import java.awt.event.WindowEvent;
import java.io.File;
import java.io.IOException;
import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;

import javax.swing.BorderFactory;
import javax.swing.JButton;
import javax.swing.JComboBox;
import javax.swing.JFrame;
import javax.swing.JLabel;
import javax.swing.JPanel;
import javax.swing.JScrollPane;
import javax.swing.JSplitPane;
import javax.swing.JTable;
import javax.swing.JTextArea;
import javax.swing.JToggleButton;
import javax.swing.SwingUtilities;
import javax.swing.Timer;
import javax.swing.UIManager;
import javax.swing.table.DefaultTableModel;

import com.shimmerresearch.logandstream.Channel;
import com.shimmerresearch.logandstream.LogAndStreamProtocol;
import com.shimmerresearch.logandstream.LogAndStreamProtocol.State;
import com.shimmerresearch.logandstream.serial.SerialLink;

/**
 * Java Shimmer Capture: the Capture app of bindings/CAPTURE.md on the Java binding, in Swing. One
 * device at a time, over a serial port (a paired Shimmer's Bluetooth Classic port) or the recorded
 * sensor: connect, start, stop, record to CSV and disconnect, its figures, and its stream plotted.
 * <p>
 * The window only shows and asks: the device's work is {@link Device}'s, and anything that can
 * block (opening a link, a disconnect waiting for the stop's ACK) runs off the Swing thread.
 */
public final class ShimmerCapture extends JFrame {

	private static final long serialVersionUID = 1L;
	private static final String RECORDED = "Recorded sensor (" + RecordedSensor.NAME + ")";
	private static final String[] WINDOWS = { "5 s", "10 s", "30 s" };
	private static final long[] WINDOW_MS = { 5_000, 10_000, 30_000 };

	private final File traces;
	private final File recordings;
	private final JComboBox<Object> devices = new JComboBox<Object>();
	private final JButton connect = new JButton("Connect");
	private final JButton start = new JButton("Start");
	private final JButton stop = new JButton("Stop");
	private final JButton disconnect = new JButton("Disconnect");
	private final JToggleButton record = new JToggleButton("Record to CSV");
	private final DefaultTableModel figures = new DefaultTableModel(new Object[] { "Figure", "Value" }, 0) {
		private static final long serialVersionUID = 1L;

		@Override
		public boolean isCellEditable(int row, int column) {
			return false;
		}
	};
	private final PlotView plot = new PlotView();
	private final JTextArea log = new JTextArea(7, 80);
	private volatile Device device;
	/** A link being opened, off the Swing thread. */
	private volatile boolean opening;

	ShimmerCapture(File traces, File recordings) {
		super("Java Shimmer Capture");
		this.traces = traces;
		this.recordings = recordings;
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
		start.addActionListener(e -> withDevice(Device::start));
		stop.addActionListener(e -> withDevice(Device::stop));
		disconnect.addActionListener(e -> offSwing(() -> withDevice(Device::disconnect)));
		record.addActionListener(e -> record(record.isSelected()));
		record.setToolTipText("Records the stream to " + recordings);
		JPanel commands = new JPanel(new FlowLayout(FlowLayout.LEFT));
		commands.add(new JLabel("Device"));
		commands.add(devices);
		commands.add(refresh);
		commands.add(connect);
		commands.add(start);
		commands.add(stop);
		commands.add(record);
		commands.add(disconnect);

		JComboBox<String> window = new JComboBox<String>(WINDOWS);
		window.setSelectedIndex(1);
		window.addActionListener(e -> plot.setWindowMs(WINDOW_MS[window.getSelectedIndex()]));
		JComboBox<String> values = new JComboBox<String>(new String[] { "Calibrated", "Raw" });
		values.addActionListener(e -> plot.setFormat(
				values.getSelectedIndex() == 0 ? Channel.Format.CALIBRATED : Channel.Format.RAW));
		JButton clear = new JButton("Clear");
		clear.addActionListener(e -> withDevice(d -> d.plot.clear()));
		JPanel plotControls = new JPanel(new FlowLayout(FlowLayout.LEFT));
		plotControls.add(new JLabel("Window"));
		plotControls.add(window);
		plotControls.add(new JLabel("Values"));
		plotControls.add(values);
		plotControls.add(clear);
		JPanel plotPane = new JPanel(new BorderLayout());
		plotPane.add(plotControls, BorderLayout.NORTH);
		plotPane.add(plot, BorderLayout.CENTER);

		JTable table = new JTable(figures);
		table.getColumnModel().getColumn(0).setPreferredWidth(120);
		table.getColumnModel().getColumn(1).setPreferredWidth(260);
		JScrollPane tablePane = new JScrollPane(table);
		tablePane.setPreferredSize(new Dimension(380, 400));
		JSplitPane middle = new JSplitPane(JSplitPane.HORIZONTAL_SPLIT, tablePane, plotPane);
		middle.setResizeWeight(0);

		log.setEditable(false);
		JScrollPane logPane = new JScrollPane(log);
		logPane.setBorder(BorderFactory.createTitledBorder("Log"));

		getContentPane().add(commands, BorderLayout.NORTH);
		getContentPane().add(middle, BorderLayout.CENTER);
		getContentPane().add(logPane, BorderLayout.SOUTH);
		setSize(1200, 800);
		setLocationByPlatform(true);

		listDevices();
		refreshFigures();
		new Timer(1000, e -> refreshFigures()).start();
		new Timer(100, e -> plot.repaint()).start();
	}

	// --- Commands, on the Swing thread ----------------------------------------------------------

	/** The recorded sensor, then the serial ports the operating system lists; listing opens none. */
	private void listDevices() {
		Object chosen = devices.getSelectedItem();
		devices.removeAllItems();
		devices.addItem(RECORDED);
		try {
			for (SerialLink.Port port : SerialLink.ports()) {
				devices.addItem(port);
			}
		} catch (RuntimeException | LinkageError e) {
			say("the serial ports could not be listed: " + e);
		}
		if (chosen != null) {
			devices.setSelectedItem(chosen);
		}
	}

	private void connect() {
		Object chosen = devices.getSelectedItem();
		Device current = device;
		if (chosen == null || opening || (current != null && current.isConnected())) {
			return;
		}
		final Device d;
		if (chosen instanceof SerialLink.Port) {
			String port = ((SerialLink.Port) chosen).name;
			d = new Device(port, new SerialPortLink(port), this::say);
		} else {
			try {
				d = new Device(RecordedSensor.NAME, RecordedSensor.forCapture(traces), this::say);
			} catch (IOException e) {
				say("ERROR the recorded sensor needs the conformance traces (" + traces + "): " + e.getMessage());
				return;
			}
		}
		device = d;
		plot.show(d);
		connect.setEnabled(false);
		opening = true;
		offSwing(() -> {
			try {
				d.connect();
			} catch (IOException | RuntimeException | LinkageError e) {
				say("ERROR " + d.name() + " did not connect: " + e.getMessage());
			} finally {
				opening = false;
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
			d.startRecording(recordings);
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

	/** The figures, and which commands the device's state allows; once a second. */
	private void refreshFigures() {
		Device d = device;
		figures.setRowCount(0);
		if (d != null) {
			for (String[] row : d.figures()) {
				figures.addRow(row);
			}
		}
		boolean connected = d != null && d.isConnected();
		connect.setEnabled(!connected && !opening);
		devices.setEnabled(!connected && !opening);
		start.setEnabled(d != null && d.is(State.READY));
		stop.setEnabled(d != null && d.is(State.STREAMING));
		record.setEnabled(d != null && (d.is(State.STREAMING) || d.isRecording()));
		record.setSelected(d != null && d.isRecording());
		disconnect.setEnabled(connected);
	}

	// --- Helpers ---------------------------------------------------------------------------------

	private interface DeviceCommand {
		void run(Device d);
	}

	private void withDevice(DeviceCommand command) {
		Device d = device;
		if (d != null) {
			command.run(d);
		}
	}

	private static void offSwing(Runnable task) {
		Thread t = new Thread(task, "ShimmerCapture-command");
		t.setDaemon(true);
		t.start();
	}

	/** A line in the log, with the time and the device's name; from any thread. */
	private void say(String line) {
		Device d = device;
		String text = new SimpleDateFormat("HH:mm:ss.SSS", Locale.ROOT).format(new Date()) + "  "
				+ (d == null ? "" : d.name() + ": ") + line + "\n";
		SwingUtilities.invokeLater(() -> {
			log.append(text);
			log.setCaretPosition(log.getDocument().getLength());
		});
	}

	/**
	 * Starts the app. The recorded sensor answers from the traces in the system property
	 * {@code shimmer.traces} (conformance/traces); recordings go to {@code Shimmer Capture} in
	 * Documents.
	 */
	public static void main(String[] args) {
		File traces = new File(System.getProperty("shimmer.traces", "../../conformance/traces"));
		File recordings = new File(new File(System.getProperty("user.home"), "Documents"), "Shimmer Capture");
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
			new ShimmerCapture(traces, recordings).setVisible(true);
		});
	}
}
