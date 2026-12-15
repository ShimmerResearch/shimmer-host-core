package com.shimmerresearch.hostcore.logandstream;

/**
 * The device's four names (C ABI 15): the Bluetooth Classic, BLE and USB product names, each a
 * prefix the device completes with its MAC's last four hex digits, and the USB manufacturer, as it
 * is. See {@link LogAndStreamProtocol#writeNames}.
 */
public final class Names {

	/** The names as the C ABI numbers them (SHIMMER_NAME_). */
	public static final int BT_CLASSIC = 0;
	public static final int BLE = 1;
	public static final int USB_PRODUCT = 2;
	public static final int USB_MANUFACTURER = 3;

	public final String btClassic;
	public final String ble;
	public final String usbProduct;
	public final String usbManufacturer;

	public Names(String btClassic, String ble, String usbProduct, String usbManufacturer) {
		this.btClassic = btClassic;
		this.ble = ble;
		this.usbProduct = usbProduct;
		this.usbManufacturer = usbManufacturer;
	}

	/** One of them, by {@link #BT_CLASSIC} and the others. */
	public String get(int field) {
		switch (field) {
		case BT_CLASSIC:
			return btClassic;
		case BLE:
			return ble;
		case USB_PRODUCT:
			return usbProduct;
		case USB_MANUFACTURER:
			return usbManufacturer;
		default:
			throw new IllegalArgumentException("no name " + field);
		}
	}

	@Override
	public boolean equals(Object o) {
		if (!(o instanceof Names)) {
			return false;
		}
		Names n = (Names) o;
		return btClassic.equals(n.btClassic) && ble.equals(n.ble) && usbProduct.equals(n.usbProduct)
				&& usbManufacturer.equals(n.usbManufacturer);
	}

	@Override
	public int hashCode() {
		return btClassic.hashCode() ^ ble.hashCode() ^ usbProduct.hashCode() ^ usbManufacturer.hashCode();
	}

	@Override
	public String toString() {
		return btClassic + ", " + ble + ", " + usbProduct + ", " + usbManufacturer;
	}
}
