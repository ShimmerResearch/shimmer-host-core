package com.shimmerresearch.hostcore.internal;

import java.io.File;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Map;

import com.sun.jna.Library;
import com.sun.jna.Native;
import com.sun.jna.Pointer;
import com.sun.jna.ptr.DoubleByReference;
import com.sun.jna.ptr.IntByReference;
import com.sun.jna.ptr.LongByReference;
import com.sun.jna.ptr.PointerByReference;

/**
 * The C ABI, as declared in include/shimmer_host_core.h, mapped one to one. uint32_t is int,
 * uint64_t and int64_t are long; a protocol, an SD data file's reader, a configuration under edit, a
 * Verisense's messages, a Verisense's operational configuration, its data stream, its files, a
 * data block of either, a module update, a dock, a base, an SD session's reader, a factory test report, a file's records, a recorded sensor, a reconnector, a clock-drift monitor and a NeuroLynQ Span are each an opaque Pointer. Strings from the core are read as UTF-8 from
 * the returned pointers; the strings passed in (link_lost's reason, a configuration's keys and text, an SD path, an SD session's file names, a factory test report, a Verisense's IDs, names and folders, a recorded sensor's traces, version and drop reason, a clock-drift CSV's metadata) are encoded as UTF-8 by JNA.
 * <p>
 * Public only so that each product family's package reaches it: it is not the binding's API, and it
 * changes with every C ABI version. Use the classes of {@code com.shimmerresearch.hostcore} and its
 * family packages instead.
 */
public interface NativeLibrary extends Library {

	String LIBRARY = "shimmer_host_core";

	int shimmer_host_core_abi_version();

	String shimmer_host_core_version();

	Pointer shimmer_host_core_logandstream_new();

	void shimmer_host_core_logandstream_free(Pointer protocol);

	int shimmer_host_core_logandstream_connect(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_receive(Pointer protocol, byte[] data, int len, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_tick(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_start_streaming(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_stop_streaming(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_start_data_rate_test(Pointer protocol, int durationMs, long monotonicMs,
			long wallMs);

	int shimmer_host_core_logandstream_set_sampling_rate(Pointer protocol, double rateHz, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_read_battery(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_read_status(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_link_lost(Pointer protocol, String reason, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_state(Pointer protocol);

	long shimmer_host_core_logandstream_next_deadline(Pointer protocol);

	double shimmer_host_core_logandstream_sampling_rate(Pointer protocol);

	int shimmer_host_core_logandstream_channel_count(Pointer protocol);

	Pointer shimmer_host_core_logandstream_channel_name(Pointer protocol, int i);

	Pointer shimmer_host_core_logandstream_channel_units(Pointer protocol, int i);

	int shimmer_host_core_logandstream_channel_format(Pointer protocol, int i);

	Pointer shimmer_host_core_logandstream_next_write(Pointer protocol, IntByReference len);

	int shimmer_host_core_logandstream_next_event(Pointer protocol);

	int shimmer_host_core_logandstream_event_state(Pointer protocol);

	Pointer shimmer_host_core_logandstream_event_text(Pointer protocol);

	Pointer shimmer_host_core_logandstream_event_values(Pointer protocol, IntByReference count);

	Pointer shimmer_host_core_logandstream_event_packet(Pointer protocol, IntByReference len);

	// Configuration bytes from the host (ABI 6)

	int shimmer_host_core_logandstream_write_configuration(Pointer protocol, byte[] data, int len, long monotonicMs,
			long wallMs);

	Pointer shimmer_host_core_logandstream_configuration(Pointer protocol, IntByReference len);

	int shimmer_host_core_logandstream_device(Pointer protocol, int item);

	// The bytes the firmware rewrites on a write (ABI 34)

	int shimmer_host_core_logandstream_config_rewritten_range_count(Pointer protocol);

	int shimmer_host_core_logandstream_config_rewritten_range_start(Pointer protocol, int i);

	int shimmer_host_core_logandstream_config_rewritten_range_length(Pointer protocol, int i);

	int shimmer_host_core_logandstream_config_rewritten_range_mask(Pointer protocol, int i);

	// What a host shows beside a configuration (ABI 34)

	Pointer shimmer_host_core_logandstream_config_sensor_unavailable(Pointer config, String key);

	int shimmer_host_core_logandstream_config_exg_mode_count(Pointer config);

	Pointer shimmer_host_core_logandstream_config_exg_mode_label(Pointer config, int i);

	Pointer shimmer_host_core_logandstream_config_exg_mode_sensor(Pointer config, int i);

	int shimmer_host_core_logandstream_config_exg_mode(Pointer config);

	int shimmer_host_core_logandstream_config_set_exg_mode(Pointer config, int i);

	int shimmer_host_core_logandstream_config_set_exg_registers(Pointer config, int chip, byte[] data, int len);

	// The unit's calibrations, given by the host (ABI 49)

	int shimmer_host_core_logandstream_config_apply_calibration_dump(Pointer config, byte[] data, int len);

	int shimmer_host_core_logandstream_config_set_calibration_for_range(Pointer config, int sensorId, int range,
			double[] offset, double[] sensitivity, double[] alignment, long calibTimeMs);

	Pointer shimmer_host_core_logandstream_config_calibration_dump(Pointer config, IntByReference len);

	int shimmer_host_core_logandstream_config_rate_row_count(Pointer config);

	int shimmer_host_core_logandstream_config_rate_row(Pointer config, int i, PointerByReference sensor,
			DoubleByReference hz, IntByReference covers);

	Pointer shimmer_host_core_logandstream_config_setting_gate(Pointer config, String key);

	// The ExG registers, a calibration and the device's clock (ABI 7)

	int shimmer_host_core_logandstream_write_exg_registers(Pointer protocol, byte[] data, int len, long monotonicMs,
			long wallMs);

	int shimmer_host_core_logandstream_write_calibration(Pointer protocol, int sensorId, int range, double[] offset,
			double[] sensitivity, double[] alignment, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_read_real_time_clock(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_set_real_time_clock(Pointer protocol, long monotonicMs, long wallMs);

	// The clock set to a given time, and the core's own clock set made optional (ABI 27)

	int shimmer_host_core_logandstream_set_real_time_clock_at(Pointer protocol, long atMs, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_set_auto_clock(Pointer protocol, int on);

	int shimmer_host_core_logandstream_auto_clock(Pointer protocol);

	/** ABI 38. */
	int shimmer_host_core_logandstream_set_keep_alive(Pointer protocol, int on);

	/** ABI 38. */
	int shimmer_host_core_logandstream_keep_alive(Pointer protocol);

	// The LSL stream's description, clock and outlet (ABI 51)

	Pointer shimmer_host_core_logandstream_stream_describe(Pointer protocol, String name, String streamType);

	void shimmer_host_core_stream_description_free(Pointer description);

	String shimmer_host_core_stream_description_name(Pointer description);

	String shimmer_host_core_stream_description_type(Pointer description);

	String shimmer_host_core_stream_description_source_id(Pointer description);

	double shimmer_host_core_stream_description_nominal_rate(Pointer description);

	int shimmer_host_core_stream_description_channel_count(Pointer description);

	int shimmer_host_core_stream_description_channel_index(Pointer description, int i);

	String shimmer_host_core_stream_description_channel_label(Pointer description, int i);

	String shimmer_host_core_stream_description_channel_unit(Pointer description, int i);

	String shimmer_host_core_stream_description_channel_type(Pointer description, int i);

	int shimmer_host_core_stream_description_acquisition_count(Pointer description);

	String shimmer_host_core_stream_description_acquisition_key(Pointer description, int i);

	String shimmer_host_core_stream_description_acquisition_value(Pointer description, int i);

	Pointer shimmer_host_core_stream_clock_new();

	Pointer shimmer_host_core_stream_clock_new_with_params(double windowS, double blockS, double minBaselineS,
			double fitSpanS, double maxDrift, double slew, double warmupS);

	void shimmer_host_core_stream_clock_free(Pointer clock);

	double shimmer_host_core_stream_clock_stamp(Pointer clock, double deviceS, double arrivalS);

	double shimmer_host_core_stream_clock_offset(Pointer clock);

	double shimmer_host_core_stream_clock_drift_ppm(Pointer clock);

	int shimmer_host_core_stream_clock_warmed_up(Pointer clock);

	void shimmer_host_core_stream_clock_reset(Pointer clock);

	// The user's LSL clock offset (ABI 51)
	int shimmer_host_core_stream_clock_set_latency(Pointer clock, double seconds);

	double shimmer_host_core_stream_clock_latency(Pointer clock);

	int shimmer_host_core_lsl_outlet_available();

	Pointer shimmer_host_core_lsl_outlet_open(Pointer description);

	void shimmer_host_core_lsl_outlet_free(Pointer outlet);

	int shimmer_host_core_lsl_outlet_push(Pointer outlet, double[] values, int count, double timestampS);

	int shimmer_host_core_lsl_outlet_has_consumers(Pointer outlet);

	double shimmer_host_core_lsl_local_clock();

	/** ABI 39. */
	int shimmer_host_core_logandstream_set_stream_keep_alive(Pointer protocol, int on);

	/** ABI 39. */
	int shimmer_host_core_logandstream_stream_keep_alive(Pointer protocol);

	/** ABI 40. */
	int shimmer_host_core_logandstream_set_first_stream_quiet(Pointer protocol, int on);

	/** ABI 40. */
	int shimmer_host_core_logandstream_first_stream_quiet(Pointer protocol);

	// Each streamed sample's time on the device's clock, and how the stream was placed (ABI 32)

	int shimmer_host_core_logandstream_set_sensor_clock_time(Pointer protocol, int on);

	int shimmer_host_core_logandstream_sensor_clock_time(Pointer protocol);

	Pointer shimmer_host_core_logandstream_timeline_values(Pointer protocol, IntByReference count);

	// SD logging (ABI 8)

	int shimmer_host_core_logandstream_start_logging(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_stop_logging(Pointer protocol, long monotonicMs, long wallMs);

	// Streaming and logging together (ABI 19)

	int shimmer_host_core_logandstream_start_streaming_and_logging(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_stop_streaming_and_logging(Pointer protocol, long monotonicMs, long wallMs);

	// The factory test (ABI 9)

	int shimmer_host_core_logandstream_start_factory_test(Pointer protocol, int suite, long monotonicMs, long wallMs);

	// The Bluetooth module's version, the red LED, the SD configuration file and the MAC (ABI 10)

	int shimmer_host_core_logandstream_read_bluetooth_module_version(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_toggle_led(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_update_sd_log_config(Pointer protocol, long monotonicMs, long wallMs);

	// The last small commands, and a Shimmer3 before LogAndStream v0.5.4 (ABI 21)

	int shimmer_host_core_logandstream_set_crc_mode(Pointer protocol, int mode, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_crc_mode(Pointer protocol);

	long shimmer_host_core_logandstream_crc_failures(Pointer protocol);

	// The checksum mode the handshake turns on (ABI 28)

	int shimmer_host_core_logandstream_set_handshake_crc_mode(Pointer protocol, int mode);

	int shimmer_host_core_logandstream_handshake_crc_mode(Pointer protocol);

	int shimmer_host_core_logandstream_update_calibration_dump(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_read_configuration(Pointer protocol, long monotonicMs, long wallMs);

	// The inquiry and the calibration dump read again (ABI 27)

	int shimmer_host_core_logandstream_inquire(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_read_calibration_dump(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_write_running_settings(Pointer protocol, double rateHz, byte[] sensors, int sensorsLen,
			int gsrRange, int internalExpPower, long monotonicMs, long wallMs);

	// The bytes the protocol last read, and the calibration dump's write (ABI 26)

	int shimmer_host_core_logandstream_write_calibration_dump(Pointer protocol, byte[] data, int len, long monotonicMs,
			long wallMs);

	Pointer shimmer_host_core_logandstream_calibration_dump(Pointer protocol, IntByReference len);

	Pointer shimmer_host_core_logandstream_inquiry_response(Pointer protocol, IntByReference len);

	Pointer shimmer_host_core_logandstream_inquiry_channel_ids(Pointer protocol, IntByReference len);

	Pointer shimmer_host_core_logandstream_status_bytes(Pointer protocol, IntByReference len);

	int shimmer_host_core_logandstream_status_pushed(Pointer protocol);

	// The SR number (ABI 24)

	int shimmer_host_core_logandstream_write_expansion_board(Pointer protocol, int boardId, int revision, int specialRevision,
			long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_dock_write_expansion_board(Pointer dock, int boardId, int revision,
			int specialRevision, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_sr_board_count(int hardware);

	int shimmer_host_core_logandstream_sr_board_id(int hardware, int i);

	Pointer shimmer_host_core_logandstream_sr_board_name(int hardware, int i);

	Pointer shimmer_host_core_logandstream_sr_board_label(int hardware, int i);

	int shimmer_host_core_logandstream_read_configuration_memory(Pointer protocol, int offset, int length, long monotonicMs,
			long wallMs);

	int shimmer_host_core_logandstream_write_configuration_memory(Pointer protocol, int offset, byte[] data, int len,
			long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_read_expansion_board_memory(Pointer protocol, int offset, int length,
			long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_write_expansion_board_memory(Pointer protocol, int offset, byte[] data, int len,
			long monotonicMs, long wallMs);

	Pointer shimmer_host_core_logandstream_memory_read(Pointer protocol, IntByReference len);

	Pointer shimmer_host_core_logandstream_memory_read_values(Pointer protocol, IntByReference count);

	int shimmer_host_core_logandstream_configure(Pointer protocol, byte[] data, int len, long monotonicMs, long wallMs);

	Pointer shimmer_host_core_logandstream_config_new_from_older_device(Pointer protocol);

	Pointer shimmer_host_core_logandstream_mac_address(Pointer protocol);

	// The SD card over Bluetooth (ABI 14)

	int shimmer_host_core_logandstream_sd_free_space(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_sd_list_directory(Pointer protocol, String path, int start, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_sd_file_info(Pointer protocol, String path, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_sd_delete(Pointer protocol, String path, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_sd_download(Pointer protocol, String path, long offset, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_sd_abort(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_sd_entry_count(Pointer protocol);

	Pointer shimmer_host_core_logandstream_sd_entry_name(Pointer protocol, int i);

	Pointer shimmer_host_core_logandstream_sd_entry_values(Pointer protocol, int i, IntByReference count);

	Pointer shimmer_host_core_logandstream_sd_backup_path(Pointer protocol, String cardPath, String importStamp);

	// The device's names (ABI 15)

	int shimmer_host_core_logandstream_read_names(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_write_names(Pointer protocol, String btClassic, String ble, String usbProduct,
			String usbManufacturer, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_restore_stock_names(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_set_reboot_on_disconnect(Pointer protocol, int arm, long monotonicMs, long wallMs);

	Pointer shimmer_host_core_logandstream_names(Pointer protocol, int field);

	int shimmer_host_core_logandstream_names_valid(Pointer protocol);

	int shimmer_host_core_logandstream_names_platform(Pointer protocol);

	int shimmer_host_core_logandstream_name_limit(Pointer protocol, int field);

	Pointer shimmer_host_core_logandstream_name_problem(Pointer protocol, int field, String text);

	Pointer shimmer_host_core_logandstream_name_preview(Pointer protocol, int field, String text);

	Pointer shimmer_host_core_logandstream_stock_name(Pointer protocol, int field);

	// The device's calibrations (ABI 13)

	int shimmer_host_core_logandstream_calibration_count(Pointer protocol);

	int shimmer_host_core_logandstream_calibration_sensor_id(Pointer protocol, int i);

	int shimmer_host_core_logandstream_calibration_range(Pointer protocol, int i);

	Pointer shimmer_host_core_logandstream_calibration_sensor_key(Pointer protocol, int i);

	Pointer shimmer_host_core_logandstream_calibration_range_label(Pointer protocol, int i);

	Pointer shimmer_host_core_logandstream_calibration_values(Pointer protocol, int i, IntByReference count);

	// What to tell a person about the device's calibrations (ABI 30)

	int shimmer_host_core_logandstream_calibration_warning_count(Pointer protocol);

	Pointer shimmer_host_core_logandstream_calibration_warning_key(Pointer protocol, int i);

	Pointer shimmer_host_core_logandstream_calibration_warning(Pointer protocol, int i);

	// Editing a configuration (ABI 7)

	Pointer shimmer_host_core_logandstream_config_new_from_device(Pointer protocol);

	Pointer shimmer_host_core_logandstream_config_new(int hardware, int firmwareMajor, int firmwareMinor, int firmwareInternal,
			int boardId, int boardRevision, int boardSpecial, byte[] data, int len);

	void shimmer_host_core_logandstream_config_free(Pointer config);

	Pointer shimmer_host_core_logandstream_config_bytes(Pointer config, IntByReference len);

	double shimmer_host_core_logandstream_config_sampling_rate(Pointer config);

	int shimmer_host_core_logandstream_config_set_sampling_rate(Pointer config, double rateHz);

	int shimmer_host_core_logandstream_config_setting_count(Pointer config);

	Pointer shimmer_host_core_logandstream_config_setting_key(Pointer config, int i);

	Pointer shimmer_host_core_logandstream_config_setting_label(Pointer config, int i);

	int shimmer_host_core_logandstream_config_setting_is_text(Pointer config, int i);

	Pointer shimmer_host_core_logandstream_config_setting_read_only(Pointer config, int i);

	int shimmer_host_core_logandstream_config_setting_option_count(Pointer config, int i);

	long shimmer_host_core_logandstream_config_setting_option_value(Pointer config, int i, int j);

	Pointer shimmer_host_core_logandstream_config_setting_option_label(Pointer config, int i, int j);

	int shimmer_host_core_logandstream_config_get(Pointer config, String key, LongByReference value);

	int shimmer_host_core_logandstream_config_set(Pointer config, String key, long value);

	Pointer shimmer_host_core_logandstream_config_get_text(Pointer config, String key);

	int shimmer_host_core_logandstream_config_set_text(Pointer config, String key, String text);

	int shimmer_host_core_logandstream_config_sensor_count(Pointer config);

	Pointer shimmer_host_core_logandstream_config_sensor_key(Pointer config, int i);

	int shimmer_host_core_logandstream_config_sensor_enabled(Pointer config, String key);

	int shimmer_host_core_logandstream_config_set_sensor_enabled(Pointer config, String key, int on);

	int shimmer_host_core_logandstream_config_note_count(Pointer config);

	Pointer shimmer_host_core_logandstream_config_note(Pointer config, int i);

	int shimmer_host_core_logandstream_config_problem_count(Pointer config);

	Pointer shimmer_host_core_logandstream_config_problem(Pointer config, int i);

	Pointer shimmer_host_core_logandstream_config_message(Pointer config);

	// A Verisense's messages (ABI 11)

	Pointer shimmer_host_core_verisense_new();

	void shimmer_host_core_verisense_free(Pointer messages);

	int shimmer_host_core_verisense_request(Pointer messages, int request, long timeMs, byte[] data, int len);

	Pointer shimmer_host_core_verisense_request_bytes(Pointer messages, IntByReference len);

	int shimmer_host_core_verisense_receive(Pointer messages, byte[] data, int len);

	int shimmer_host_core_verisense_reset(Pointer messages);

	int shimmer_host_core_verisense_next_received(Pointer messages);

	int shimmer_host_core_verisense_received_header(Pointer messages);

	Pointer shimmer_host_core_verisense_received_payload(Pointer messages, IntByReference len);

	int shimmer_host_core_verisense_received_dropped(Pointer messages);

	int shimmer_host_core_verisense_parse_payload(Pointer messages, int kind, byte[] data, int len);

	int shimmer_host_core_verisense_payload_record_count(Pointer messages);

	int shimmer_host_core_verisense_payload_field_count(Pointer messages, int record);

	Pointer shimmer_host_core_verisense_payload_field_key(Pointer messages, int record, int i);

	double shimmer_host_core_verisense_payload_field_number(Pointer messages, int record, int i);

	Pointer shimmer_host_core_verisense_payload_field_text(Pointer messages, int record, int i);

	Pointer shimmer_host_core_verisense_refusal(Pointer messages);

	int shimmer_host_core_verisense_crc_check(byte[] data, int len);

	// A Verisense's operational configuration under edit (ABI 11)

	Pointer shimmer_host_core_verisense_config_new(int hardwareMajor, int hardwareMinor, int firmwareMajor,
			int firmwareMinor, int firmwareInternal, byte[] data, int len);

	void shimmer_host_core_verisense_config_free(Pointer config);

	Pointer shimmer_host_core_verisense_config_bytes(Pointer config, IntByReference len);

	int shimmer_host_core_verisense_config_setting_count(Pointer config);

	Pointer shimmer_host_core_verisense_config_setting_key(Pointer config, int i);

	Pointer shimmer_host_core_verisense_config_setting_label(Pointer config, int i);

	int shimmer_host_core_verisense_config_setting_option_count(Pointer config, int i);

	long shimmer_host_core_verisense_config_setting_option_value(Pointer config, int i, int j);

	Pointer shimmer_host_core_verisense_config_setting_option_label(Pointer config, int i, int j);

	int shimmer_host_core_verisense_config_get(Pointer config, String key, LongByReference value);

	int shimmer_host_core_verisense_config_set(Pointer config, String key, long value);

	int shimmer_host_core_verisense_config_sensor_count(Pointer config);

	Pointer shimmer_host_core_verisense_config_sensor_key(Pointer config, int i);

	int shimmer_host_core_verisense_config_sensor_enabled(Pointer config, String key);

	int shimmer_host_core_verisense_config_set_sensor_enabled(Pointer config, String key, int on);

	int shimmer_host_core_verisense_config_note_count(Pointer config);

	Pointer shimmer_host_core_verisense_config_note(Pointer config, int i);

	Pointer shimmer_host_core_verisense_config_refusal(Pointer config);

	// A Verisense's algorithm hub (ABI 29)

	int shimmer_host_core_verisense_config_ppg_needs_algorithm_hub(Pointer config);

	int shimmer_host_core_verisense_config_issue_count(Pointer config);

	Pointer shimmer_host_core_verisense_config_issue_key(Pointer config, int i);

	Pointer shimmer_host_core_verisense_config_issue(Pointer config, int i);

	// A Verisense's streamed data, the files it logs, and their data blocks (ABI 12)

	Pointer shimmer_host_core_verisense_stream_new(Pointer config);

	void shimmer_host_core_verisense_stream_free(Pointer stream);

	int shimmer_host_core_verisense_stream_decode(Pointer stream, byte[] data, int len);

	Pointer shimmer_host_core_verisense_stream_block(Pointer stream);

	Pointer shimmer_host_core_verisense_stream_refusal(Pointer stream);

	Pointer shimmer_host_core_verisense_files_new();

	void shimmer_host_core_verisense_files_free(Pointer files);

	int shimmer_host_core_verisense_files_read(Pointer files, byte[] data, int len);

	int shimmer_host_core_verisense_files_recover_rtc(Pointer files);

	int shimmer_host_core_verisense_files_count(Pointer files);

	int shimmer_host_core_verisense_files_payload_count(Pointer files, int file);

	int shimmer_host_core_verisense_files_payload_field_count(Pointer files, int file, int payload);

	Pointer shimmer_host_core_verisense_files_payload_field_key(Pointer files, int file, int payload, int i);

	double shimmer_host_core_verisense_files_payload_field_number(Pointer files, int file, int payload, int i);

	Pointer shimmer_host_core_verisense_files_payload_field_text(Pointer files, int file, int payload, int i);

	int shimmer_host_core_verisense_files_block_count(Pointer files, int file, int payload);

	Pointer shimmer_host_core_verisense_files_block(Pointer files, int file, int payload, int block);

	int shimmer_host_core_verisense_files_problem_count(Pointer files, int file);

	int shimmer_host_core_verisense_files_problem_field_count(Pointer files, int file, int problem);

	Pointer shimmer_host_core_verisense_files_problem_field_key(Pointer files, int file, int problem, int i);

	double shimmer_host_core_verisense_files_problem_field_number(Pointer files, int file, int problem, int i);

	Pointer shimmer_host_core_verisense_files_problem_field_text(Pointer files, int file, int problem, int i);

	int shimmer_host_core_verisense_block_field_count(Pointer block);

	Pointer shimmer_host_core_verisense_block_field_key(Pointer block, int i);

	double shimmer_host_core_verisense_block_field_number(Pointer block, int i);

	Pointer shimmer_host_core_verisense_block_field_text(Pointer block, int i);

	int shimmer_host_core_verisense_block_channel_count(Pointer block);

	Pointer shimmer_host_core_verisense_block_channel_name(Pointer block, int i);

	Pointer shimmer_host_core_verisense_block_channel_units(Pointer block, int i);

	int shimmer_host_core_verisense_block_channel_has_raw(Pointer block, int i);

	Pointer shimmer_host_core_verisense_block_times(Pointer block, IntByReference count);

	Pointer shimmer_host_core_verisense_block_calibrated(Pointer block, IntByReference count);

	Pointer shimmer_host_core_verisense_block_raw(Pointer block, IntByReference count);

	// SD data files (ABI 3)

	Pointer shimmer_host_core_logandstream_sd_data_file_new();

	void shimmer_host_core_logandstream_sd_data_file_free(Pointer file);

	int shimmer_host_core_logandstream_sd_data_file_receive(Pointer file, byte[] data, int len);

	int shimmer_host_core_logandstream_sd_data_file_finish(Pointer file);

	double shimmer_host_core_logandstream_sd_data_file_sampling_rate(Pointer file);

	int shimmer_host_core_logandstream_sd_data_file_records(Pointer file);

	int shimmer_host_core_logandstream_sd_data_file_dropped_records(Pointer file);

	int shimmer_host_core_logandstream_sd_data_file_channel_count(Pointer file);

	Pointer shimmer_host_core_logandstream_sd_data_file_channel_name(Pointer file, int i);

	Pointer shimmer_host_core_logandstream_sd_data_file_channel_units(Pointer file, int i);

	int shimmer_host_core_logandstream_sd_data_file_channel_format(Pointer file, int i);

	int shimmer_host_core_logandstream_sd_data_file_next_event(Pointer file);

	Pointer shimmer_host_core_logandstream_sd_data_file_event_text(Pointer file);

	Pointer shimmer_host_core_logandstream_sd_data_file_event_values(Pointer file, IntByReference count);

	Pointer shimmer_host_core_logandstream_sd_data_file_event_packet(Pointer file, IntByReference len);

	// SD sessions (ABI 19)

	Pointer shimmer_host_core_logandstream_sd_session_new();

	void shimmer_host_core_logandstream_sd_session_free(Pointer session);

	int shimmer_host_core_logandstream_sd_session_choose_files(Pointer session, String names);

	Pointer shimmer_host_core_logandstream_sd_session_file_name(Pointer session, int i);

	Pointer shimmer_host_core_logandstream_sd_session_refusal(Pointer session);

	int shimmer_host_core_logandstream_sd_session_start_file(Pointer session, String name);

	int shimmer_host_core_logandstream_sd_session_receive(Pointer session, byte[] data, int len);

	int shimmer_host_core_logandstream_sd_session_finish_file(Pointer session);

	int shimmer_host_core_logandstream_sd_session_finish(Pointer session);

	double shimmer_host_core_logandstream_sd_session_sampling_rate(Pointer session);

	int shimmer_host_core_logandstream_sd_session_records(Pointer session);

	int shimmer_host_core_logandstream_sd_session_dropped_records(Pointer session);

	int shimmer_host_core_logandstream_sd_session_channel_count(Pointer session);

	Pointer shimmer_host_core_logandstream_sd_session_channel_name(Pointer session, int i);

	Pointer shimmer_host_core_logandstream_sd_session_channel_units(Pointer session, int i);

	int shimmer_host_core_logandstream_sd_session_channel_format(Pointer session, int i);

	int shimmer_host_core_logandstream_sd_session_next_event(Pointer session);

	Pointer shimmer_host_core_logandstream_sd_session_event_text(Pointer session);

	Pointer shimmer_host_core_logandstream_sd_session_event_values(Pointer session, IntByReference count);

	Pointer shimmer_host_core_logandstream_sd_session_event_packet(Pointer session, IntByReference len);

	// The factory test report (ABI 19)

	Pointer shimmer_host_core_logandstream_factory_test_report_parse(String text);

	void shimmer_host_core_factory_test_report_free(Pointer report);

	int shimmer_host_core_factory_test_report_record_count(Pointer report);

	int shimmer_host_core_factory_test_report_field_count(Pointer report, int record);

	Pointer shimmer_host_core_factory_test_report_field_key(Pointer report, int record, int i);

	double shimmer_host_core_factory_test_report_field_number(Pointer report, int record, int i);

	Pointer shimmer_host_core_factory_test_report_field_text(Pointer report, int record, int i);

	int shimmer_host_core_factory_test_report_failed_count(Pointer report);

	int shimmer_host_core_factory_test_report_failed_number(Pointer report, int i);

	Pointer shimmer_host_core_factory_test_report_failed_test(Pointer report, int i);

	// The Bluetooth module's update (ABI 16)

	Pointer shimmer_host_core_if820_update_new(byte[] image, int len, int firstChunk);

	void shimmer_host_core_if820_update_free(Pointer update);

	int shimmer_host_core_if820_update_start(Pointer update, long monotonicMs);

	int shimmer_host_core_if820_update_opened(Pointer update, int attempt, int secure, long monotonicMs);

	int shimmer_host_core_if820_update_open_failed(Pointer update, int attempt, String why, int transient_,
			long monotonicMs);

	int shimmer_host_core_if820_update_written(Pointer update, int id, int ok, long monotonicMs);

	int shimmer_host_core_if820_update_status(Pointer update, int status, long monotonicMs);

	int shimmer_host_core_if820_update_link_lost(Pointer update, long monotonicMs);

	int shimmer_host_core_if820_update_cancel(Pointer update, long monotonicMs);

	int shimmer_host_core_if820_update_tick(Pointer update, long monotonicMs);

	long shimmer_host_core_if820_update_next_deadline(Pointer update);

	int shimmer_host_core_if820_update_next_step(Pointer update);

	Pointer shimmer_host_core_if820_update_step_values(Pointer update, IntByReference count);

	Pointer shimmer_host_core_if820_update_step_bytes(Pointer update, IntByReference len);

	Pointer shimmer_host_core_if820_update_step_text(Pointer update);

	Pointer shimmer_host_core_if820_unsupported(Pointer protocol);

	int shimmer_host_core_if820_unsupported_reason(Pointer protocol);

	int shimmer_host_core_if820_crc32(byte[] data, int len);

	Pointer shimmer_host_core_if820_module_version(Pointer protocol, String banner);

	int shimmer_host_core_if820_update_available(String banner, String latest);

	// A test build's image, and the module's label (ABI 48).

	int shimmer_host_core_if820_unsupported_reason_for(Pointer protocol, int testBuild);

	Pointer shimmer_host_core_if820_unsupported_for(Pointer protocol, int testBuild);

	Pointer shimmer_host_core_if820_module_build(Pointer protocol, String banner);

	int shimmer_host_core_if820_update_offered(String banner, String version, String build, String replaces);

	int shimmer_host_core_if820_update_installed(String banner, String version, String build);

	Pointer shimmer_host_core_logandstream_bluetooth_module_label(Pointer protocol, String text);

	Pointer shimmer_host_core_logandstream_dock_bluetooth_module_label(Pointer dock, String text);

	// The dock protocol (ABI 17): a handle per serial port.

	Pointer shimmer_host_core_logandstream_dock_new();

	void shimmer_host_core_logandstream_dock_free(Pointer dock);

	int shimmer_host_core_logandstream_dock_connect(Pointer dock, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_dock_receive(Pointer dock, byte[] data, int len, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_dock_tick(Pointer dock, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_dock_link_lost(Pointer dock, String reason, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_dock_read_battery(Pointer dock, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_dock_read_real_time_clock(Pointer dock, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_dock_set_real_time_clock(Pointer dock, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_dock_read_configuration(Pointer dock, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_dock_write_configuration(Pointer dock, byte[] data, int len, long monotonicMs,
			long wallMs);

	// Whether a configuration write sets the device's clock first, as Consensys does (ABI 31)

	int shimmer_host_core_logandstream_dock_set_clock_with_configuration(Pointer dock, int on);

	int shimmer_host_core_logandstream_dock_clock_with_configuration(Pointer dock);

	int shimmer_host_core_logandstream_dock_read_expansion_board_memory(Pointer dock, int offset, int length,
			long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_dock_write_expansion_board_memory(Pointer dock, int offset, byte[] data, int len,
			long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_dock_read_bluetooth_module_version(Pointer dock, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_dock_start_factory_test(Pointer dock, int suite, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_dock_read_clock_set_time(Pointer dock, long monotonicMs, long wallMs);

	double shimmer_host_core_logandstream_dock_clock_set_time(Pointer dock);

	int shimmer_host_core_logandstream_dock_write_expansion_board_id(Pointer dock, int offset, byte[] data, int len,
			long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_dock_enter_bootloader(Pointer dock, int seconds, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_dock_state(Pointer dock);

	long shimmer_host_core_logandstream_dock_next_deadline(Pointer dock);

	Pointer shimmer_host_core_logandstream_dock_mac_address(Pointer dock);

	Pointer shimmer_host_core_logandstream_dock_configuration(Pointer dock, IntByReference len);

	int shimmer_host_core_logandstream_dock_device(Pointer dock, int item);

	Pointer shimmer_host_core_logandstream_config_new_from_dock(Pointer dock);

	Pointer shimmer_host_core_logandstream_dock_next_write(Pointer dock, IntByReference len);

	int shimmer_host_core_logandstream_dock_next_event(Pointer dock);

	int shimmer_host_core_logandstream_dock_event_state(Pointer dock);

	Pointer shimmer_host_core_logandstream_dock_event_text(Pointer dock);

	Pointer shimmer_host_core_logandstream_dock_event_values(Pointer dock, IntByReference count);

	Pointer shimmer_host_core_logandstream_dock_event_bytes(Pointer dock, IntByReference len);

	Pointer shimmer_host_core_logandstream_dock_names_unsupported(Pointer dock);

	int shimmer_host_core_logandstream_dock_read_names(Pointer dock, byte[] data, int len);

	Pointer shimmer_host_core_logandstream_dock_names(Pointer dock, int field);

	Pointer shimmer_host_core_logandstream_dock_names_problem(Pointer dock);

	int shimmer_host_core_logandstream_dock_names_platform(Pointer dock);

	Pointer shimmer_host_core_logandstream_dock_build_names(Pointer dock, String btClassic, String ble, String usbProduct,
			String usbManufacturer, IntByReference len);

	int shimmer_host_core_logandstream_dock_name_limit(Pointer dock, int field);

	Pointer shimmer_host_core_logandstream_dock_name_problem(Pointer dock, int field, String text);

	Pointer shimmer_host_core_logandstream_dock_name_preview(Pointer dock, int field, String text);

	Pointer shimmer_host_core_logandstream_dock_stock_name(Pointer dock, int field);

	// The docked device's calibrations, their warnings and the bytes its firmware rewrites (ABI 36)

	int shimmer_host_core_logandstream_dock_calibration_count(Pointer dock);

	int shimmer_host_core_logandstream_dock_calibration_sensor_id(Pointer dock, int i);

	int shimmer_host_core_logandstream_dock_calibration_range(Pointer dock, int i);

	Pointer shimmer_host_core_logandstream_dock_calibration_sensor_key(Pointer dock, int i);

	Pointer shimmer_host_core_logandstream_dock_calibration_range_label(Pointer dock, int i);

	Pointer shimmer_host_core_logandstream_dock_calibration_values(Pointer dock, int i, IntByReference count);

	int shimmer_host_core_logandstream_dock_calibration_warning_count(Pointer dock);

	Pointer shimmer_host_core_logandstream_dock_calibration_warning_key(Pointer dock, int i);

	Pointer shimmer_host_core_logandstream_dock_calibration_warning(Pointer dock, int i);

	int shimmer_host_core_logandstream_dock_config_rewritten_range_count(Pointer dock);

	int shimmer_host_core_logandstream_dock_config_rewritten_range_start(Pointer dock, int i);

	int shimmer_host_core_logandstream_dock_config_rewritten_range_length(Pointer dock, int i);

	int shimmer_host_core_logandstream_dock_config_rewritten_range_mask(Pointer dock, int i);

	// A multi-slot dock's own protocol (ABI 18): a handle per base's command port.

	Pointer shimmer_host_core_smartdock_new();

	void shimmer_host_core_smartdock_free(Pointer base);

	int shimmer_host_core_smartdock_connect(Pointer base, long monotonicMs, long wallMs);

	int shimmer_host_core_smartdock_receive(Pointer base, byte[] data, int len, long monotonicMs, long wallMs);

	int shimmer_host_core_smartdock_tick(Pointer base, long monotonicMs, long wallMs);

	int shimmer_host_core_smartdock_link_lost(Pointer base, String reason, long monotonicMs, long wallMs);

	int shimmer_host_core_smartdock_read_occupancy(Pointer base, long monotonicMs, long wallMs);

	int shimmer_host_core_smartdock_read_active_slot(Pointer base, long monotonicMs, long wallMs);

	int shimmer_host_core_smartdock_select_slot(Pointer base, int slot, int access, long monotonicMs,
			long wallMs);

	int shimmer_host_core_smartdock_disconnect_all_slots(Pointer base, long monotonicMs, long wallMs);

	int shimmer_host_core_smartdock_state(Pointer base);

	long shimmer_host_core_smartdock_next_deadline(Pointer base);

	int shimmer_host_core_smartdock_base(Pointer base, int item);

	int shimmer_host_core_smartdock_slot_count(Pointer base);

	Pointer shimmer_host_core_smartdock_next_write(Pointer base, IntByReference len);

	int shimmer_host_core_smartdock_next_event(Pointer base);

	int shimmer_host_core_smartdock_event_state(Pointer base);

	Pointer shimmer_host_core_smartdock_event_text(Pointer base);

	Pointer shimmer_host_core_smartdock_event_values(Pointer base, IntByReference count);

	// A Verisense on one link (ABI 20)

	Pointer shimmer_host_core_verisense_session_new();

	void shimmer_host_core_verisense_session_free(Pointer session);

	int shimmer_host_core_verisense_session_connect(Pointer session, long monotonicMs);

	int shimmer_host_core_verisense_session_receive(Pointer session, byte[] data, int len, long monotonicMs);

	int shimmer_host_core_verisense_session_tick(Pointer session, long monotonicMs);

	int shimmer_host_core_verisense_session_link_lost(Pointer session, long monotonicMs);

	int shimmer_host_core_verisense_session_start_streaming(Pointer session, long monotonicMs);

	int shimmer_host_core_verisense_session_stop_streaming(Pointer session, long monotonicMs);

	int shimmer_host_core_verisense_session_write_operational_config(Pointer session, byte[] data, int len,
			long monotonicMs);

	int shimmer_host_core_verisense_session_sync(Pointer session, long monotonicMs);

	int shimmer_host_core_verisense_session_state(Pointer session);

	long shimmer_host_core_verisense_session_next_deadline(Pointer session);

	int shimmer_host_core_verisense_session_production_field_count(Pointer session);

	Pointer shimmer_host_core_verisense_session_production_field_key(Pointer session, int i);

	double shimmer_host_core_verisense_session_production_field_number(Pointer session, int i);

	Pointer shimmer_host_core_verisense_session_production_field_text(Pointer session, int i);

	Pointer shimmer_host_core_verisense_session_operational(Pointer session, IntByReference len);

	Pointer shimmer_host_core_verisense_session_next_write(Pointer session, IntByReference len);

	int shimmer_host_core_verisense_session_write_with_response(Pointer session);

	int shimmer_host_core_verisense_session_next_event(Pointer session);

	int shimmer_host_core_verisense_session_event_state(Pointer session);

	Pointer shimmer_host_core_verisense_session_event_text(Pointer session);

	Pointer shimmer_host_core_verisense_session_event_values(Pointer session, IntByReference count);

	Pointer shimmer_host_core_verisense_session_event_bytes(Pointer session, IntByReference len);

	Pointer shimmer_host_core_verisense_connect_retry_new(int retries);

	void shimmer_host_core_verisense_connect_retry_free(Pointer retry);

	int shimmer_host_core_verisense_connect_retry_begin(Pointer retry);

	int shimmer_host_core_verisense_connect_retry_cancel(Pointer retry);

	int shimmer_host_core_verisense_connect_retry_failed(Pointer retry, int cause);

	int shimmer_host_core_verisense_connect_retry_again(Pointer retry);

	Pointer shimmer_host_core_verisense_connect_retry_reason(Pointer retry);

	// A Verisense's firmware update (ABI 20)

	Pointer shimmer_host_core_verisense_dfu_new(int transport, int writeSize, int packetGapMs, byte[] init,
			int initLen, byte[] image, int imageLen, int pingId, int objectAttempts, int requestTimeoutMs);

	Pointer shimmer_host_core_verisense_dfu_new_buttonless();

	void shimmer_host_core_verisense_dfu_free(Pointer dfu);

	int shimmer_host_core_verisense_dfu_start(Pointer dfu, long monotonicMs);

	int shimmer_host_core_verisense_dfu_received(Pointer dfu, byte[] data, int len, long monotonicMs);

	int shimmer_host_core_verisense_dfu_written(Pointer dfu, int id, int ok, long monotonicMs);

	int shimmer_host_core_verisense_dfu_link_lost(Pointer dfu, long monotonicMs);

	int shimmer_host_core_verisense_dfu_cancel(Pointer dfu, long monotonicMs);

	int shimmer_host_core_verisense_dfu_tick(Pointer dfu, long monotonicMs);

	long shimmer_host_core_verisense_dfu_next_deadline(Pointer dfu);

	int shimmer_host_core_verisense_dfu_write_size(Pointer dfu);

	int shimmer_host_core_verisense_dfu_next_step(Pointer dfu);

	Pointer shimmer_host_core_verisense_dfu_step_values(Pointer dfu, IntByReference count);

	Pointer shimmer_host_core_verisense_dfu_step_bytes(Pointer dfu, IntByReference len);

	Pointer shimmer_host_core_verisense_dfu_step_text(Pointer dfu);

	Pointer shimmer_host_core_verisense_dfu_attempts_new(int stage, int total);

	void shimmer_host_core_verisense_dfu_attempts_free(Pointer attempts);

	int shimmer_host_core_verisense_dfu_attempts_total(Pointer attempts);

	int shimmer_host_core_verisense_dfu_attempts_attempt(Pointer attempts);

	int shimmer_host_core_verisense_dfu_attempts_failed(Pointer attempts, int complete, int cancelled,
			int transient_);

	Pointer shimmer_host_core_verisense_dfu_attempts_status(Pointer attempts);

	int shimmer_host_core_verisense_usb_dfu_refused(int header);

	// A Verisense's calibration blob (ABI 20)

	Pointer shimmer_host_core_verisense_calibration_new();

	void shimmer_host_core_verisense_calibration_free(Pointer calibration);

	int shimmer_host_core_verisense_calibration_parse(Pointer calibration, byte[] data, int len);

	int shimmer_host_core_verisense_calibration_seed(Pointer calibration, int hardwareMajor, int hardwareMinor,
			int firmwareMajor, int firmwareMinor, int firmwareInternal);

	Pointer shimmer_host_core_verisense_calibration_refusal(Pointer calibration);

	Pointer shimmer_host_core_verisense_calibration_bytes(Pointer calibration, IntByReference len);

	Pointer shimmer_host_core_verisense_calibration_values(Pointer calibration, IntByReference count);

	int shimmer_host_core_verisense_calibration_block_count(Pointer calibration);

	Pointer shimmer_host_core_verisense_calibration_block_values(Pointer calibration, int i, IntByReference count);

	Pointer shimmer_host_core_verisense_calibration_block_data(Pointer calibration, int i, IntByReference len);

	Pointer shimmer_host_core_verisense_calibration_imu(Pointer calibration, int sensorId, int range,
			IntByReference count);

	int shimmer_host_core_verisense_calibration_crc(byte[] data, int len);

	int shimmer_host_core_verisense_calibration_sensor_count(int hardwareMajor, int hardwareMinor);

	int shimmer_host_core_verisense_calibration_sensor(int hardwareMajor, int hardwareMinor, int i);

	int shimmer_host_core_verisense_calibration_firmware_has_blob(int firmwareMajor, int firmwareMinor,
			int firmwareInternal);

	int shimmer_host_core_verisense_stream_set_calibration(Pointer stream, Pointer calibration);

	int shimmer_host_core_verisense_files_set_calibration(Pointer files, Pointer calibration);

	// The Verisense factory test report (ABI 20), read with the factory_test_report_ calls

	Pointer shimmer_host_core_verisense_factory_test_report_parse(String text);

	// The event channel and audio recording (ABI 22)

	int shimmer_host_core_logandstream_probe_event_channel(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_set_event_stream(Pointer protocol, int enabled, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_read_event_channel_status(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_probe_audio(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_read_audio_status(Pointer protocol, long monotonicMs, long wallMs);

	int shimmer_host_core_logandstream_event_channel(Pointer protocol);

	int shimmer_host_core_logandstream_audio(Pointer protocol);

	// Configuration bytes 232 and 233 (ABI 22)

	int shimmer_host_core_logandstream_config_set_event_channel(Pointer config, int on);

	int shimmer_host_core_logandstream_config_set_audio(Pointer config, int on);

	int shimmer_host_core_logandstream_config_apply_firmware_rules(Pointer protocol, Pointer config);

	int shimmer_host_core_logandstream_audio_mode_records_speech(int value);

	// What a configuration's device does with bytes 232 and 233, its default names, and whether its
	// bytes were ever written (ABI 45)

	int shimmer_host_core_logandstream_config_board_support(Pointer config);

	int shimmer_host_core_logandstream_config_button_log_mode_behaviour(Pointer config);

	int shimmer_host_core_logandstream_sound_level_supported_by_readback(int written, int readBack);

	Pointer shimmer_host_core_logandstream_config_default_text(Pointer config, String key);

	int shimmer_host_core_logandstream_config_blank(Pointer config);

	// A Shimmer3's and Shimmer3R's calibrations apart from a device (ABI 46): a calibration dump's
	// bytes read and built, a 21-byte record read and written, and each sensor's defaults

	int IMU_SHIMMER3 = 1;
	int IMU_SHIMMER3_NEW_IMU = 2;
	int IMU_SHIMMER3R = 3;

	Pointer shimmer_host_core_logandstream_calibration_codec_new();

	void shimmer_host_core_logandstream_calibration_codec_free(Pointer codec);

	int shimmer_host_core_logandstream_calibration_codec_parse_dump(Pointer codec, byte[] data, int len);

	int shimmer_host_core_logandstream_calibration_codec_start_dump(Pointer codec, int hardwareVersion,
			int firmwareIdentifier, int firmwareMajor, int firmwareMinor, int firmwareInternal);

	Pointer shimmer_host_core_logandstream_calibration_codec_dump_header(Pointer codec, IntByReference count);

	int shimmer_host_core_logandstream_calibration_codec_record_count(Pointer codec);

	int shimmer_host_core_logandstream_calibration_codec_record_sensor_id(Pointer codec, int i);

	int shimmer_host_core_logandstream_calibration_codec_record_range(Pointer codec, int i);

	Pointer shimmer_host_core_logandstream_calibration_codec_record_time(Pointer codec, int i, IntByReference len);

	Pointer shimmer_host_core_logandstream_calibration_codec_record_bytes(Pointer codec, int i, IntByReference len);

	int shimmer_host_core_logandstream_calibration_codec_add_record(Pointer codec, int sensorId, int range,
			byte[] time, int timeLen, byte[] data, int len);

	Pointer shimmer_host_core_logandstream_calibration_codec_dump(Pointer codec, IntByReference len);

	Pointer shimmer_host_core_logandstream_calibration_codec_parse_record(Pointer codec, byte[] data, int len,
			double sensitivityScale, IntByReference count);

	Pointer shimmer_host_core_logandstream_calibration_codec_record(Pointer codec, double[] offset,
			double[] sensitivity, double[] alignment, double sensitivityScale, IntByReference len);

	Pointer shimmer_host_core_logandstream_calibration_codec_default(Pointer codec, int imu, int sensorId, int range,
			IntByReference count);

	int shimmer_host_core_logandstream_default_calibration_ranges(int imu, int sensorId);

	int shimmer_host_core_logandstream_default_calibration_range(int imu, int sensorId, int range);

	int shimmer_host_core_logandstream_calibration_sensitivity_scale(int sensorId);

	String shimmer_host_core_logandstream_calibration_unit(int sensorId);

	// The files written beside a data file (ABI 22)

	Pointer shimmer_host_core_logandstream_event_file_parse(byte[] data, int len);

	Pointer shimmer_host_core_logandstream_audio_wav_header_parse(byte[] data, int len, long fileLength);

	Pointer shimmer_host_core_logandstream_audio_fingerprint_file_parse(byte[] data, int len);

	void shimmer_host_core_file_records_free(Pointer records);

	Pointer shimmer_host_core_file_records_refusal(Pointer records);

	int shimmer_host_core_file_records_record_count(Pointer records);

	int shimmer_host_core_file_records_field_count(Pointer records, int record);

	Pointer shimmer_host_core_file_records_field_key(Pointer records, int record, int i);

	double shimmer_host_core_file_records_field_number(Pointer records, int record, int i);

	Pointer shimmer_host_core_file_records_field_text(Pointer records, int record, int i);

	int shimmer_host_core_logandstream_sd_companion_kind_count();

	Pointer shimmer_host_core_logandstream_sd_companion_kind_name(int kind);

	int shimmer_host_core_logandstream_sd_companion_extension_count(int kind);

	Pointer shimmer_host_core_logandstream_sd_companion_extension(int kind, int i);

	Pointer shimmer_host_core_logandstream_sd_companion_path(Pointer protocol, String dataPath, int kind, int extension);

	Pointer shimmer_host_core_logandstream_sd_data_path_for_companion(Pointer protocol, String path);

	int shimmer_host_core_logandstream_sd_data_file_button_log_mode(Pointer file);

	int shimmer_host_core_logandstream_sd_data_file_audio_mode(Pointer file);

	// What to tell a person about an SD data file header's calibrations (ABI 30)

	int shimmer_host_core_logandstream_sd_data_file_calibration_warning_count(Pointer file);

	Pointer shimmer_host_core_logandstream_sd_data_file_calibration_warning_key(Pointer file, int i);

	Pointer shimmer_host_core_logandstream_sd_data_file_calibration_warning(Pointer file, int i);

	int shimmer_host_core_logandstream_sd_session_button_log_mode(Pointer session);

	int shimmer_host_core_logandstream_sd_session_audio_mode(Pointer session);

	// A Verisense session's operations (ABI 23)

	int shimmer_host_core_verisense_session_read_calibration(Pointer session, long monotonicMs);

	int shimmer_host_core_verisense_session_write_calibration(Pointer session, byte[] data, int len,
			long monotonicMs);

	int shimmer_host_core_verisense_session_max86xxx_led_test(Pointer session, int start, long monotonicMs);

	int shimmer_host_core_verisense_session_debug_command(Pointer session, int command, int arg0, int arg1,
			long monotonicMs);

	int shimmer_host_core_verisense_session_run_factory_test_report(Pointer session, int hardwareMajor,
			int hardwareMinor, int hardwareInternal, int suite, long quietMs, long monotonicMs);

	// The button mode in two parts (ABI 23)

	int shimmer_host_core_logandstream_button_mode_records_presses(int raw);

	int shimmer_host_core_logandstream_button_mode_logging(int raw);

	int shimmer_host_core_logandstream_join_button_mode(int recordsPresses, int logging);

	int shimmer_host_core_logandstream_can_record_presses_with(int logging);

	int shimmer_host_core_logandstream_with_press_recording(int raw, int userButtonEnable);

	int shimmer_host_core_logandstream_button_logging_option_count();

	int shimmer_host_core_logandstream_button_logging_option_value(int i);

	Pointer shimmer_host_core_logandstream_button_logging_option_label(int i);

	// A Verisense host's utilities (ABI 23): those that take a Verisense's messages keep their text
	// there, and verisense_refusal says why where the library refused.

	Pointer shimmer_host_core_verisense_pairing_pin(Pointer messages, String uniqueId);

	Pointer shimmer_host_core_verisense_default_passkey(String passkeyId);

	Pointer shimmer_host_core_verisense_advertised_name_part(Pointer messages, String name, int part);

	Pointer shimmer_host_core_verisense_build_advertised_name(Pointer messages, String prefix, String passkeyId,
			String uniqueId);

	Pointer shimmer_host_core_verisense_mac_id_from_name(Pointer messages, String name);

	Pointer shimmer_host_core_verisense_device_file_tag(Pointer messages, String idOrName);

	Pointer shimmer_host_core_verisense_binary_file_name(Pointer messages, long uploadTimeMs, int firstPayloadIndex);

	Pointer shimmer_host_core_verisense_calibration_file_name(Pointer messages, long readTimeMs, int calibrationCrc);

	Pointer shimmer_host_core_verisense_parsed_csv_file_name(Pointer messages, long startTimeMs, String dataSource,
			int firstPayloadIndex);

	Pointer shimmer_host_core_verisense_sensor_folder(Pointer messages, String trialId, String participantId,
			String sensorUniqueId, int i);

	Pointer shimmer_host_core_verisense_duplicate_file_name(Pointer messages, String fileName, int duplicateIndex);

	Pointer shimmer_host_core_verisense_next_available_file_name(Pointer messages, String fileName, byte[] existing,
			int len);

	Pointer shimmer_host_core_verisense_charger_status_text(int hardwareMajor, int hardwareMinor,
			int hardwareInternal, int statusValue);

	Pointer shimmer_host_core_verisense_firmware_version_text(Pointer messages, int major, int minor, int internal);

	// The recorded sensor (ABI 25): a device that answers from the conformance traces, across the
	// links a host opens to it. Each call queues what the device does, as actions, drained with
	// recorded_next_action and read with the recorded_action_ accessors (RecordedDevice).

	Pointer shimmer_host_core_recorded_new();

	void shimmer_host_core_recorded_free(Pointer sensor);

	int shimmer_host_core_recorded_add_trace(Pointer sensor, String text);

	int shimmer_host_core_recorded_answers(Pointer sensor);

	int shimmer_host_core_recorded_set_option(Pointer sensor, int option, long value);

	int shimmer_host_core_recorded_set_version_after_update(Pointer sensor, String text);

	int shimmer_host_core_recorded_open(Pointer sensor, long monotonicMs);

	int shimmer_host_core_recorded_is_open(Pointer sensor);

	int shimmer_host_core_recorded_write(Pointer sensor, byte[] data, int len, long monotonicMs);

	int shimmer_host_core_recorded_sent(Pointer sensor, int id);

	int shimmer_host_core_recorded_close(Pointer sensor);

	int shimmer_host_core_recorded_drop(Pointer sensor, String reason);

	int shimmer_host_core_recorded_hold(Pointer sensor, byte[] prefix, int len);

	int shimmer_host_core_recorded_held(Pointer sensor, int hold);

	int shimmer_host_core_recorded_release(Pointer sensor, int hold, long monotonicMs);

	int shimmer_host_core_recorded_fail_next(Pointer sensor, byte[] prefix, int prefixLen, byte[] reply, int replyLen);

	int shimmer_host_core_recorded_push(Pointer sensor, byte[] data, int len, long monotonicMs);

	int shimmer_host_core_recorded_update_open(Pointer sensor, long monotonicMs);

	int shimmer_host_core_recorded_update_reconnect(Pointer sensor, long monotonicMs);

	int shimmer_host_core_recorded_update_write(Pointer sensor, int toData, byte[] data, int len, long monotonicMs);

	int shimmer_host_core_recorded_update_close(Pointer sensor);

	int shimmer_host_core_recorded_next_action(Pointer sensor);

	int shimmer_host_core_recorded_action_id(Pointer sensor);

	long shimmer_host_core_recorded_action_after_ms(Pointer sensor);

	Pointer shimmer_host_core_recorded_action_bytes(Pointer sensor, IntByReference len);

	Pointer shimmer_host_core_recorded_action_text(Pointer sensor);

	int shimmer_host_core_recorded_action_status(Pointer sensor);

	// Reconnecting after a lost link (ABI 33): a reconnector per lost link, driven on the host's
	// monotonic clock and drained of actions (Reconnector), and what to send once back.

	Pointer shimmer_host_core_reconnector_new(long nowMs);

	Pointer shimmer_host_core_reconnector_new_with_policy(long initialDelayMs, long retryDelayMs,
			double backoffFactor, long maxDelayMs, long attemptTimeoutMs, long settleMs, long maxAttempts,
			long maxDurationMs, long nowMs);

	void shimmer_host_core_reconnector_free(Pointer reconnector);

	long shimmer_host_core_reconnector_next_deadline(Pointer reconnector);

	int shimmer_host_core_reconnector_tick(Pointer reconnector, long nowMs);

	int shimmer_host_core_reconnector_attempt_succeeded(Pointer reconnector, int attempt, long nowMs);

	int shimmer_host_core_reconnector_attempt_failed(Pointer reconnector, int attempt, long nowMs);

	int shimmer_host_core_reconnector_cancel(Pointer reconnector);

	int shimmer_host_core_reconnector_next_action(Pointer reconnector);

	Pointer shimmer_host_core_reconnector_action_values(Pointer reconnector, IntByReference count);

	int shimmer_host_core_logandstream_plan_stream_resume(int streamingBefore, int sdLoggingBefore, int streamingAfter,
			int sdLoggingAfter);

	// The clock drift (ABI 50): a monitor given each reading of the device's clock, with the host's
	// wall and monotonic clocks (ClockDriftMonitor). No I/O and no clock of its own.

	Pointer shimmer_host_core_clock_drift_new();

	Pointer shimmer_host_core_clock_drift_new_with_thresholds(double deviceStepS, double hostStepS);

	void shimmer_host_core_clock_drift_free(Pointer monitor);

	int shimmer_host_core_clock_drift_add(Pointer monitor, double hostS, double deviceS, double roundTripMs,
			double monotonicMs);

	double shimmer_host_core_clock_drift_last_step_s(Pointer monitor);

	int shimmer_host_core_clock_drift_rebaseline(Pointer monitor);

	int shimmer_host_core_clock_drift_reset(Pointer monitor);

	double shimmer_host_core_clock_drift_ppm(Pointer monitor);

	double shimmer_host_core_clock_drift_elapsed_minutes(Pointer monitor);

	int shimmer_host_core_clock_drift_device_steps(Pointer monitor);

	int shimmer_host_core_clock_drift_host_steps(Pointer monitor);

	int shimmer_host_core_clock_drift_reading_count(Pointer monitor);

	Pointer shimmer_host_core_clock_drift_reading(Pointer monitor, int index, IntByReference count);

	Pointer shimmer_host_core_clock_drift_csv_row(Pointer monitor, int index);

	Pointer shimmer_host_core_clock_drift_csv_metadata_row(Pointer monitor, String name, String value);

	// The NeuroLynQ Span (ABI 41): a handle per Span's port (SpanProtocol).

	Pointer shimmer_host_core_neurolynq_span_new();

	void shimmer_host_core_neurolynq_span_free(Pointer span);

	int shimmer_host_core_neurolynq_span_connect(Pointer span, long monotonicMs, long wallMs);

	int shimmer_host_core_neurolynq_span_receive(Pointer span, byte[] data, int len, long monotonicMs, long wallMs);

	int shimmer_host_core_neurolynq_span_tick(Pointer span, long monotonicMs, long wallMs);

	int shimmer_host_core_neurolynq_span_link_lost(Pointer span, String reason, long monotonicMs, long wallMs);

	int shimmer_host_core_neurolynq_span_read_settings(Pointer span, long monotonicMs, long wallMs);

	int shimmer_host_core_neurolynq_span_write_settings(Pointer span, int channel, int group, int address, int windowTicks,
			long monotonicMs, long wallMs);

	int shimmer_host_core_neurolynq_span_spectrum_scan(Pointer span, long monotonicMs, long wallMs);

	int shimmer_host_core_neurolynq_span_send(Pointer span, int destination, byte[] payload, int len, long monotonicMs,
			long wallMs);

	int shimmer_host_core_neurolynq_span_request_data(Pointer span, int destination, long monotonicMs, long wallMs);

	int shimmer_host_core_neurolynq_span_request_status(Pointer span, int destination, long monotonicMs, long wallMs);

	int shimmer_host_core_neurolynq_span_start_recording(Pointer span, int destination, int session, long monotonicMs,
			long wallMs);

	int shimmer_host_core_neurolynq_span_stop_recording(Pointer span, int destination, long monotonicMs, long wallMs);

	int shimmer_host_core_neurolynq_span_stop_all(Pointer span, int destination, long monotonicMs, long wallMs);

	int shimmer_host_core_neurolynq_span_test_command(Pointer span, int destination, int sub, int led, long monotonicMs,
			long wallMs);

	int shimmer_host_core_neurolynq_span_sync(Pointer span, int destination, long monotonicMs, long wallMs);

	int shimmer_host_core_neurolynq_span_set_sweep(Pointer span, int windowTicks, int highestAddress);

	int shimmer_host_core_neurolynq_span_state(Pointer span);

	long shimmer_host_core_neurolynq_span_next_deadline(Pointer span);

	int shimmer_host_core_neurolynq_span_version(Pointer span, int item);

	int shimmer_host_core_neurolynq_span_settings(Pointer span, int item);

	Pointer shimmer_host_core_neurolynq_span_next_write(Pointer span, IntByReference len);

	int shimmer_host_core_neurolynq_span_next_event(Pointer span);

	int shimmer_host_core_neurolynq_span_event_state(Pointer span);

	Pointer shimmer_host_core_neurolynq_span_event_text(Pointer span);

	Pointer shimmer_host_core_neurolynq_span_event_values(Pointer span, IntByReference count);

	Pointer shimmer_host_core_neurolynq_span_event_bytes(Pointer span, IntByReference len);

	// The bytes the protocol last read (ABI 26): the calibration dump and its write, the inquiry
	// reply and its channel IDs, and the last status's bytes and whether it was pushed.
	// The checksum mode the handshake turns on, chosen by the host (ABI 28).
	// The Verisense Pulse+ algorithm hub's rules (ABI 29).
	// What to tell a person about the device's calibrations, for a connection and an SD data file (ABI 30).
	// A dock configuration write sets the device's clock first, as Consensys does, unless turned off (ABI 31).
	// Each streamed sample's time on the device's clock, the RealTime channel, and how the stream was placed (ABI 32).
	// Reconnecting after a lost link, and what to send once back (ABI 33).
	// The docked device's calibrations, their warnings and the bytes its firmware rewrites (ABI 36).
	// The device's clock against the host's, a 6th timeline value (ABI 37).
	// A call in the wrong state refused unsent, and the keep-alive switch (ABI 38).
	// The streaming keep-alive (ABI 39).
	// A Shimmer3R's first command waits for the host's side of the link to be quiet (ABI 40).
	// The NeuroLynQ Span (ABI 41): the USB dongle that polls NeuroLynQ's nodes over an 802.15.4 radio,
	// on a handle of its own, its seven events, and how each of its requests ended.
	// A NeuroLynQ node, its files, a trial's plan and the port probe (ABI 42), which this binding
	// does not carry yet.
	// The recorded sensor answers writes in the order they were made (ABI 43): recorded_sent gives
	// the actions it held, and no call is new.
	// Every name says its product family (ABI 44): logandstream_ and smartdock_ where there was no
	// prefix or smart_dock_, and no call is new.
	// What a configuration's device does with bytes 232 and 233, its default names and whether its
	// bytes were written (ABI 45).
	// A Shimmer3's and Shimmer3R's calibrations apart from a device (ABI 46).
	// An Infineon test build's image, and the Bluetooth module's label (ABI 48).
	// A docked configuration given the card's calibration file, and a calibration typed for any range (ABI 49).
	// The clock drift, a device's clock against the host's over a live link, on a handle of its own (ABI 50).
	// The LSL stream, its clock and its outlet (ABI 51).
	int ABI_VERSION = 51;

	int OK = 0;
	int ERROR_ARGUMENT = -1;
	int ERROR_INTERNAL = -2;
	/**
	 * A configuration change refused; config_message says why. Also a Verisense request, payload or
	 * operational configuration change; verisense_refusal or verisense_config_refusal says why. And a
	 * Verisense's streamed data payload; verisense_stream_refusal says why. And a Verisense calibration
	 * blob; verisense_calibration_refusal says why. And join_button_mode, where the firmware has no
	 * mode for the two parts together.
	 */
	int ERROR_REFUSED = -3;

	int EVENT_NONE = 0;
	int EVENT_STATE_CHANGED = 1;
	int EVENT_INITIALISED = 2;
	int EVENT_SAMPLE = 3;
	int EVENT_ERROR = 4;
	int EVENT_DISCARDED = 5;
	int EVENT_LINK_LOST = 6;
	int EVENT_DATA_RATE_PROGRESS = 7;
	int EVENT_DATA_RATE_RESULT = 8;
	int EVENT_CONFIGURATION_RESULT = 9;
	int EVENT_BATTERY = 10;
	int EVENT_STATUS = 11;
	int EVENT_REAL_TIME_CLOCK = 12;
	int EVENT_LOGGING_RESULT = 13;
	int EVENT_FACTORY_TEST_RESULT = 14;
	int EVENT_COMMAND_RESULT = 15;
	int EVENT_SD_RESULT = 16;
	int EVENT_SD_DATA = 17;
	int EVENT_NAMES_RESULT = 18;
	int EVENT_FACTORY_TEST_REPORT_TEXT = 42;
	int EVENT_EXPANSION_BOARD_MEMORY = 19;
	int EVENT_DOCK_RESULT = 20;
	int EVENT_VERISENSE_READY = 25;
	int EVENT_VERISENSE_RESULT = 26;
	int EVENT_VERISENSE_STREAM = 27;
	int EVENT_VERISENSE_SYNC_DATA = 28;
	int EVENT_VERISENSE_SYNC_RESULT = 29;
	int EVENT_OCCUPANCY = 21;
	int EVENT_ACTIVE_SLOT = 22;
	int EVENT_SMARTDOCK_RESTARTED = 23;
	int EVENT_SMARTDOCK_RESULT = 24;
	int EVENT_EVENT_STREAM_RESULT = 30;
	int EVENT_EVENT_RECORD = 31;
	int EVENT_EVENT_CHANNEL_STATUS = 32;
	int EVENT_AUDIO_SUPPORT = 33;
	int EVENT_AUDIO_STATUS = 34;
	int EVENT_VERISENSE_CALIBRATION = 35;
	int EVENT_VERISENSE_PPG_LED_TEST_FAILED = 36;
	int EVENT_VERISENSE_DEBUG_REPLY = 37;
	int EVENT_VERISENSE_PAYLOAD_CRC_ERRORS = 38;
	int EVENT_VERISENSE_FACTORY_TEST_REPORT_TEXT = 39;
	int EVENT_VERISENSE_FACTORY_TEST_REPORT = 40;
	int EVENT_VERISENSE_OPERATION_RESULT = 41;
	/** The NeuroLynQ Span's own (ABI 41). */
	int EVENT_NEUROLYNQ_SPAN_SETTINGS = 43;
	int EVENT_NEUROLYNQ_SPECTRUM = 44;
	int EVENT_NEUROLYNQ_NODE_DATA = 45;
	int EVENT_NEUROLYNQ_NODE_STATUS = 46;
	int EVENT_NEUROLYNQ_RADIO_FRAME = 47;
	int EVENT_NEUROLYNQ_POWER_ON_RESET = 48;
	int EVENT_NEUROLYNQ_SPAN_RESULT = 49;

	/** neurolynq_span_settings's items (ABI 41). */
	int NEUROLYNQ_SPAN_SETTING_CHANNEL = 0;
	int NEUROLYNQ_SPAN_SETTING_GROUP = 1;
	int NEUROLYNQ_SPAN_SETTING_ADDRESS = 2;
	int NEUROLYNQ_SPAN_SETTING_WINDOW_TICKS = 3;

	int DEVICE_HARDWARE_VERSION = 1;
	int DEVICE_FIRMWARE_IDENTIFIER = 2;
	int DEVICE_FIRMWARE_MAJOR = 3;
	int DEVICE_FIRMWARE_MINOR = 4;
	int DEVICE_FIRMWARE_INTERNAL = 5;
	int DEVICE_EXPANSION_BOARD_ID = 6;
	int DEVICE_EXPANSION_BOARD_REVISION = 7;
	int DEVICE_EXPANSION_BOARD_SPECIAL = 8;

	/** sd_companion_path's extension for none: a folder, or a kind whose files have none. */
	int SD_COMPANION_NO_EXTENSION = -1;

	int VERISENSE_RECEIVED_NONE = 0;
	int VERISENSE_RECEIVED_MESSAGE = 1;
	int VERISENSE_RECEIVED_DROPPED = 2;

	/** recorded_answers: what a recorded sensor answers, from its traces; 0 before a trace. */
	int RECORDED_LOGANDSTREAM = 1;
	int RECORDED_DOCK = 2;
	int RECORDED_SMART_DOCK = 3;
	int RECORDED_VERISENSE = 4;

	/** recorded_next_action. */
	int RECORDED_ACTION_NONE = 0;
	int RECORDED_ACTION_SEND = 1;
	int RECORDED_ACTION_CANCEL = 2;
	int RECORDED_ACTION_LOST = 3;
	int RECORDED_ACTION_DROP_AFTER = 4;
	int RECORDED_ACTION_UPDATE_OPENED = 5;
	int RECORDED_ACTION_UPDATE_WRITTEN = 6;
	int RECORDED_ACTION_UPDATE_STATUS = 7;

	/** recorded_set_option. */
	int RECORDED_MIN_REPLY_MS = 1;
	int RECORDED_UPDATE_STALL_ABOVE = 2;
	int RECORDED_UPDATE_BYTE_DELAY_MS = 3;
	int RECORDED_UPDATE_LATE_RESTART = 4;
	int RECORDED_UPDATE_REFUSE_VERIFY = 5;

	/** reconnector_next_action (ABI 33); reconnector_action_values gives each its three values. */
	int RECONNECT_ACTION_NONE = 0;
	int RECONNECT_ACTION_START_ATTEMPT = 1;
	int RECONNECT_ACTION_ABANDON_ATTEMPT = 2;
	int RECONNECT_ACTION_ATTEMPT_FAILED = 3;
	int RECONNECT_ACTION_CLOSE_LATE_LINK = 4;
	int RECONNECT_ACTION_FINISHED = 5;

	/** An ABANDON_ATTEMPT's second value. */
	int RECONNECT_ABANDONED_TIMEOUT = 1;
	int RECONNECT_ABANDONED_CANCELLED = 2;

	/** A FINISHED's second value. */
	int RECONNECT_OUTCOME_CONNECTED = 1;
	int RECONNECT_OUTCOME_CANCELLED = 2;
	int RECONNECT_OUTCOME_GAVE_UP = 3;

	/** plan_stream_resume. */
	int STREAM_RESUME_NONE = 0;
	int STREAM_RESUME_START_STREAMING = 1;
	int STREAM_RESUME_START_STREAMING_AND_LOGGING = 2;

	/** clock_drift_add (ABI 50): what a reading showed; clock_drift_last_step_s gives the step's size. */
	int CLOCK_DRIFT_READING = 1;
	int CLOCK_DRIFT_HOST_STEP = 2;
	int CLOCK_DRIFT_DEVICE_STEP = 3;

	/**
	 * The library, loaded once, and always by its full path: never by name, which would let the
	 * system's search (the working folder, PATH) supply another file of that name. Looked for, in
	 * order: where SHIMMER_HOST_CORE_LIBRARY says (the file, or a directory holding it); each
	 * folder jna.library.path names; the copy this jar carries in JNA's folder for this platform
	 * (e.g. win32-x86-64); and, only when these classes are a checkout's build output rather than a
	 * jar (an IDE), that checkout's release build (target/release). On Android the library is loaded
	 * by name, which its linker looks for only in the app's own library folder and the system's.
	 */
	final class Holder {
		// Before LIB: static fields are set in the order they are written.
		private static final Map<String, Object> OPTIONS = Collections.<String, Object>singletonMap(
				Library.OPTION_STRING_ENCODING, "UTF-8");

		public static final NativeLibrary LIB = load();

		private static NativeLibrary load() {
			NativeLibrary lib = null;
			List<String> tried = new ArrayList<String>();
			String override = System.getenv("SHIMMER_HOST_CORE_LIBRARY");
			if (override != null && !override.isEmpty()) {
				File f = new File(override).getAbsoluteFile();
				lib = loadFrom(f.isDirectory() ? new File(f, fileName()) : f, tried);
			} else if (com.sun.jna.Platform.isAndroid()) {
				try {
					lib = Native.load(LIBRARY, NativeLibrary.class, OPTIONS);
				} catch (UnsatisfiedLinkError e) {
					tried.add("the app's native libraries (" + e.getMessage() + ")");
				}
			} else {
				String path = System.getProperty("jna.library.path");
				if (path != null) {
					for (String dir : path.split(java.util.regex.Pattern.quote(File.pathSeparator))) {
						if (lib == null && !dir.isEmpty()) {
							lib = loadFrom(new File(dir, fileName()).getAbsoluteFile(), tried);
						}
					}
				}
				if (lib == null) {
					lib = loadBundled(tried);
				}
				if (lib == null) {
					File checkout = checkoutBuild();
					if (checkout != null) {
						lib = loadFrom(checkout, tried);
					}
				}
			}
			if (lib == null) {
				throw new UnsatisfiedLinkError("the shimmer-host-core library (" + LIBRARY + ") was not found for "
						+ com.sun.jna.Platform.RESOURCE_PREFIX + ": build it with 'cargo build --release', and set"
						+ " SHIMMER_HOST_CORE_LIBRARY or jna.library.path to target/release, or use a jar that carries"
						+ " it. Tried: " + tried);
			}
			int abi = lib.shimmer_host_core_abi_version();
			if (abi != ABI_VERSION) {
				throw new UnsatisfiedLinkError("the shimmer-host-core library has ABI version " + abi
						+ ", this binding needs " + ABI_VERSION);
			}
			return lib;
		}

		/**
		 * The copy this jar carries, in JNA's folder for this platform: unpacked by JNA when it is in a
		 * jar (a temporary file in JNA's own folder) and loaded by its path. An unpacked copy is marked
		 * as JNA marks its own (a file of its name and ".x"), so that JNA's start-up removes it on a
		 * later run; Windows does not let a library in use be deleted.
		 */
		private static NativeLibrary loadBundled(List<String> tried) {
			File file;
			try {
				file = Native.extractFromResourcePath(LIBRARY, NativeLibrary.class.getClassLoader());
			} catch (java.io.IOException e) {
				tried.add("this jar's " + com.sun.jna.Platform.RESOURCE_PREFIX + " folder (" + e.getMessage() + ")");
				return null;
			}
			NativeLibrary lib = loadFrom(file.getAbsoluteFile(), tried);
			if (file.getName().startsWith("jna") && !file.delete()) {
				try {
					new File(file.getPath() + ".x").createNewFile();
				} catch (java.io.IOException e) {
					// Left for the system's own clean-up of its temporary folder.
				}
			}
			return lib;
		}

		private static NativeLibrary loadFrom(File file, List<String> tried) {
			if (!file.isFile()) {
				tried.add(file + " (no such file)");
				return null;
			}
			try {
				return Native.load(file.getAbsolutePath(), NativeLibrary.class, OPTIONS);
			} catch (UnsatisfiedLinkError e) {
				tried.add(file + " (" + e.getMessage() + ")");
				return null;
			}
		}

		/** The library's file name on this platform, e.g. shimmer_host_core.dll. */
		private static String fileName() {
			return System.mapLibraryName(LIBRARY);
		}

		/**
		 * The release build of the checkout these classes were compiled in (an IDE's output folder,
		 * e.g. bindings/java/bin/main), found by walking up from it to the folder holding the core's
		 * Cargo.toml; null for a jar or if none.
		 */
		private static File checkoutBuild() {
			try {
				File dir = new File(NativeLibrary.class.getProtectionDomain().getCodeSource().getLocation().toURI());
				for (int up = 0; dir != null && dir.isDirectory() && up < 8; up++, dir = dir.getParentFile()) {
					File candidate = new File(dir, "target" + File.separator + "release" + File.separator + fileName());
					if (candidate.isFile() && new File(dir, "Cargo.toml").isFile()) {
						return candidate;
					}
				}
			} catch (Exception | LinkageError e) {
				// No code source (an unusual class loader): nothing to walk up from.
			}
			return null;
		}
	}
}
