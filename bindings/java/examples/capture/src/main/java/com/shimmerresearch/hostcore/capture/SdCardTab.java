package com.shimmerresearch.hostcore.capture;

import java.awt.BorderLayout;
import java.awt.FlowLayout;
import java.awt.event.MouseAdapter;
import java.awt.event.MouseEvent;
import java.io.File;
import java.util.ArrayList;
import java.util.List;

import javax.swing.JButton;
import javax.swing.JCheckBox;
import javax.swing.JLabel;
import javax.swing.JOptionPane;
import javax.swing.JPanel;
import javax.swing.JScrollPane;
import javax.swing.JTable;
import javax.swing.SwingUtilities;
import javax.swing.table.AbstractTableModel;

import com.shimmerresearch.hostcore.logandstream.SdEntry;

/**
 * The SD card view of bindings/CAPTURE.md: a Shimmer3R's card over Bluetooth. Read the card (its free
 * space, then its root); a folder opens by a double click, listed the first time and kept, the path
 * shown with each part opening its folder; each entry with a tick box, its name, size and when it was
 * last written in this host's local time (one whose name the card cut cannot be ticked). Download
 * selected into the app's {@code SD card} folder, in Consensys' backup layout unless turned off, with
 * progress, Abort and Resume; each file verified; Delete verified from the card after a confirmation.
 * The files written beside a data file go with it where the layout is off; with it on, the view says
 * how many stayed on the card.
 */
final class SdCardTab extends JPanel {

	private static final long serialVersionUID = 1L;

	private final ShimmerCapture window;
	private final JButton read = new JButton("Read the card");
	private final JButton download = new JButton("Download selected");
	private final JButton abort = new JButton("Abort");
	private final JButton resume = new JButton("Resume");
	private final JButton delete = new JButton("Delete verified from the card");
	private final JCheckBox consensys = new JCheckBox("Consensys backup layout", true);
	private final JPanel path = new JPanel(new FlowLayout(FlowLayout.LEFT, 2, 0));
	private final JLabel free = new JLabel(" ");
	private final JLabel progress = new JLabel(" ");
	private final Entries entries = new Entries();
	private SdCard card;
	private String pathShown;
	private boolean working;

	/** The folder shown, as a table: ticked, name, size, last written. */
	private final class Entries extends AbstractTableModel {
		private static final long serialVersionUID = 1L;
		private List<SdEntry> rows = new ArrayList<SdEntry>();
		private String at = "/";

		void show(List<SdEntry> list, String folder) {
			rows = list;
			at = folder;
			fireTableDataChanged();
		}

		SdEntry at(int row) {
			return rows.get(row);
		}

		@Override
		public int getRowCount() {
			return rows.size();
		}

		@Override
		public int getColumnCount() {
			return 4;
		}

		@Override
		public String getColumnName(int column) {
			return new String[] { "", "Name", "Size", "Last written" }[column];
		}

		@Override
		public Class<?> getColumnClass(int column) {
			return column == 0 ? Boolean.class : String.class;
		}

		@Override
		public boolean isCellEditable(int row, int column) {
			return column == 0 && !rows.get(row).nameTruncated && !working;
		}

		@Override
		public Object getValueAt(int row, int column) {
			SdEntry e = rows.get(row);
			switch (column) {
			case 0:
				return card != null && card.selected.contains(SdCard.child(at, e.name));
			case 1:
				return e.directory ? e.name + "/" : e.name + (e.nameTruncated ? " (cut by the card: cannot be opened)" : "");
			case 2:
				return e.directory ? "" : Text.bytes(e.size);
			default:
				return e.modifiedMs > 0 ? Text.localTime(e.modifiedMs).substring(0, 19) : "";
			}
		}

		@Override
		public void setValueAt(Object value, int row, int column) {
			if (card == null) {
				return;
			}
			String p = SdCard.child(at, rows.get(row).name);
			if (Boolean.TRUE.equals(value)) {
				card.selected.add(p);
			} else {
				card.selected.remove(p);
			}
			fireTableCellUpdated(row, column);
		}
	}

	SdCardTab(ShimmerCapture window) {
		super(new BorderLayout());
		this.window = window;
		read.addActionListener(e -> work(c -> c.open()));
		download.addActionListener(e -> work(c -> c.download(new File(window.folder(), "SD card"))));
		abort.addActionListener(e -> {
			SdCard c = card;
			if (c != null) {
				c.abort();
			}
		});
		resume.addActionListener(e -> work(SdCard::resume));
		delete.addActionListener(e -> {
			SdCard c = card;
			if (c == null || c.run() == null) {
				return;
			}
			int n = c.run().verified.size();
			if (JOptionPane.showConfirmDialog(this, "Delete " + n + " verified file(s), and the folders they leave empty, "
					+ "from the card?", "Delete from the SD card", JOptionPane.OK_CANCEL_OPTION) == JOptionPane.OK_OPTION) {
				work(SdCard::deleteVerified);
			}
		});
		consensys.addActionListener(e -> {
			if (card != null) {
				card.consensys = consensys.isSelected();
			}
		});
		JTable table = new JTable(entries);
		table.getColumnModel().getColumn(0).setMaxWidth(30);
		table.getColumnModel().getColumn(1).setPreferredWidth(320);
		table.addMouseListener(new MouseAdapter() {
			@Override
			public void mouseClicked(MouseEvent e) {
				int row = table.rowAtPoint(e.getPoint());
				if (e.getClickCount() == 2 && row >= 0 && card != null) {
					SdEntry entry = entries.at(row);
					if (entry.directory && !entry.nameTruncated) {
						String to = SdCard.child(card.at(), entry.name);
						work(c -> c.openFolder(to));
					}
				}
			}
		});
		JPanel buttons = new JPanel(new FlowLayout(FlowLayout.LEFT));
		buttons.add(read);
		buttons.add(download);
		buttons.add(abort);
		buttons.add(resume);
		buttons.add(delete);
		buttons.add(consensys);
		JPanel top = new JPanel(new java.awt.GridLayout(4, 1));
		top.add(buttons);
		top.add(free);
		top.add(path);
		top.add(progress);
		add(top, BorderLayout.NORTH);
		add(new JScrollPane(table), BorderLayout.CENTER);
	}

	void refresh(Device d, Figures f, boolean commandRunning) {
		Device connected = f != null && f.connected() ? d : null;
		if (connected != null && card == null) {
			card = new SdCard(connected);
			card.consensys = consensys.isSelected();
		} else if (connected != null) {
			// A reconnection reads the card afresh, and keeps the download, to resume.
			card.attach(connected);
		}
		String why = d != null && d.usb() ? Device.NOT_OVER_USB.get("SD card") : null;
		boolean ready = connected != null && f.ready() && !commandRunning && !working && why == null;
		read.setEnabled(ready);
		download.setEnabled(ready && card != null && !card.selected.isEmpty());
		resume.setEnabled(ready && card != null && card.resumable());
		delete.setEnabled(ready && card != null && card.run() != null && !card.run().verified.isEmpty());
		abort.setEnabled(working && card != null && card.progress() != null);
		for (JButton b : new JButton[] { read, download, resume, delete }) {
			b.setToolTipText(why);
		}
		if (why != null) {
			free.setText("Over USB: " + why);
		}
		showCard();
	}

	/** The card as it stands: free space, the path, the folder's entries, the progress. */
	private void showCard() {
		SdCard c = card;
		if (c == null) {
			return;
		}
		double[] space = c.free();
		if (space != null) {
			free.setText(Text.bytes((long) space[0] * 1024) + " free of " + Text.bytes((long) space[1] * 1024));
		}
		String at = c.at();
		if (!at.equals(pathShown) || entries.getRowCount() != c.entries().size()) {
			pathShown = at;
			entries.show(c.entries(), at);
			path.removeAll();
			addPart("/", "/");
			if (!at.equals("/")) {
				String so = "";
				for (String part : at.split("/")) {
					so = so.isEmpty() ? part : so + "/" + part;
					addPart(part + "/", so);
				}
			}
			path.revalidate();
			path.repaint();
		}
		SdCard.Progress p = c.progress();
		if (p != null) {
			progress.setText((p.index + 1) + " of " + p.count + ": " + p.path + ", " + Text.bytes(p.done) + " of "
					+ Text.bytes(p.total) + ", " + Text.bytes((long) p.bytesPerSecond()) + "/s, "
					+ (Double.isNaN(p.secondsLeft()) ? "-" : Text.number(p.secondsLeft(), 0)) + " s left");
		} else if (c.run() != null) {
			SdCard.Run r = c.run();
			progress.setText("Last download: " + r.done.size() + " of " + r.files.size() + " file(s), " + r.verified.size()
					+ " verified and not yet deleted" + (r.consensys ? "; " + r.companionsLeft
							+ " file(s) written beside them (events/, audio/) left on the card, which Consensys does not read" : ""));
		}
	}

	private void addPart(String label, String folder) {
		JButton b = new JButton(label);
		b.setBorderPainted(false);
		b.setContentAreaFilled(false);
		b.addActionListener(e -> work(c -> c.openFolder(folder)));
		path.add(b);
	}

	private interface CardCall {
		String run(SdCard c);
	}

	/** A step on the card, off the Swing thread; what failed is said. */
	private void work(CardCall step) {
		SdCard c = card;
		if (c == null || working) {
			return;
		}
		// The tab is given back whatever the step does, and is not taken when the step was not started.
		working = window.run(d -> {
			try {
				String problem = step.run(c);
				if (problem != null) {
					d.note("WARN SD card: " + problem);
				}
			} finally {
				SwingUtilities.invokeLater(() -> {
					working = false;
					pathShown = null;
					showCard();
				});
			}
		});
	}
}
