/**
 * The core built as WebAssembly: its exports, `WasmCore`, the `Core` over them, and `loadWasm`, the
 * library on it. The package's `/wasm`, apart from what every platform shares, so that an app on an
 * engine without WebAssembly (React Native's Hermes) does not carry it.
 *
 *     const lib = await loadWasm(fetch("shimmer_host_core.wasm"));   // a browser
 *     const lib = await loadWasm(await readFile(path));                 // Node
 */

import { ABI_VERSION, type Core, type Handle } from "./core.ts";
import { HostCore } from "./library.ts";

/** The library on the core built as WebAssembly: `new HostCore(await WasmCore.load(source))`. */
export async function loadWasm(source: WasmSource): Promise<HostCore> {
  return new HostCore(await WasmCore.load(source));
}

type Ptr = number;
/** uint64_t and int64_t arguments and results are BigInts; pointers and 32-bit values are numbers. */
type Time = bigint;

/** The module's exports: the C ABI, one to one. */
export interface Exports {
  readonly memory: WebAssembly.Memory;
  shimmer_host_core_abi_version(): number;
  shimmer_host_core_version(): Ptr;
  shimmer_host_core_buffer_alloc(len: number): Ptr;
  shimmer_host_core_buffer_free(buffer: Ptr, len: number): void;

  shimmer_host_core_logandstream_new(): Handle;
  shimmer_host_core_logandstream_free(p: Handle): void;
  shimmer_host_core_logandstream_connect(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_receive(p: Handle, data: Ptr, len: number, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_tick(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_start_streaming(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_stop_streaming(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_start_data_rate_test(p: Handle, durationMs: number, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_set_sampling_rate(p: Handle, rateHz: number, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_read_battery(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_read_status(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_link_lost(p: Handle, reason: Ptr, mono: Time, wall: Time): number;

  shimmer_host_core_logandstream_state(p: Handle): number;
  shimmer_host_core_logandstream_next_deadline(p: Handle): bigint;
  shimmer_host_core_logandstream_sampling_rate(p: Handle): number;
  shimmer_host_core_logandstream_channel_count(p: Handle): number;
  shimmer_host_core_logandstream_channel_name(p: Handle, i: number): Ptr;
  shimmer_host_core_logandstream_channel_units(p: Handle, i: number): Ptr;
  shimmer_host_core_logandstream_channel_format(p: Handle, i: number): number;

  shimmer_host_core_logandstream_next_write(p: Handle, len: Ptr): Ptr;
  shimmer_host_core_logandstream_next_event(p: Handle): number;
  shimmer_host_core_logandstream_event_state(p: Handle): number;
  shimmer_host_core_logandstream_event_text(p: Handle): Ptr;
  shimmer_host_core_logandstream_event_values(p: Handle, count: Ptr): Ptr;
  shimmer_host_core_logandstream_event_packet(p: Handle, len: Ptr): Ptr;

  shimmer_host_core_logandstream_write_configuration(p: Handle, data: Ptr, len: number, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_configuration(p: Handle, len: Ptr): Ptr;
  shimmer_host_core_logandstream_calibration_dump(p: Handle, len: Ptr): Ptr;
  shimmer_host_core_logandstream_inquiry_response(p: Handle, len: Ptr): Ptr;
  shimmer_host_core_logandstream_inquiry_channel_ids(p: Handle, len: Ptr): Ptr;
  shimmer_host_core_logandstream_status_bytes(p: Handle, len: Ptr): Ptr;
  shimmer_host_core_logandstream_status_pushed(p: Handle): number;
  shimmer_host_core_logandstream_device(p: Handle, item: number): number;

  shimmer_host_core_logandstream_write_exg_registers(p: Handle, data: Ptr, len: number, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_write_calibration_dump(p: Handle, data: Ptr, len: number, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_calibration_dump(p: Handle, len: Ptr): Ptr;
  shimmer_host_core_logandstream_config_rewritten_range_count(p: Handle): number;
  shimmer_host_core_logandstream_config_rewritten_range_start(p: Handle, i: number): number;
  shimmer_host_core_logandstream_config_rewritten_range_length(p: Handle, i: number): number;
  shimmer_host_core_logandstream_config_rewritten_range_mask(p: Handle, i: number): number;
  shimmer_host_core_logandstream_write_calibration(
    p: Handle,
    sensorId: number,
    range: number,
    offset: Ptr,
    sensitivity: Ptr,
    alignment: Ptr,
    mono: Time,
    wall: Time,
  ): number;
  shimmer_host_core_logandstream_read_real_time_clock(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_set_real_time_clock(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_set_real_time_clock_at(p: Handle, atMs: bigint, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_set_auto_clock(p: Handle, on: number): number;
  shimmer_host_core_logandstream_auto_clock(p: Handle): number;
  shimmer_host_core_logandstream_set_keep_alive(p: Handle, on: number): number;
  shimmer_host_core_logandstream_keep_alive(p: Handle): number;
  shimmer_host_core_logandstream_set_stream_keep_alive(p: Handle, on: number): number;
  shimmer_host_core_logandstream_stream_keep_alive(p: Handle): number;
  shimmer_host_core_logandstream_set_first_stream_quiet(p: Handle, on: number): number;
  shimmer_host_core_logandstream_first_stream_quiet(p: Handle): number;
  shimmer_host_core_logandstream_set_sensor_clock_time(p: Handle, on: number): number;
  shimmer_host_core_logandstream_sensor_clock_time(p: Handle): number;
  shimmer_host_core_logandstream_timeline_values(p: Handle, count: Ptr): Ptr;
  shimmer_host_core_logandstream_start_logging(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_stop_logging(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_start_streaming_and_logging(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_stop_streaming_and_logging(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_start_factory_test(p: Handle, suite: number, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_read_bluetooth_module_version(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_toggle_led(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_update_sd_log_config(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_set_crc_mode(p: Handle, mode: number, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_crc_mode(p: Handle): number;
  shimmer_host_core_logandstream_crc_failures(p: Handle): bigint;
  shimmer_host_core_logandstream_set_handshake_crc_mode(p: Handle, mode: number): number;
  shimmer_host_core_logandstream_handshake_crc_mode(p: Handle): number;
  shimmer_host_core_logandstream_update_calibration_dump(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_read_configuration(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_inquire(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_read_calibration_dump(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_write_calibration_dump(p: Handle, data: Ptr, len: number, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_write_running_settings(
    p: Handle,
    rateHz: number,
    sensors: Ptr,
    sensorsLen: number,
    gsrRange: number,
    internalExpPower: number,
    mono: Time,
    wall: Time,
  ): number;
  shimmer_host_core_logandstream_write_expansion_board(
    p: Handle,
    boardId: number,
    revision: number,
    specialRevision: number,
    mono: Time,
    wall: Time,
  ): number;
  shimmer_host_core_logandstream_read_configuration_memory(p: Handle, offset: number, length: number, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_write_configuration_memory(p: Handle, offset: number, data: Ptr, len: number, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_read_expansion_board_memory(p: Handle, offset: number, length: number, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_write_expansion_board_memory(p: Handle, offset: number, data: Ptr, len: number, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_memory_read(p: Handle, len: Ptr): Ptr;
  shimmer_host_core_logandstream_memory_read_values(p: Handle, count: Ptr): Ptr;
  shimmer_host_core_logandstream_configure(p: Handle, data: Ptr, len: number, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_probe_event_channel(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_set_event_stream(p: Handle, enabled: number, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_read_event_channel_status(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_probe_audio(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_read_audio_status(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_event_channel(p: Handle): number;
  shimmer_host_core_logandstream_audio(p: Handle): number;
  shimmer_host_core_logandstream_mac_address(p: Handle): Ptr;
  shimmer_host_core_logandstream_calibration_count(p: Handle): number;
  shimmer_host_core_logandstream_calibration_sensor_id(p: Handle, i: number): number;
  shimmer_host_core_logandstream_calibration_range(p: Handle, i: number): number;
  shimmer_host_core_logandstream_calibration_sensor_key(p: Handle, i: number): Ptr;
  shimmer_host_core_logandstream_calibration_range_label(p: Handle, i: number): Ptr;
  shimmer_host_core_logandstream_calibration_values(p: Handle, i: number, count: Ptr): Ptr;
  shimmer_host_core_logandstream_calibration_warning_count(p: Handle): number;
  shimmer_host_core_logandstream_calibration_warning_key(p: Handle, i: number): Ptr;
  shimmer_host_core_logandstream_calibration_warning(p: Handle, i: number): Ptr;
  shimmer_host_core_logandstream_sd_free_space(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_sd_list_directory(p: Handle, path: Ptr, start: number, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_sd_file_info(p: Handle, path: Ptr, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_sd_delete(p: Handle, path: Ptr, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_sd_download(p: Handle, path: Ptr, offset: bigint, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_sd_abort(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_sd_entry_count(p: Handle): number;
  shimmer_host_core_logandstream_sd_entry_name(p: Handle, i: number): Ptr;
  shimmer_host_core_logandstream_sd_entry_values(p: Handle, i: number, count: Ptr): Ptr;
  shimmer_host_core_logandstream_sd_backup_path(p: Handle, cardPath: Ptr, importStamp: Ptr): Ptr;
  shimmer_host_core_logandstream_sd_companion_kind_count(): number;
  shimmer_host_core_logandstream_sd_companion_kind_name(kind: number): Ptr;
  shimmer_host_core_logandstream_sd_companion_extension_count(kind: number): number;
  shimmer_host_core_logandstream_sd_companion_extension(kind: number, i: number): Ptr;
  shimmer_host_core_logandstream_sd_companion_path(p: Handle, dataPath: Ptr, kind: number, extension: number): Ptr;
  shimmer_host_core_logandstream_sd_data_path_for_companion(p: Handle, path: Ptr): Ptr;
  shimmer_host_core_logandstream_read_names(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_write_names(p: Handle, btClassic: Ptr, ble: Ptr, usbProduct: Ptr, usbManufacturer: Ptr, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_restore_stock_names(p: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_set_reboot_on_disconnect(p: Handle, arm: number, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_names(p: Handle, field: number): Ptr;
  shimmer_host_core_logandstream_names_valid(p: Handle): number;
  shimmer_host_core_logandstream_names_platform(p: Handle): number;
  shimmer_host_core_logandstream_name_limit(p: Handle, field: number): number;
  shimmer_host_core_logandstream_name_problem(p: Handle, field: number, text: Ptr): Ptr;
  shimmer_host_core_logandstream_name_preview(p: Handle, field: number, text: Ptr): Ptr;
  shimmer_host_core_logandstream_stock_name(p: Handle, field: number): Ptr;

  shimmer_host_core_logandstream_config_new_from_device(p: Handle): Handle;
  shimmer_host_core_logandstream_config_new_from_older_device(p: Handle): Handle;
  shimmer_host_core_logandstream_config_new(
    hardware: number,
    firmwareMajor: number,
    firmwareMinor: number,
    firmwareInternal: number,
    boardId: number,
    boardRevision: number,
    boardSpecial: number,
    data: Ptr,
    len: number,
  ): Handle;
  shimmer_host_core_logandstream_config_free(c: Handle): void;
  shimmer_host_core_logandstream_config_bytes(c: Handle, len: Ptr): Ptr;
  shimmer_host_core_logandstream_config_sampling_rate(c: Handle): number;
  shimmer_host_core_logandstream_config_set_sampling_rate(c: Handle, rateHz: number): number;
  shimmer_host_core_logandstream_config_setting_count(c: Handle): number;
  shimmer_host_core_logandstream_config_setting_key(c: Handle, i: number): Ptr;
  shimmer_host_core_logandstream_config_setting_label(c: Handle, i: number): Ptr;
  shimmer_host_core_logandstream_config_setting_is_text(c: Handle, i: number): number;
  shimmer_host_core_logandstream_config_setting_read_only(c: Handle, i: number): Ptr;
  shimmer_host_core_logandstream_config_setting_option_count(c: Handle, i: number): number;
  shimmer_host_core_logandstream_config_setting_option_value(c: Handle, i: number, j: number): bigint;
  shimmer_host_core_logandstream_config_setting_option_label(c: Handle, i: number, j: number): Ptr;
  shimmer_host_core_logandstream_config_get(c: Handle, key: Ptr, value: Ptr): number;
  shimmer_host_core_logandstream_config_set(c: Handle, key: Ptr, value: bigint): number;
  shimmer_host_core_logandstream_config_get_text(c: Handle, key: Ptr): Ptr;
  shimmer_host_core_logandstream_config_set_text(c: Handle, key: Ptr, text: Ptr): number;
  shimmer_host_core_logandstream_config_sensor_count(c: Handle): number;
  shimmer_host_core_logandstream_config_sensor_key(c: Handle, i: number): Ptr;
  shimmer_host_core_logandstream_config_sensor_enabled(c: Handle, key: Ptr): number;
  shimmer_host_core_logandstream_config_sensor_unavailable(c: Handle, key: Ptr): Ptr;
  shimmer_host_core_logandstream_config_exg_mode_count(c: Handle): number;
  shimmer_host_core_logandstream_config_exg_mode_label(c: Handle, i: number): Ptr;
  shimmer_host_core_logandstream_config_exg_mode_sensor(c: Handle, i: number): Ptr;
  shimmer_host_core_logandstream_config_exg_mode(c: Handle): number;
  shimmer_host_core_logandstream_config_set_exg_mode(c: Handle, i: number): number;
  shimmer_host_core_logandstream_config_set_exg_registers(c: Handle, chip: number, data: Ptr, len: number): number;
  shimmer_host_core_logandstream_config_apply_calibration_dump(c: Handle, data: Ptr, len: number): number;
  shimmer_host_core_logandstream_config_set_calibration_for_range(
    c: Handle,
    sensorId: number,
    range: number,
    offset: Ptr,
    sensitivity: Ptr,
    alignment: Ptr,
    calibTimeMs: Time,
  ): number;
  shimmer_host_core_logandstream_config_calibration_dump(c: Handle, len: Ptr): Ptr;
  shimmer_host_core_logandstream_config_rate_row_count(c: Handle): number;
  shimmer_host_core_logandstream_config_rate_row(c: Handle, i: number, sensor: Ptr, hz: Ptr, covers: Ptr): number;
  shimmer_host_core_logandstream_config_setting_gate(c: Handle, key: Ptr): Ptr;
  shimmer_host_core_logandstream_config_set_sensor_enabled(c: Handle, key: Ptr, on: number): number;
  shimmer_host_core_logandstream_config_note_count(c: Handle): number;
  shimmer_host_core_logandstream_config_note(c: Handle, i: number): Ptr;
  shimmer_host_core_logandstream_config_problem_count(c: Handle): number;
  shimmer_host_core_logandstream_config_problem(c: Handle, i: number): Ptr;
  shimmer_host_core_logandstream_config_message(c: Handle): Ptr;
  shimmer_host_core_logandstream_config_set_event_channel(c: Handle, on: number): number;
  shimmer_host_core_logandstream_config_set_audio(c: Handle, on: number): number;
  shimmer_host_core_logandstream_config_apply_firmware_rules(p: Handle, c: Handle): number;
  shimmer_host_core_logandstream_audio_mode_records_speech(value: number): number;
  shimmer_host_core_logandstream_config_board_support(c: Handle): number;
  shimmer_host_core_logandstream_config_button_log_mode_behaviour(c: Handle): number;
  shimmer_host_core_logandstream_sound_level_supported_by_readback(written: number, readBack: number): number;
  shimmer_host_core_logandstream_config_default_text(c: Handle, key: Ptr): Ptr;
  shimmer_host_core_logandstream_config_blank(c: Handle): number;
  shimmer_host_core_logandstream_calibration_codec_new(): Handle;
  shimmer_host_core_logandstream_calibration_codec_free(c: Handle): void;
  shimmer_host_core_logandstream_calibration_codec_parse_dump(c: Handle, data: Ptr, len: number): number;
  shimmer_host_core_logandstream_calibration_codec_start_dump(
    c: Handle,
    hardwareVersion: number,
    firmwareIdentifier: number,
    firmwareMajor: number,
    firmwareMinor: number,
    firmwareInternal: number,
  ): number;
  shimmer_host_core_logandstream_calibration_codec_dump_header(c: Handle, count: Ptr): Ptr;
  shimmer_host_core_logandstream_calibration_codec_record_count(c: Handle): number;
  shimmer_host_core_logandstream_calibration_codec_record_sensor_id(c: Handle, i: number): number;
  shimmer_host_core_logandstream_calibration_codec_record_range(c: Handle, i: number): number;
  shimmer_host_core_logandstream_calibration_codec_record_time(c: Handle, i: number, len: Ptr): Ptr;
  shimmer_host_core_logandstream_calibration_codec_record_bytes(c: Handle, i: number, len: Ptr): Ptr;
  shimmer_host_core_logandstream_calibration_codec_add_record(
    c: Handle,
    sensorId: number,
    range: number,
    time: Ptr,
    timeLen: number,
    data: Ptr,
    len: number,
  ): number;
  shimmer_host_core_logandstream_calibration_codec_dump(c: Handle, len: Ptr): Ptr;
  shimmer_host_core_logandstream_calibration_codec_parse_record(
    c: Handle,
    data: Ptr,
    len: number,
    sensitivityScale: number,
    count: Ptr,
  ): Ptr;
  shimmer_host_core_logandstream_calibration_codec_record(
    c: Handle,
    offset: Ptr,
    sensitivity: Ptr,
    alignment: Ptr,
    sensitivityScale: number,
    len: Ptr,
  ): Ptr;
  shimmer_host_core_logandstream_calibration_codec_default(
    c: Handle,
    imu: number,
    sensorId: number,
    range: number,
    count: Ptr,
  ): Ptr;
  shimmer_host_core_logandstream_default_calibration_ranges(imu: number, sensorId: number): number;
  shimmer_host_core_logandstream_default_calibration_range(imu: number, sensorId: number, range: number): number;
  shimmer_host_core_logandstream_calibration_sensitivity_scale(sensorId: number): number;
  shimmer_host_core_logandstream_calibration_unit(sensorId: number): Ptr;
  shimmer_host_core_logandstream_button_mode_records_presses(raw: number): number;
  shimmer_host_core_logandstream_button_mode_logging(raw: number): number;
  shimmer_host_core_logandstream_join_button_mode(recordsPresses: number, logging: number): number;
  shimmer_host_core_logandstream_can_record_presses_with(logging: number): number;
  shimmer_host_core_logandstream_with_press_recording(raw: number, userButtonEnable: number): number;
  shimmer_host_core_logandstream_button_logging_option_count(): number;
  shimmer_host_core_logandstream_button_logging_option_value(i: number): number;
  shimmer_host_core_logandstream_button_logging_option_label(i: number): Ptr;
  shimmer_host_core_logandstream_sr_board_count(hardware: number): number;
  shimmer_host_core_logandstream_sr_board_id(hardware: number, i: number): number;
  shimmer_host_core_logandstream_sr_board_name(hardware: number, i: number): Ptr;
  shimmer_host_core_logandstream_sr_board_label(hardware: number, i: number): Ptr;

  shimmer_host_core_verisense_new(): Handle;
  shimmer_host_core_verisense_free(m: Handle): void;
  shimmer_host_core_verisense_request(m: Handle, request: number, timeMs: bigint, data: Ptr, len: number): number;
  shimmer_host_core_verisense_build_production_config(
    m: Handle,
    verisenseId: Ptr,
    hardwareMajor: number,
    hardwareMinor: number,
    hardwareInternal: number,
    firmwareMajor: number,
    firmwareMinor: number,
    firmwareInternal: number,
    passkeyId: Ptr,
    passkey: Ptr,
    advertisingNamePrefix: Ptr,
    dfuEnabled: number,
  ): number;
  shimmer_host_core_verisense_request_bytes(m: Handle, len: Ptr): Ptr;
  shimmer_host_core_verisense_receive(m: Handle, data: Ptr, len: number): number;
  shimmer_host_core_verisense_reset(m: Handle): number;
  shimmer_host_core_verisense_next_received(m: Handle): number;
  shimmer_host_core_verisense_received_header(m: Handle): number;
  shimmer_host_core_verisense_received_payload(m: Handle, len: Ptr): Ptr;
  shimmer_host_core_verisense_received_dropped(m: Handle): number;
  shimmer_host_core_verisense_parse_payload(m: Handle, kind: number, data: Ptr, len: number): number;
  shimmer_host_core_verisense_payload_record_count(m: Handle): number;
  shimmer_host_core_verisense_payload_field_count(m: Handle, record: number): number;
  shimmer_host_core_verisense_payload_field_key(m: Handle, record: number, i: number): Ptr;
  shimmer_host_core_verisense_payload_field_number(m: Handle, record: number, i: number): number;
  shimmer_host_core_verisense_payload_field_text(m: Handle, record: number, i: number): Ptr;
  shimmer_host_core_verisense_refusal(m: Handle): Ptr;
  shimmer_host_core_verisense_crc_check(data: Ptr, len: number): number;
  shimmer_host_core_verisense_config_new(
    hardwareMajor: number,
    hardwareMinor: number,
    firmwareMajor: number,
    firmwareMinor: number,
    firmwareInternal: number,
    data: Ptr,
    len: number,
  ): Handle;
  shimmer_host_core_verisense_config_free(c: Handle): void;
  shimmer_host_core_verisense_config_bytes(c: Handle, len: Ptr): Ptr;
  shimmer_host_core_verisense_config_setting_count(c: Handle): number;
  shimmer_host_core_verisense_config_setting_key(c: Handle, i: number): Ptr;
  shimmer_host_core_verisense_config_setting_label(c: Handle, i: number): Ptr;
  shimmer_host_core_verisense_config_setting_option_count(c: Handle, i: number): number;
  shimmer_host_core_verisense_config_setting_option_value(c: Handle, i: number, j: number): bigint;
  shimmer_host_core_verisense_config_setting_option_label(c: Handle, i: number, j: number): Ptr;
  shimmer_host_core_verisense_config_get(c: Handle, key: Ptr, value: Ptr): number;
  shimmer_host_core_verisense_config_set(c: Handle, key: Ptr, value: bigint): number;
  shimmer_host_core_verisense_config_sensor_count(c: Handle): number;
  shimmer_host_core_verisense_config_sensor_key(c: Handle, i: number): Ptr;
  shimmer_host_core_verisense_config_sensor_enabled(c: Handle, key: Ptr): number;
  shimmer_host_core_verisense_config_set_sensor_enabled(c: Handle, key: Ptr, on: number): number;
  shimmer_host_core_verisense_config_note_count(c: Handle): number;
  shimmer_host_core_verisense_config_note(c: Handle, i: number): Ptr;
  shimmer_host_core_verisense_config_refusal(c: Handle): Ptr;
  shimmer_host_core_verisense_config_ppg_needs_algorithm_hub(c: Handle): number;
  shimmer_host_core_verisense_config_issue_count(c: Handle): number;
  shimmer_host_core_verisense_config_issue_key(c: Handle, i: number): Ptr;
  shimmer_host_core_verisense_config_issue(c: Handle, i: number): Ptr;

  shimmer_host_core_verisense_stream_new(config: Handle): Handle;
  shimmer_host_core_verisense_stream_free(s: Handle): void;
  shimmer_host_core_verisense_stream_decode(s: Handle, data: Ptr, len: number): number;
  shimmer_host_core_verisense_stream_block(s: Handle): Handle;
  shimmer_host_core_verisense_stream_refusal(s: Handle): Ptr;
  shimmer_host_core_verisense_files_new(): Handle;
  shimmer_host_core_verisense_files_free(f: Handle): void;
  shimmer_host_core_verisense_files_read(f: Handle, data: Ptr, len: number): number;
  shimmer_host_core_verisense_files_recover_rtc(f: Handle): number;
  shimmer_host_core_verisense_files_count(f: Handle): number;
  shimmer_host_core_verisense_files_payload_count(f: Handle, file: number): number;
  shimmer_host_core_verisense_files_payload_field_count(f: Handle, file: number, payload: number): number;
  shimmer_host_core_verisense_files_payload_field_key(f: Handle, file: number, payload: number, i: number): Ptr;
  shimmer_host_core_verisense_files_payload_field_number(
    f: Handle,
    file: number,
    payload: number,
    i: number,
  ): number;
  shimmer_host_core_verisense_files_payload_field_text(f: Handle, file: number, payload: number, i: number): Ptr;
  shimmer_host_core_verisense_files_block_count(f: Handle, file: number, payload: number): number;
  shimmer_host_core_verisense_files_block(f: Handle, file: number, payload: number, block: number): Handle;
  shimmer_host_core_verisense_files_problem_count(f: Handle, file: number): number;
  shimmer_host_core_verisense_files_problem_field_count(f: Handle, file: number, problem: number): number;
  shimmer_host_core_verisense_files_problem_field_key(f: Handle, file: number, problem: number, i: number): Ptr;
  shimmer_host_core_verisense_files_problem_field_number(
    f: Handle,
    file: number,
    problem: number,
    i: number,
  ): number;
  shimmer_host_core_verisense_files_problem_field_text(f: Handle, file: number, problem: number, i: number): Ptr;
  shimmer_host_core_verisense_block_field_count(b: Handle): number;
  shimmer_host_core_verisense_block_field_key(b: Handle, i: number): Ptr;
  shimmer_host_core_verisense_block_field_number(b: Handle, i: number): number;
  shimmer_host_core_verisense_block_field_text(b: Handle, i: number): Ptr;
  shimmer_host_core_verisense_block_channel_count(b: Handle): number;
  shimmer_host_core_verisense_block_channel_name(b: Handle, i: number): Ptr;
  shimmer_host_core_verisense_block_channel_units(b: Handle, i: number): Ptr;
  shimmer_host_core_verisense_block_channel_has_raw(b: Handle, i: number): number;
  shimmer_host_core_verisense_block_times(b: Handle, count: Ptr): Ptr;
  shimmer_host_core_verisense_block_calibrated(b: Handle, count: Ptr): Ptr;
  shimmer_host_core_verisense_block_raw(b: Handle, count: Ptr): Ptr;

  shimmer_host_core_logandstream_sd_data_file_new(): Handle;
  shimmer_host_core_logandstream_sd_data_file_free(f: Handle): void;
  shimmer_host_core_logandstream_sd_data_file_receive(f: Handle, data: Ptr, len: number): number;
  shimmer_host_core_logandstream_sd_data_file_finish(f: Handle): number;
  shimmer_host_core_logandstream_sd_data_file_sampling_rate(f: Handle): number;
  shimmer_host_core_logandstream_sd_data_file_records(f: Handle): number;
  shimmer_host_core_logandstream_sd_data_file_dropped_records(f: Handle): number;
  shimmer_host_core_logandstream_sd_data_file_channel_count(f: Handle): number;
  shimmer_host_core_logandstream_sd_data_file_channel_name(f: Handle, i: number): Ptr;
  shimmer_host_core_logandstream_sd_data_file_channel_units(f: Handle, i: number): Ptr;
  shimmer_host_core_logandstream_sd_data_file_channel_format(f: Handle, i: number): number;
  shimmer_host_core_logandstream_sd_data_file_next_event(f: Handle): number;
  shimmer_host_core_logandstream_sd_data_file_event_text(f: Handle): Ptr;
  shimmer_host_core_logandstream_sd_data_file_event_values(f: Handle, count: Ptr): Ptr;
  shimmer_host_core_logandstream_sd_data_file_event_packet(f: Handle, len: Ptr): Ptr;
  shimmer_host_core_logandstream_sd_data_file_button_log_mode(f: Handle): number;
  shimmer_host_core_logandstream_sd_data_file_audio_mode(f: Handle): number;
  shimmer_host_core_logandstream_sd_data_file_calibration_warning_count(f: Handle): number;
  shimmer_host_core_logandstream_sd_data_file_calibration_warning_key(f: Handle, i: number): Ptr;
  shimmer_host_core_logandstream_sd_data_file_calibration_warning(f: Handle, i: number): Ptr;

  shimmer_host_core_if820_update_new(image: Ptr, len: number, firstChunk: number): Handle;
  shimmer_host_core_if820_update_free(u: Handle): void;
  shimmer_host_core_if820_update_start(u: Handle, mono: Time): number;
  shimmer_host_core_if820_update_opened(u: Handle, attempt: number, secure: number, mono: Time): number;
  shimmer_host_core_if820_update_open_failed(u: Handle, attempt: number, why: Ptr, transient: number, mono: Time): number;
  shimmer_host_core_if820_update_written(u: Handle, id: number, ok: number, mono: Time): number;
  shimmer_host_core_if820_update_status(u: Handle, status: number, mono: Time): number;
  shimmer_host_core_if820_update_link_lost(u: Handle, mono: Time): number;
  shimmer_host_core_if820_update_cancel(u: Handle, mono: Time): number;
  shimmer_host_core_if820_update_tick(u: Handle, mono: Time): number;
  shimmer_host_core_if820_update_next_deadline(u: Handle): bigint;
  shimmer_host_core_if820_update_next_step(u: Handle): number;
  shimmer_host_core_if820_update_step_values(u: Handle, count: Ptr): Ptr;
  shimmer_host_core_if820_update_step_bytes(u: Handle, len: Ptr): Ptr;
  shimmer_host_core_if820_update_step_text(u: Handle): Ptr;
  shimmer_host_core_if820_unsupported(p: Handle): Ptr;
  shimmer_host_core_if820_unsupported_reason(p: Handle): number;
  shimmer_host_core_if820_crc32(data: Ptr, len: number): number;
  shimmer_host_core_if820_module_version(p: Handle, banner: Ptr): Ptr;
  shimmer_host_core_if820_update_available(banner: Ptr, latest: Ptr): number;
  shimmer_host_core_if820_unsupported_reason_for(p: Handle, testBuild: number): number;
  shimmer_host_core_if820_unsupported_for(p: Handle, testBuild: number): Ptr;
  shimmer_host_core_if820_module_build(p: Handle, banner: Ptr): Ptr;
  shimmer_host_core_if820_update_offered(banner: Ptr, version: Ptr, build: Ptr, replaces: Ptr): number;
  shimmer_host_core_if820_update_installed(banner: Ptr, version: Ptr, build: Ptr): number;
  shimmer_host_core_logandstream_bluetooth_module_label(p: Handle, text: Ptr): Ptr;

  shimmer_host_core_reconnector_new(now: Time): Handle;
  shimmer_host_core_reconnector_new_with_policy(
    initialDelayMs: Time,
    retryDelayMs: Time,
    backoffFactor: number,
    maxDelayMs: Time,
    attemptTimeoutMs: Time,
    settleMs: Time,
    maxAttempts: bigint,
    maxDurationMs: bigint,
    now: Time,
  ): Handle;
  shimmer_host_core_reconnector_free(r: Handle): void;
  shimmer_host_core_reconnector_next_deadline(r: Handle): bigint;
  shimmer_host_core_reconnector_tick(r: Handle, now: Time): number;
  shimmer_host_core_reconnector_attempt_succeeded(r: Handle, attempt: number, now: Time): number;
  shimmer_host_core_reconnector_attempt_failed(r: Handle, attempt: number, now: Time): number;
  shimmer_host_core_reconnector_cancel(r: Handle): number;
  shimmer_host_core_reconnector_next_action(r: Handle): number;
  shimmer_host_core_reconnector_action_values(r: Handle, count: Ptr): Ptr;
  shimmer_host_core_logandstream_plan_stream_resume(
    streamingBefore: number,
    sdLoggingBefore: number,
    streamingAfter: number,
    sdLoggingAfter: number,
  ): number;

  shimmer_host_core_clock_drift_new(): Handle;
  shimmer_host_core_clock_drift_new_with_thresholds(deviceStepS: number, hostStepS: number): Handle;
  shimmer_host_core_clock_drift_free(m: Handle): void;
  shimmer_host_core_clock_drift_add(m: Handle, hostS: number, deviceS: number, roundTripMs: number, monotonicMs: number): number;
  shimmer_host_core_clock_drift_last_step_s(m: Handle): number;
  shimmer_host_core_clock_drift_rebaseline(m: Handle): number;
  shimmer_host_core_clock_drift_reset(m: Handle): number;
  shimmer_host_core_clock_drift_ppm(m: Handle): number;
  shimmer_host_core_clock_drift_elapsed_minutes(m: Handle): number;
  shimmer_host_core_clock_drift_device_steps(m: Handle): number;
  shimmer_host_core_clock_drift_host_steps(m: Handle): number;
  shimmer_host_core_clock_drift_reading_count(m: Handle): number;
  shimmer_host_core_clock_drift_reading(m: Handle, index: number, count: Ptr): Ptr;
  shimmer_host_core_clock_drift_csv_row(m: Handle, index: number): Ptr;
  shimmer_host_core_clock_drift_csv_metadata_row(m: Handle, name: Ptr, value: Ptr): Ptr;

  shimmer_host_core_logandstream_dock_new(): Handle;
  shimmer_host_core_logandstream_dock_free(d: Handle): void;
  shimmer_host_core_logandstream_dock_connect(d: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_dock_receive(d: Handle, data: Ptr, len: number, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_dock_tick(d: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_dock_link_lost(d: Handle, reason: Ptr, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_dock_read_battery(d: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_dock_read_real_time_clock(d: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_dock_set_real_time_clock(d: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_dock_read_configuration(d: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_dock_write_configuration(d: Handle, data: Ptr, len: number, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_dock_set_clock_with_configuration(d: Handle, on: number): number;
  shimmer_host_core_logandstream_dock_clock_with_configuration(d: Handle): number;
  shimmer_host_core_logandstream_dock_read_expansion_board_memory(d: Handle, offset: number, length: number, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_dock_write_expansion_board_memory(
    d: Handle,
    offset: number,
    data: Ptr,
    len: number,
    mono: Time,
    wall: Time,
  ): number;
  shimmer_host_core_logandstream_dock_read_bluetooth_module_version(d: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_dock_bluetooth_module_label(d: Handle, text: Ptr): Ptr;
  shimmer_host_core_logandstream_dock_start_factory_test(d: Handle, suite: number, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_dock_read_clock_set_time(d: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_dock_clock_set_time(d: Handle): number;
  shimmer_host_core_logandstream_dock_write_expansion_board_id(d: Handle, offset: number, data: Ptr, len: number, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_dock_enter_bootloader(d: Handle, seconds: number, mono: Time, wall: Time): number;
  shimmer_host_core_logandstream_dock_write_expansion_board(
    d: Handle,
    boardId: number,
    revision: number,
    specialRevision: number,
    mono: Time,
    wall: Time,
  ): number;
  shimmer_host_core_logandstream_dock_state(d: Handle): number;
  shimmer_host_core_logandstream_dock_next_deadline(d: Handle): bigint;
  shimmer_host_core_logandstream_dock_mac_address(d: Handle): Ptr;
  shimmer_host_core_logandstream_dock_configuration(d: Handle, len: Ptr): Ptr;
  shimmer_host_core_logandstream_dock_device(d: Handle, item: number): number;
  shimmer_host_core_logandstream_config_new_from_dock(d: Handle): Handle;
  shimmer_host_core_logandstream_dock_next_write(d: Handle, len: Ptr): Ptr;
  shimmer_host_core_logandstream_dock_next_event(d: Handle): number;
  shimmer_host_core_logandstream_dock_event_state(d: Handle): number;
  shimmer_host_core_logandstream_dock_event_text(d: Handle): Ptr;
  shimmer_host_core_logandstream_dock_event_values(d: Handle, count: Ptr): Ptr;
  shimmer_host_core_logandstream_dock_event_bytes(d: Handle, len: Ptr): Ptr;
  shimmer_host_core_logandstream_dock_names_unsupported(d: Handle): Ptr;
  shimmer_host_core_logandstream_dock_read_names(d: Handle, data: Ptr, len: number): number;
  shimmer_host_core_logandstream_dock_names(d: Handle, field: number): Ptr;
  shimmer_host_core_logandstream_dock_names_problem(d: Handle): Ptr;
  shimmer_host_core_logandstream_dock_names_platform(d: Handle): number;
  shimmer_host_core_logandstream_dock_build_names(d: Handle, btClassic: Ptr, ble: Ptr, usbProduct: Ptr, usbManufacturer: Ptr, len: Ptr): Ptr;
  shimmer_host_core_logandstream_dock_name_limit(d: Handle, field: number): number;
  shimmer_host_core_logandstream_dock_name_problem(d: Handle, field: number, text: Ptr): Ptr;
  shimmer_host_core_logandstream_dock_name_preview(d: Handle, field: number, text: Ptr): Ptr;
  shimmer_host_core_logandstream_dock_stock_name(d: Handle, field: number): Ptr;
  shimmer_host_core_logandstream_dock_calibration_count(d: Handle): number;
  shimmer_host_core_logandstream_dock_calibration_sensor_id(d: Handle, i: number): number;
  shimmer_host_core_logandstream_dock_calibration_range(d: Handle, i: number): number;
  shimmer_host_core_logandstream_dock_calibration_sensor_key(d: Handle, i: number): Ptr;
  shimmer_host_core_logandstream_dock_calibration_range_label(d: Handle, i: number): Ptr;
  shimmer_host_core_logandstream_dock_calibration_values(d: Handle, i: number, count: Ptr): Ptr;
  shimmer_host_core_logandstream_dock_calibration_warning_count(d: Handle): number;
  shimmer_host_core_logandstream_dock_calibration_warning_key(d: Handle, i: number): Ptr;
  shimmer_host_core_logandstream_dock_calibration_warning(d: Handle, i: number): Ptr;
  shimmer_host_core_logandstream_dock_config_rewritten_range_count(d: Handle): number;
  shimmer_host_core_logandstream_dock_config_rewritten_range_start(d: Handle, i: number): number;
  shimmer_host_core_logandstream_dock_config_rewritten_range_length(d: Handle, i: number): number;
  shimmer_host_core_logandstream_dock_config_rewritten_range_mask(d: Handle, i: number): number;
  shimmer_host_core_smartdock_new(): Handle;
  shimmer_host_core_smartdock_free(b: Handle): void;
  shimmer_host_core_smartdock_connect(b: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_smartdock_receive(b: Handle, data: Ptr, len: number, mono: Time, wall: Time): number;
  shimmer_host_core_smartdock_tick(b: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_smartdock_link_lost(b: Handle, reason: Ptr, mono: Time, wall: Time): number;
  shimmer_host_core_smartdock_read_occupancy(b: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_smartdock_read_active_slot(b: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_smartdock_select_slot(b: Handle, slot: number, access: number, mono: Time, wall: Time): number;
  shimmer_host_core_smartdock_disconnect_all_slots(b: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_smartdock_state(b: Handle): number;
  shimmer_host_core_smartdock_next_deadline(b: Handle): bigint;
  shimmer_host_core_smartdock_base(b: Handle, item: number): number;
  shimmer_host_core_smartdock_slot_count(b: Handle): number;
  shimmer_host_core_smartdock_next_write(b: Handle, len: Ptr): Ptr;
  shimmer_host_core_smartdock_next_event(b: Handle): number;
  shimmer_host_core_smartdock_event_state(b: Handle): number;
  shimmer_host_core_smartdock_event_text(b: Handle): Ptr;
  shimmer_host_core_smartdock_event_values(b: Handle, count: Ptr): Ptr;
  shimmer_host_core_neurolynq_span_new(): Handle;
  shimmer_host_core_neurolynq_span_free(s: Handle): void;
  shimmer_host_core_neurolynq_span_connect(s: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_neurolynq_span_receive(s: Handle, data: Ptr, len: number, mono: Time, wall: Time): number;
  shimmer_host_core_neurolynq_span_tick(s: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_neurolynq_span_link_lost(s: Handle, reason: Ptr, mono: Time, wall: Time): number;
  shimmer_host_core_neurolynq_span_read_settings(s: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_neurolynq_span_write_settings(
    s: Handle,
    channel: number,
    group: number,
    address: number,
    windowTicks: number,
    mono: Time,
    wall: Time,
  ): number;
  shimmer_host_core_neurolynq_span_spectrum_scan(s: Handle, mono: Time, wall: Time): number;
  shimmer_host_core_neurolynq_span_send(s: Handle, destination: number, payload: Ptr, len: number, mono: Time, wall: Time): number;
  shimmer_host_core_neurolynq_span_request_data(s: Handle, destination: number, mono: Time, wall: Time): number;
  shimmer_host_core_neurolynq_span_request_status(s: Handle, destination: number, mono: Time, wall: Time): number;
  shimmer_host_core_neurolynq_span_start_recording(s: Handle, destination: number, session: number, mono: Time, wall: Time): number;
  shimmer_host_core_neurolynq_span_stop_recording(s: Handle, destination: number, mono: Time, wall: Time): number;
  shimmer_host_core_neurolynq_span_stop_all(s: Handle, destination: number, mono: Time, wall: Time): number;
  shimmer_host_core_neurolynq_span_test_command(s: Handle, destination: number, sub: number, led: number, mono: Time, wall: Time): number;
  shimmer_host_core_neurolynq_span_sync(s: Handle, destination: number, mono: Time, wall: Time): number;
  shimmer_host_core_neurolynq_span_set_sweep(s: Handle, windowTicks: number, highestAddress: number): number;
  shimmer_host_core_neurolynq_span_state(s: Handle): number;
  shimmer_host_core_neurolynq_span_next_deadline(s: Handle): bigint;
  shimmer_host_core_neurolynq_span_version(s: Handle, item: number): number;
  shimmer_host_core_neurolynq_span_settings(s: Handle, item: number): number;
  shimmer_host_core_neurolynq_span_next_write(s: Handle, len: Ptr): Ptr;
  shimmer_host_core_neurolynq_span_next_event(s: Handle): number;
  shimmer_host_core_neurolynq_span_event_state(s: Handle): number;
  shimmer_host_core_neurolynq_span_event_text(s: Handle): Ptr;
  shimmer_host_core_neurolynq_span_event_values(s: Handle, count: Ptr): Ptr;
  shimmer_host_core_neurolynq_span_event_bytes(s: Handle, len: Ptr): Ptr;
  shimmer_host_core_neurolynq_node_new(): Handle;
  shimmer_host_core_neurolynq_node_free(n: Handle): void;
  shimmer_host_core_neurolynq_node_connect(n: Handle, monotonicMs: bigint, wallMs: bigint): number;
  shimmer_host_core_neurolynq_node_receive(n: Handle, data: Ptr, len: number, monotonicMs: bigint, wallMs: bigint): number;
  shimmer_host_core_neurolynq_node_tick(n: Handle, monotonicMs: bigint, wallMs: bigint): number;
  shimmer_host_core_neurolynq_node_link_lost(n: Handle, reason: Ptr, monotonicMs: bigint, wallMs: bigint): number;
  shimmer_host_core_neurolynq_node_read_battery(n: Handle, monotonicMs: bigint, wallMs: bigint): number;
  shimmer_host_core_neurolynq_node_read_real_time_clock(n: Handle, monotonicMs: bigint, wallMs: bigint): number;
  shimmer_host_core_neurolynq_node_set_real_time_clock(n: Handle, monotonicMs: bigint, wallMs: bigint): number;
  shimmer_host_core_neurolynq_node_read_clock_set_time(n: Handle, monotonicMs: bigint, wallMs: bigint): number;
  shimmer_host_core_neurolynq_node_read_infomem(n: Handle, offset: number, len: number, monotonicMs: bigint, wallMs: bigint): number;
  shimmer_host_core_neurolynq_node_write_infomem(n: Handle, offset: number, data: Ptr, len: number, monotonicMs: bigint, wallMs: bigint): number;
  shimmer_host_core_neurolynq_node_read_radio_settings(n: Handle, monotonicMs: bigint, wallMs: bigint): number;
  shimmer_host_core_neurolynq_node_read_live_radio_settings(n: Handle, monotonicMs: bigint, wallMs: bigint): number;
  shimmer_host_core_neurolynq_node_write_radio_settings(
    n: Handle,
    channel: number,
    group: number,
    address: number,
    windowTicks: number,
    monotonicMs: bigint, wallMs: bigint,
  ): number;
  shimmer_host_core_neurolynq_node_set_led(n: Handle, state: number, monotonicMs: bigint, wallMs: bigint): number;
  shimmer_host_core_neurolynq_node_enter_bootloader(n: Handle, seconds: number, monotonicMs: bigint, wallMs: bigint): number;
  shimmer_host_core_neurolynq_node_read_storage_info(n: Handle, monotonicMs: bigint, wallMs: bigint): number;
  shimmer_host_core_neurolynq_node_read_storage_session(n: Handle, index: number, monotonicMs: bigint, wallMs: bigint): number;
  shimmer_host_core_neurolynq_node_read_storage_files(n: Handle, handle: number, monotonicMs: bigint, wallMs: bigint): number;
  shimmer_host_core_neurolynq_node_list_storage(n: Handle, monotonicMs: bigint, wallMs: bigint): number;
  shimmer_host_core_neurolynq_node_read_storage_window(
    n: Handle, handle: number, file: number, offset: number, length: number,
    monotonicMs: bigint, wallMs: bigint,
  ): number;
  shimmer_host_core_neurolynq_node_read_storage_file(
    n: Handle, handle: number, file: number, size: number, monotonicMs: bigint, wallMs: bigint,
  ): number;
  shimmer_host_core_neurolynq_node_download_storage(n: Handle, stamp: Ptr, monotonicMs: bigint, wallMs: bigint): number;
  shimmer_host_core_neurolynq_node_erase_storage(n: Handle, scope: number, handle: number, monotonicMs: bigint, wallMs: bigint): number;
  shimmer_host_core_neurolynq_node_format_storage(n: Handle, mode: number, monotonicMs: bigint, wallMs: bigint): number;
  shimmer_host_core_neurolynq_node_state(n: Handle): number;
  shimmer_host_core_neurolynq_node_next_deadline(n: Handle): bigint;
  shimmer_host_core_neurolynq_node_kind(n: Handle): number;
  shimmer_host_core_neurolynq_node_version(n: Handle, item: number): number;
  shimmer_host_core_neurolynq_node_mac(n: Handle): Ptr;
  shimmer_host_core_neurolynq_node_board(n: Handle, item: number): number;
  shimmer_host_core_neurolynq_node_stored_settings(n: Handle, item: number): number;
  shimmer_host_core_neurolynq_node_clock_set_time(n: Handle): bigint;
  shimmer_host_core_neurolynq_node_next_write(n: Handle, len: Ptr): Ptr;
  shimmer_host_core_neurolynq_node_next_event(n: Handle): number;
  shimmer_host_core_neurolynq_node_event_state(n: Handle): number;
  shimmer_host_core_neurolynq_node_event_text(n: Handle): Ptr;
  shimmer_host_core_neurolynq_node_event_values(n: Handle, count: Ptr): Ptr;
  shimmer_host_core_neurolynq_node_event_bytes(n: Handle, len: Ptr): Ptr;
  shimmer_host_core_neurolynq_gq_file_check(data: Ptr, len: number, recordBytes: number, mac: Ptr): Handle;
  shimmer_host_core_neurolynq_gq_file_free(f: Handle): void;
  shimmer_host_core_neurolynq_gq_file_refusal(f: Handle): Ptr;
  shimmer_host_core_neurolynq_gq_file_field_count(f: Handle): number;
  shimmer_host_core_neurolynq_gq_file_field_key(f: Handle, i: number): Ptr;
  shimmer_host_core_neurolynq_gq_file_field_number(f: Handle, i: number): number;
  shimmer_host_core_neurolynq_gq_file_field_text(f: Handle, i: number): Ptr;
  shimmer_host_core_neurolynq_gq_file_problem_count(f: Handle): number;
  shimmer_host_core_neurolynq_gq_file_problem(f: Handle, i: number): Ptr;
  shimmer_host_core_neurolynq_gq_file_record_count(f: Handle): number;
  shimmer_host_core_neurolynq_gq_file_records(f: Handle, column: number, count: Ptr): Ptr;
  shimmer_host_core_neurolynq_node_backup_plan_new(): Handle;
  shimmer_host_core_neurolynq_node_backup_plan_free(p: Handle): void;
  shimmer_host_core_neurolynq_node_backup_plan_add_session(p: Handle, handle: number, dbSession: number, trial: Ptr, session: Ptr): number;
  shimmer_host_core_neurolynq_node_backup_plan_add_file(p: Handle, file: number, size: number): number;
  shimmer_host_core_neurolynq_node_backup_plan_make(p: Handle, mac: Ptr, stamp: Ptr): number;
  shimmer_host_core_neurolynq_node_backup_plan_refusal(p: Handle): Ptr;
  shimmer_host_core_neurolynq_node_backup_plan_mac(p: Handle): Ptr;
  shimmer_host_core_neurolynq_node_backup_plan_stamp(p: Handle): Ptr;
  shimmer_host_core_neurolynq_node_backup_plan_bytes(p: Handle): bigint;
  shimmer_host_core_neurolynq_node_backup_plan_file_count(p: Handle): number;
  shimmer_host_core_neurolynq_node_backup_plan_file_path(p: Handle, i: number): Ptr;
  shimmer_host_core_neurolynq_node_backup_plan_file_session(p: Handle, i: number): number;
  shimmer_host_core_neurolynq_node_backup_plan_file_handle(p: Handle, i: number): number;
  shimmer_host_core_neurolynq_node_backup_plan_file_number(p: Handle, i: number): number;
  shimmer_host_core_neurolynq_node_backup_plan_file_size(p: Handle, i: number): bigint;
  shimmer_host_core_neurolynq_node_backup_plan_verify(p: Handle, i: number, data: Ptr, len: number, mac: Ptr): Ptr;
  shimmer_host_core_neurolynq_node_storage_refusal(state: number, flags: number): Ptr;

  shimmer_host_core_neurolynq_slot_index(address: number): number;
  shimmer_host_core_neurolynq_addresses_collide(a: number, b: number): number;
  shimmer_host_core_neurolynq_window_ms(ticks: number): number;
  shimmer_host_core_neurolynq_window_ticks(windowMs: number): number;
  shimmer_host_core_neurolynq_slot_offset_ms(address: number, windowMs: number): number;
  shimmer_host_core_neurolynq_sweep_duration_ms(addresses: Ptr, len: number, windowMs: number): number;
  shimmer_host_core_neurolynq_max_nodes_per_span(samplingHz: number, windowMs: number): number;
  shimmer_host_core_neurolynq_slot_fit_new(): Handle;
  shimmer_host_core_neurolynq_slot_fit_free(f: Handle): void;
  shimmer_host_core_neurolynq_slot_fit_add(f: Handle, address: number, offsetMs: number): number;
  shimmer_host_core_neurolynq_slot_fit_values(f: Handle, count: Ptr): Ptr;
  shimmer_host_core_neurolynq_channel_value(spectrum: Ptr, channel: number, item: number): number;
  shimmer_host_core_neurolynq_channel_ranked(spectrum: Ptr, allowed: number, metric: number, place: number): number;
  shimmer_host_core_neurolynq_channel_rated(spectrum: Ptr, metric: number): number;
  shimmer_host_core_neurolynq_channel_assigned(spectrum: Ptr, allowed: number, metric: number, span: number): number;
  shimmer_host_core_neurolynq_spectrum_survey_new(samplesToGet: number, percentile: number): Handle;
  shimmer_host_core_neurolynq_spectrum_survey_free(s: Handle): void;
  shimmer_host_core_neurolynq_spectrum_survey_add(s: Handle, spectrum: Ptr): number;
  shimmer_host_core_neurolynq_spectrum_survey_sweeps(s: Handle): number;
  shimmer_host_core_neurolynq_spectrum_survey_complete(s: Handle): number;
  shimmer_host_core_neurolynq_spectrum_survey_progress(s: Handle): number;
  shimmer_host_core_neurolynq_spectrum_survey_reduce(s: Handle, count: Ptr): Ptr;
  shimmer_host_core_neurolynq_trial_plan_new(): Handle;
  shimmer_host_core_neurolynq_trial_plan_free(p: Handle): void;
  shimmer_host_core_neurolynq_trial_plan_set(p: Handle, option: number, value: number): number;
  shimmer_host_core_neurolynq_trial_plan_add_id_in_use(p: Handle, channel: number, id: number): number;
  shimmer_host_core_neurolynq_trial_plan_pair(p: Handle, channels: Ptr, len: number, nodes: number): number;
  shimmer_host_core_neurolynq_trial_plan_plan(
    p: Handle,
    spectrum: Ptr,
    allowed: number,
    metric: number,
    spans: number,
    nodes: number,
  ): number;
  shimmer_host_core_neurolynq_trial_plan_value(p: Handle, item: number): number;
  shimmer_host_core_neurolynq_trial_plan_span(p: Handle, span: number, item: number): number;
  shimmer_host_core_neurolynq_trial_plan_node(p: Handle, node: number, item: number): number;
  shimmer_host_core_neurolynq_trial_plan_node_text(p: Handle, node: number): Ptr;

  shimmer_host_core_neurolynq_usb_port_kind(vendor: number, product: number): number;
  shimmer_host_core_neurolynq_port_probe_new(usbVendor: number, usbProduct: number, timeoutMs: number, nativeFirst: number): Handle;
  shimmer_host_core_neurolynq_port_probe_free(p: Handle): void;
  shimmer_host_core_neurolynq_port_probe_start(p: Handle, mono: Time): number;
  shimmer_host_core_neurolynq_port_probe_receive(p: Handle, data: Ptr, len: number, mono: Time): number;
  shimmer_host_core_neurolynq_port_probe_tick(p: Handle, mono: Time): number;
  shimmer_host_core_neurolynq_port_probe_next_deadline(p: Handle): bigint;
  shimmer_host_core_neurolynq_port_probe_next_write(p: Handle, len: Ptr): Ptr;
  shimmer_host_core_neurolynq_port_probe_role(p: Handle): number;
  shimmer_host_core_neurolynq_port_probe_version(p: Handle, item: number): number;
  shimmer_host_core_neurolynq_port_probe_step_count(p: Handle): number;
  shimmer_host_core_neurolynq_port_probe_step_text(p: Handle, step: number, item: number): Ptr;

  shimmer_host_core_logandstream_sd_session_new(): Handle;
  shimmer_host_core_logandstream_sd_session_free(s: Handle): void;
  shimmer_host_core_logandstream_sd_session_choose_files(s: Handle, names: Ptr): number;
  shimmer_host_core_logandstream_sd_session_file_name(s: Handle, i: number): Ptr;
  shimmer_host_core_logandstream_sd_session_refusal(s: Handle): Ptr;
  shimmer_host_core_logandstream_sd_session_start_file(s: Handle, name: Ptr): number;
  shimmer_host_core_logandstream_sd_session_receive(s: Handle, data: Ptr, len: number): number;
  shimmer_host_core_logandstream_sd_session_finish_file(s: Handle): number;
  shimmer_host_core_logandstream_sd_session_finish(s: Handle): number;
  shimmer_host_core_logandstream_sd_session_sampling_rate(s: Handle): number;
  shimmer_host_core_logandstream_sd_session_records(s: Handle): number;
  shimmer_host_core_logandstream_sd_session_dropped_records(s: Handle): number;
  shimmer_host_core_logandstream_sd_session_channel_count(s: Handle): number;
  shimmer_host_core_logandstream_sd_session_channel_name(s: Handle, i: number): Ptr;
  shimmer_host_core_logandstream_sd_session_channel_units(s: Handle, i: number): Ptr;
  shimmer_host_core_logandstream_sd_session_channel_format(s: Handle, i: number): number;
  shimmer_host_core_logandstream_sd_session_next_event(s: Handle): number;
  shimmer_host_core_logandstream_sd_session_event_text(s: Handle): Ptr;
  shimmer_host_core_logandstream_sd_session_event_values(s: Handle, count: Ptr): Ptr;
  shimmer_host_core_logandstream_sd_session_event_packet(s: Handle, len: Ptr): Ptr;
  shimmer_host_core_logandstream_sd_session_button_log_mode(s: Handle): number;
  shimmer_host_core_logandstream_sd_session_audio_mode(s: Handle): number;

  shimmer_host_core_logandstream_factory_test_report_parse(text: Ptr): Handle;
  shimmer_host_core_factory_test_report_free(r: Handle): void;
  shimmer_host_core_factory_test_report_record_count(r: Handle): number;
  shimmer_host_core_factory_test_report_field_count(r: Handle, record: number): number;
  shimmer_host_core_factory_test_report_field_key(r: Handle, record: number, i: number): Ptr;
  shimmer_host_core_factory_test_report_field_number(r: Handle, record: number, i: number): number;
  shimmer_host_core_factory_test_report_field_text(r: Handle, record: number, i: number): Ptr;
  shimmer_host_core_factory_test_report_failed_count(r: Handle): number;
  shimmer_host_core_factory_test_report_failed_number(r: Handle, i: number): number;
  shimmer_host_core_factory_test_report_failed_test(r: Handle, i: number): Ptr;

  shimmer_host_core_verisense_session_new(): Handle;
  shimmer_host_core_verisense_session_free(s: Handle): void;
  shimmer_host_core_verisense_session_connect(s: Handle, monotonicMs: Time): number;
  shimmer_host_core_verisense_session_receive(s: Handle, data: Ptr, len: number, monotonicMs: Time): number;
  shimmer_host_core_verisense_session_tick(s: Handle, monotonicMs: Time): number;
  shimmer_host_core_verisense_session_link_lost(s: Handle, monotonicMs: Time): number;
  shimmer_host_core_verisense_session_start_streaming(s: Handle, monotonicMs: Time): number;
  shimmer_host_core_verisense_session_stop_streaming(s: Handle, monotonicMs: Time): number;
  shimmer_host_core_verisense_session_write_operational_config(
    s: Handle,
    data: Ptr,
    len: number,
    monotonicMs: Time,
  ): number;
  shimmer_host_core_verisense_session_sync(s: Handle, monotonicMs: Time): number;
  shimmer_host_core_verisense_session_state(s: Handle): number;
  shimmer_host_core_verisense_session_next_deadline(s: Handle): Time;
  shimmer_host_core_verisense_session_production_field_count(s: Handle): number;
  shimmer_host_core_verisense_session_production_field_key(s: Handle, i: number): Ptr;
  shimmer_host_core_verisense_session_production_field_number(s: Handle, i: number): number;
  shimmer_host_core_verisense_session_production_field_text(s: Handle, i: number): Ptr;
  shimmer_host_core_verisense_session_operational(s: Handle, len: Ptr): Ptr;
  shimmer_host_core_verisense_session_next_write(s: Handle, len: Ptr): Ptr;
  shimmer_host_core_verisense_session_write_with_response(s: Handle): number;
  shimmer_host_core_verisense_session_next_event(s: Handle): number;
  shimmer_host_core_verisense_session_event_state(s: Handle): number;
  shimmer_host_core_verisense_session_event_text(s: Handle): Ptr;
  shimmer_host_core_verisense_session_event_values(s: Handle, count: Ptr): Ptr;
  shimmer_host_core_verisense_session_event_bytes(s: Handle, len: Ptr): Ptr;
  shimmer_host_core_verisense_session_read_calibration(s: Handle, mono: Time): number;
  shimmer_host_core_verisense_session_write_calibration(s: Handle, data: Ptr, len: number, mono: Time): number;
  shimmer_host_core_verisense_session_max86xxx_led_test(s: Handle, start: number, mono: Time): number;
  shimmer_host_core_verisense_session_debug_command(
    s: Handle,
    command: number,
    arg0: number,
    arg1: number,
    mono: Time,
  ): number;
  shimmer_host_core_verisense_session_run_factory_test_report(
    s: Handle,
    hardwareMajor: number,
    hardwareMinor: number,
    hardwareInternal: number,
    suite: number,
    quietMs: Time,
    mono: Time,
  ): number;
  shimmer_host_core_verisense_session_query(s: Handle, query: number, timeMs: Time, mono: Time): number;
  shimmer_host_core_verisense_session_stop_factory_test_report(s: Handle, mono: Time): number;
  shimmer_host_core_verisense_session_write_production_config(s: Handle, data: Ptr, len: number, mono: Time): number;
  shimmer_host_core_verisense_session_run_hardware_test(
    s: Handle,
    test: number,
    hardwareMajor: number,
    hardwareMinor: number,
    hardwareInternal: number,
    mono: Time,
  ): number;
  shimmer_host_core_verisense_session_enter_dfu_mode(s: Handle, link: number, mono: Time): number;
  shimmer_host_core_verisense_session_run_throughput_test(s: Handle, durationMs: number, mono: Time): number;
  shimmer_host_core_verisense_session_upload_hub_firmware(
    s: Handle,
    data: Ptr,
    len: number,
    link: number,
    mono: Time,
  ): number;
  shimmer_host_core_verisense_connect_retry_new(retries: number): Handle;
  shimmer_host_core_verisense_connect_retry_free(r: Handle): void;
  shimmer_host_core_verisense_connect_retry_begin(r: Handle): number;
  shimmer_host_core_verisense_connect_retry_cancel(r: Handle): number;
  shimmer_host_core_verisense_connect_retry_failed(r: Handle, cause: number): number;
  shimmer_host_core_verisense_connect_retry_again(r: Handle): number;
  shimmer_host_core_verisense_connect_retry_reason(r: Handle): Ptr;
  shimmer_host_core_verisense_dfu_new(
    transport: number,
    writeSize: number,
    packetGapMs: number,
    init: Ptr,
    initLen: number,
    image: Ptr,
    imageLen: number,
    pingId: number,
    objectAttempts: number,
    requestTimeoutMs: number,
  ): Handle;
  shimmer_host_core_verisense_dfu_new_buttonless(): Handle;
  shimmer_host_core_verisense_dfu_free(d: Handle): void;
  shimmer_host_core_verisense_dfu_start(d: Handle, monotonicMs: Time): number;
  shimmer_host_core_verisense_dfu_received(d: Handle, data: Ptr, len: number, monotonicMs: Time): number;
  shimmer_host_core_verisense_dfu_written(d: Handle, id: number, ok: number, monotonicMs: Time): number;
  shimmer_host_core_verisense_dfu_link_lost(d: Handle, monotonicMs: Time): number;
  shimmer_host_core_verisense_dfu_cancel(d: Handle, monotonicMs: Time): number;
  shimmer_host_core_verisense_dfu_tick(d: Handle, monotonicMs: Time): number;
  shimmer_host_core_verisense_dfu_next_deadline(d: Handle): Time;
  shimmer_host_core_verisense_dfu_write_size(d: Handle): number;
  shimmer_host_core_verisense_dfu_next_step(d: Handle): number;
  shimmer_host_core_verisense_dfu_step_values(d: Handle, count: Ptr): Ptr;
  shimmer_host_core_verisense_dfu_step_bytes(d: Handle, len: Ptr): Ptr;
  shimmer_host_core_verisense_dfu_step_text(d: Handle): Ptr;
  shimmer_host_core_verisense_dfu_attempts_new(stage: number, total: number): Handle;
  shimmer_host_core_verisense_dfu_attempts_free(a: Handle): void;
  shimmer_host_core_verisense_dfu_attempts_total(a: Handle): number;
  shimmer_host_core_verisense_dfu_attempts_attempt(a: Handle): number;
  shimmer_host_core_verisense_dfu_attempts_failed(
    a: Handle,
    complete: number,
    cancelled: number,
    transient: number,
  ): number;
  shimmer_host_core_verisense_dfu_attempts_status(a: Handle): Ptr;
  shimmer_host_core_verisense_usb_dfu_refused(header: number): number;
  shimmer_host_core_verisense_calibration_new(): Handle;
  shimmer_host_core_verisense_calibration_free(c: Handle): void;
  shimmer_host_core_verisense_calibration_parse(c: Handle, data: Ptr, len: number): number;
  shimmer_host_core_verisense_calibration_seed(
    c: Handle,
    hardwareMajor: number,
    hardwareMinor: number,
    firmwareMajor: number,
    firmwareMinor: number,
    firmwareInternal: number,
  ): number;
  shimmer_host_core_verisense_calibration_refusal(c: Handle): Ptr;
  shimmer_host_core_verisense_calibration_bytes(c: Handle, len: Ptr): Ptr;
  shimmer_host_core_verisense_calibration_values(c: Handle, count: Ptr): Ptr;
  shimmer_host_core_verisense_calibration_block_count(c: Handle): number;
  shimmer_host_core_verisense_calibration_block_values(c: Handle, i: number, count: Ptr): Ptr;
  shimmer_host_core_verisense_calibration_block_data(c: Handle, i: number, len: Ptr): Ptr;
  shimmer_host_core_verisense_calibration_imu(c: Handle, sensorId: number, range: number, count: Ptr): Ptr;
  shimmer_host_core_verisense_calibration_crc(data: Ptr, len: number): number;
  shimmer_host_core_verisense_calibration_sensor_count(hardwareMajor: number, hardwareMinor: number): number;
  shimmer_host_core_verisense_calibration_sensor(hardwareMajor: number, hardwareMinor: number, i: number): number;
  shimmer_host_core_verisense_calibration_firmware_has_blob(
    firmwareMajor: number,
    firmwareMinor: number,
    firmwareInternal: number,
  ): number;
  shimmer_host_core_verisense_stream_set_calibration(s: Handle, c: Handle): number;
  shimmer_host_core_verisense_files_set_calibration(f: Handle, c: Handle): number;
  shimmer_host_core_verisense_factory_test_report_parse(text: Ptr): Handle;

  shimmer_host_core_logandstream_event_file_parse(data: Ptr, len: number): Handle;
  shimmer_host_core_logandstream_audio_wav_header_parse(data: Ptr, len: number, fileLength: bigint): Handle;
  shimmer_host_core_logandstream_audio_fingerprint_file_parse(data: Ptr, len: number): Handle;
  shimmer_host_core_file_records_free(r: Handle): void;
  shimmer_host_core_file_records_refusal(r: Handle): Ptr;
  shimmer_host_core_file_records_record_count(r: Handle): number;
  shimmer_host_core_file_records_field_count(r: Handle, record: number): number;
  shimmer_host_core_file_records_field_key(r: Handle, record: number, i: number): Ptr;
  shimmer_host_core_file_records_field_number(r: Handle, record: number, i: number): number;
  shimmer_host_core_file_records_field_text(r: Handle, record: number, i: number): Ptr;

  shimmer_host_core_verisense_pairing_pin(m: Handle, uniqueId: Ptr): Ptr;
  shimmer_host_core_verisense_default_passkey(passkeyId: Ptr): Ptr;
  shimmer_host_core_verisense_advertised_name_part(m: Handle, name: Ptr, part: number): Ptr;
  shimmer_host_core_verisense_build_advertised_name(m: Handle, prefix: Ptr, passkeyId: Ptr, uniqueId: Ptr): Ptr;
  shimmer_host_core_verisense_mac_id_from_name(m: Handle, name: Ptr): Ptr;
  shimmer_host_core_verisense_device_file_tag(m: Handle, idOrName: Ptr): Ptr;
  shimmer_host_core_verisense_binary_file_name(m: Handle, uploadTimeMs: Time, firstPayloadIndex: number): Ptr;
  shimmer_host_core_verisense_calibration_file_name(m: Handle, readTimeMs: Time, calibrationCrc: number): Ptr;
  shimmer_host_core_verisense_parsed_csv_file_name(
    m: Handle,
    startTimeMs: Time,
    dataSource: Ptr,
    firstPayloadIndex: number,
  ): Ptr;
  shimmer_host_core_verisense_sensor_folder(
    m: Handle,
    trialId: Ptr,
    participantId: Ptr,
    sensorUniqueId: Ptr,
    i: number,
  ): Ptr;
  shimmer_host_core_verisense_duplicate_file_name(m: Handle, fileName: Ptr, duplicateIndex: number): Ptr;
  shimmer_host_core_verisense_next_available_file_name(m: Handle, fileName: Ptr, existing: Ptr, len: number): Ptr;
  shimmer_host_core_verisense_charger_status_text(
    hardwareMajor: number,
    hardwareMinor: number,
    hardwareInternal: number,
    statusValue: number,
  ): Ptr;
  shimmer_host_core_verisense_firmware_version_text(m: Handle, major: number, minor: number, internal: number): Ptr;

  shimmer_host_core_recorded_new(): Handle;
  shimmer_host_core_recorded_free(r: Handle): void;
  shimmer_host_core_recorded_add_trace(r: Handle, text: Ptr): number;
  shimmer_host_core_recorded_answers(r: Handle): number;
  shimmer_host_core_recorded_set_option(r: Handle, option: number, value: Time): number;
  shimmer_host_core_recorded_set_version_after_update(r: Handle, text: Ptr): number;
  shimmer_host_core_recorded_open(r: Handle, mono: Time): number;
  shimmer_host_core_recorded_is_open(r: Handle): number;
  shimmer_host_core_recorded_write(r: Handle, data: Ptr, len: number, mono: Time): number;
  shimmer_host_core_recorded_sent(r: Handle, id: number): number;
  shimmer_host_core_recorded_close(r: Handle): number;
  shimmer_host_core_recorded_drop(r: Handle, reason: Ptr): number;
  shimmer_host_core_recorded_hold(r: Handle, prefix: Ptr, len: number): number;
  shimmer_host_core_recorded_held(r: Handle, hold: number): number;
  shimmer_host_core_recorded_release(r: Handle, hold: number, mono: Time): number;
  shimmer_host_core_recorded_fail_next(r: Handle, prefix: Ptr, prefixLen: number, reply: Ptr, replyLen: number): number;
  shimmer_host_core_recorded_push(r: Handle, data: Ptr, len: number, mono: Time): number;
  shimmer_host_core_recorded_update_open(r: Handle, mono: Time): number;
  shimmer_host_core_recorded_update_reconnect(r: Handle, mono: Time): number;
  shimmer_host_core_recorded_update_write(r: Handle, toData: number, data: Ptr, len: number, mono: Time): number;
  shimmer_host_core_recorded_update_close(r: Handle): number;
  shimmer_host_core_recorded_next_action(r: Handle): number;
  shimmer_host_core_recorded_action_id(r: Handle): number;
  shimmer_host_core_recorded_action_after_ms(r: Handle): bigint;
  shimmer_host_core_recorded_action_bytes(r: Handle, len: Ptr): Ptr;
  shimmer_host_core_recorded_action_text(r: Handle): Ptr;
  shimmer_host_core_recorded_action_status(r: Handle): number;
}

/** Where the module comes from: its bytes, a compiled module, or a fetch of the .wasm file. */
export type WasmSource = BufferSource | WebAssembly.Module | Response | PromiseLike<Response>;

const decoder = new TextDecoder();
const encoder = new TextEncoder();

/**
 * The core as WebAssembly, `shimmer_host_core.wasm`: the `Core` a browser, a worker or Node
 * runs. The module needs no imports. Here is all the work with its memory: arguments copied in and
 * freed after, results copied out, strings decoded.
 */
export class WasmCore implements Core {
  private readonly x: Exports;
  /** A uint32_t in the module's memory, for the length out-parameters. */
  private readonly scratch: Ptr;

  private constructor(x: Exports) {
    this.x = x;
    this.scratch = x.shimmer_host_core_buffer_alloc(4);
  }

  /** Loads the module, and checks it has the ABI version this binding is written for. */
  static async load(source: WasmSource): Promise<WasmCore> {
    const resolved = await source;
    let instance: WebAssembly.Instance;
    if (resolved instanceof WebAssembly.Module) {
      instance = await WebAssembly.instantiate(resolved, {});
    } else if (typeof Response !== "undefined" && resolved instanceof Response) {
      if (!resolved.ok) throw new Error(`the module could not be fetched: ${resolved.status} ${resolved.statusText}`);
      instance = (await WebAssembly.instantiate(await resolved.arrayBuffer(), {})).instance;
    } else {
      instance = (await WebAssembly.instantiate(resolved as BufferSource, {})).instance;
    }
    const x = instance.exports as unknown as Exports;
    const abi = x.shimmer_host_core_abi_version();
    if (abi !== ABI_VERSION) {
      throw new Error(`the module has ABI version ${abi}; this binding needs ${ABI_VERSION}`);
    }
    return new WasmCore(x);
  }

  abiVersion(): number {
    return this.x.shimmer_host_core_abi_version();
  }

  version(): string {
    return this.text(this.x.shimmer_host_core_version()) ?? "";
  }

  // --- The protocol ----------------------------------------------------------------------------

  logandstreamNew(): Handle {
    return this.x.shimmer_host_core_logandstream_new();
  }

  logandstreamFree(p: Handle): void {
    this.x.shimmer_host_core_logandstream_free(p);
  }

  logandstreamConnect(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_connect(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamReceive(p: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_logandstream_receive(p, ptr, len, BigInt(monotonicMs), BigInt(wallMs)),
    );
  }

  logandstreamTick(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_tick(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamStartStreaming(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_start_streaming(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamStopStreaming(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_stop_streaming(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamStartDataRateTest(p: Handle, durationMs: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_start_data_rate_test(p, durationMs, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamSetSamplingRate(p: Handle, rateHz: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_set_sampling_rate(p, rateHz, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamReadBattery(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_read_battery(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamReadStatus(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_read_status(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamLinkLost(p: Handle, reason: string, monotonicMs: number, wallMs: number): number {
    return this.withText(reason, (ptr) =>
      this.x.shimmer_host_core_logandstream_link_lost(p, ptr, BigInt(monotonicMs), BigInt(wallMs)),
    );
  }

  logandstreamWriteConfiguration(p: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_logandstream_write_configuration(p, ptr, len, BigInt(monotonicMs), BigInt(wallMs)),
    );
  }

  logandstreamWriteExgRegisters(p: Handle, registers: Uint8Array, monotonicMs: number, wallMs: number): number {
    return this.withBytes(registers, (ptr, len) =>
      this.x.shimmer_host_core_logandstream_write_exg_registers(p, ptr, len, BigInt(monotonicMs), BigInt(wallMs)),
    );
  }

  logandstreamWriteCalibration(
    p: Handle,
    sensorId: number,
    range: number,
    offset: ArrayLike<number>,
    sensitivity: ArrayLike<number>,
    alignment: ArrayLike<number>,
    monotonicMs: number,
    wallMs: number,
  ): number {
    const values = [...Array.from(offset), ...Array.from(sensitivity), ...Array.from(alignment)];
    const [s, a] = [8 * offset.length, 8 * (offset.length + sensitivity.length)];
    return this.withDoubles(values, (ptr) =>
      this.x.shimmer_host_core_logandstream_write_calibration(
        p,
        sensorId,
        range,
        ptr,
        ptr + s,
        ptr + a,
        BigInt(monotonicMs),
        BigInt(wallMs),
      ),
    );
  }

  logandstreamReadRealTimeClock(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_read_real_time_clock(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamSetRealTimeClock(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_set_real_time_clock(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamSetRealTimeClockAt(p: Handle, atMs: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_set_real_time_clock_at(p, BigInt(atMs), BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamSetAutoClock(p: Handle, on: boolean): number {
    return this.x.shimmer_host_core_logandstream_set_auto_clock(p, on ? 1 : 0);
  }

  logandstreamAutoClock(p: Handle): number {
    return this.x.shimmer_host_core_logandstream_auto_clock(p);
  }

  logandstreamSetKeepAlive(p: Handle, on: boolean): number {
    return this.x.shimmer_host_core_logandstream_set_keep_alive(p, on ? 1 : 0);
  }

  logandstreamKeepAlive(p: Handle): number {
    return this.x.shimmer_host_core_logandstream_keep_alive(p);
  }

  logandstreamSetStreamKeepAlive(p: Handle, on: boolean): number {
    return this.x.shimmer_host_core_logandstream_set_stream_keep_alive(p, on ? 1 : 0);
  }

  logandstreamStreamKeepAlive(p: Handle): number {
    return this.x.shimmer_host_core_logandstream_stream_keep_alive(p);
  }

  logandstreamSetFirstStreamQuiet(p: Handle, on: boolean): number {
    return this.x.shimmer_host_core_logandstream_set_first_stream_quiet(p, on ? 1 : 0);
  }

  logandstreamFirstStreamQuiet(p: Handle): number {
    return this.x.shimmer_host_core_logandstream_first_stream_quiet(p);
  }

  logandstreamSetSensorClockTime(p: Handle, on: boolean): number {
    return this.x.shimmer_host_core_logandstream_set_sensor_clock_time(p, on ? 1 : 0);
  }

  logandstreamSensorClockTime(p: Handle): number {
    return this.x.shimmer_host_core_logandstream_sensor_clock_time(p);
  }

  logandstreamTimelineValues(p: Handle): Float64Array {
    return this.doublesOut(this.x.shimmer_host_core_logandstream_timeline_values(p, this.scratch));
  }

  logandstreamStartLogging(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_start_logging(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamStopLogging(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_stop_logging(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamStartStreamingAndLogging(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_start_streaming_and_logging(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamStopStreamingAndLogging(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_stop_streaming_and_logging(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamStartFactoryTest(p: Handle, suite: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_start_factory_test(p, suite, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamReadBluetoothModuleVersion(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_read_bluetooth_module_version(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamToggleLed(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_toggle_led(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamUpdateSdLogConfig(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_update_sd_log_config(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamSetCrcMode(p: Handle, mode: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_set_crc_mode(p, mode, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamCrcMode(p: Handle): number {
    return this.x.shimmer_host_core_logandstream_crc_mode(p);
  }

  logandstreamSetHandshakeCrcMode(p: Handle, mode: number): number {
    return this.x.shimmer_host_core_logandstream_set_handshake_crc_mode(p, mode);
  }

  logandstreamHandshakeCrcMode(p: Handle): number {
    return this.x.shimmer_host_core_logandstream_handshake_crc_mode(p);
  }

  logandstreamWriteExpansionBoard(
    p: Handle,
    boardId: number,
    revision: number,
    specialRevision: number,
    monotonicMs: number,
    wallMs: number,
  ): number {
    return this.x.shimmer_host_core_logandstream_write_expansion_board(
      p,
      boardId,
      revision,
      specialRevision,
      BigInt(monotonicMs),
      BigInt(wallMs),
    );
  }

  logandstreamCrcFailures(p: Handle): number {
    return Number(this.x.shimmer_host_core_logandstream_crc_failures(p));
  }

  logandstreamUpdateCalibrationDump(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_update_calibration_dump(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamReadConfiguration(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_read_configuration(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamInquire(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_inquire(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamReadCalibrationDump(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_read_calibration_dump(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamWriteRunningSettings(
    p: Handle,
    rateHz: number,
    sensors: Uint8Array,
    gsrRange: number,
    internalExpPower: number,
    monotonicMs: number,
    wallMs: number,
  ): number {
    return this.withBytes(sensors, (ptr, len) =>
      this.x.shimmer_host_core_logandstream_write_running_settings(
        p,
        rateHz,
        ptr,
        len,
        gsrRange,
        internalExpPower,
        BigInt(monotonicMs),
        BigInt(wallMs),
      ),
    );
  }

  logandstreamWriteCalibrationDump(p: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_logandstream_write_calibration_dump(p, ptr, len, BigInt(monotonicMs), BigInt(wallMs)),
    );
  }

  logandstreamReadConfigurationMemory(p: Handle, offset: number, length: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_read_configuration_memory(p, offset, length, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamWriteConfigurationMemory(p: Handle, offset: number, data: Uint8Array, monotonicMs: number, wallMs: number): number {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_logandstream_write_configuration_memory(p, offset, ptr, len, BigInt(monotonicMs), BigInt(wallMs)),
    );
  }

  logandstreamReadExpansionBoardMemory(p: Handle, offset: number, length: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_read_expansion_board_memory(p, offset, length, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamWriteExpansionBoardMemory(p: Handle, offset: number, data: Uint8Array, monotonicMs: number, wallMs: number): number {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_logandstream_write_expansion_board_memory(p, offset, ptr, len, BigInt(monotonicMs), BigInt(wallMs)),
    );
  }

  logandstreamMemoryRead(p: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_logandstream_memory_read(p, this.scratch));
  }

  logandstreamMemoryReadValues(p: Handle): Float64Array {
    return this.doublesOut(this.x.shimmer_host_core_logandstream_memory_read_values(p, this.scratch));
  }

  logandstreamConfigure(p: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_logandstream_configure(p, ptr, len, BigInt(monotonicMs), BigInt(wallMs)),
    );
  }

  logandstreamProbeEventChannel(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_probe_event_channel(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamSetEventStream(p: Handle, enabled: boolean, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_set_event_stream(p, enabled ? 1 : 0, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamReadEventChannelStatus(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_read_event_channel_status(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamProbeAudio(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_probe_audio(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamReadAudioStatus(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_read_audio_status(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamEventChannel(p: Handle): number {
    return this.x.shimmer_host_core_logandstream_event_channel(p);
  }

  logandstreamAudio(p: Handle): number {
    return this.x.shimmer_host_core_logandstream_audio(p);
  }

  logandstreamSdFreeSpace(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_sd_free_space(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamSdListDirectory(p: Handle, path: string, start: number, monotonicMs: number, wallMs: number): number {
    return this.withText(path, (ptr) =>
      this.x.shimmer_host_core_logandstream_sd_list_directory(p, ptr, start, BigInt(monotonicMs), BigInt(wallMs)),
    );
  }

  logandstreamSdFileInfo(p: Handle, path: string, monotonicMs: number, wallMs: number): number {
    return this.withText(path, (ptr) =>
      this.x.shimmer_host_core_logandstream_sd_file_info(p, ptr, BigInt(monotonicMs), BigInt(wallMs)),
    );
  }

  logandstreamSdDelete(p: Handle, path: string, monotonicMs: number, wallMs: number): number {
    return this.withText(path, (ptr) =>
      this.x.shimmer_host_core_logandstream_sd_delete(p, ptr, BigInt(monotonicMs), BigInt(wallMs)),
    );
  }

  logandstreamSdDownload(p: Handle, path: string, offset: number, monotonicMs: number, wallMs: number): number {
    return this.withText(path, (ptr) =>
      this.x.shimmer_host_core_logandstream_sd_download(p, ptr, BigInt(offset), BigInt(monotonicMs), BigInt(wallMs)),
    );
  }

  logandstreamSdAbort(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_sd_abort(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamReadNames(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_read_names(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamWriteNames(
    p: Handle,
    btClassic: string,
    ble: string,
    usbProduct: string,
    usbManufacturer: string,
    monotonicMs: number,
    wallMs: number,
  ): number {
    return this.withText(btClassic, (c) =>
      this.withText(ble, (b) =>
        this.withText(usbProduct, (u) =>
          this.withText(usbManufacturer, (m) =>
            this.x.shimmer_host_core_logandstream_write_names(p, c, b, u, m, BigInt(monotonicMs), BigInt(wallMs)),
          ),
        ),
      ),
    );
  }

  logandstreamRestoreStockNames(p: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_restore_stock_names(p, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamSetRebootOnDisconnect(p: Handle, arm: boolean, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_set_reboot_on_disconnect(p, arm ? 1 : 0, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamState(p: Handle): number {
    return this.x.shimmer_host_core_logandstream_state(p);
  }

  logandstreamNextDeadline(p: Handle): number {
    return Number(this.x.shimmer_host_core_logandstream_next_deadline(p));
  }

  logandstreamSamplingRate(p: Handle): number {
    return this.x.shimmer_host_core_logandstream_sampling_rate(p);
  }

  logandstreamChannelCount(p: Handle): number {
    return this.x.shimmer_host_core_logandstream_channel_count(p);
  }

  logandstreamChannelName(p: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_channel_name(p, i));
  }

  logandstreamChannelUnits(p: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_channel_units(p, i));
  }

  logandstreamChannelFormat(p: Handle, i: number): number {
    return this.x.shimmer_host_core_logandstream_channel_format(p, i);
  }

  logandstreamConfiguration(p: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_logandstream_configuration(p, this.scratch));
  }

  logandstreamCalibrationDump(p: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_logandstream_calibration_dump(p, this.scratch));
  }

  logandstreamInquiryResponse(p: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_logandstream_inquiry_response(p, this.scratch));
  }

  logandstreamInquiryChannelIds(p: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_logandstream_inquiry_channel_ids(p, this.scratch));
  }

  logandstreamStatusBytes(p: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_logandstream_status_bytes(p, this.scratch));
  }

  logandstreamStatusPushed(p: Handle): number {
    return this.x.shimmer_host_core_logandstream_status_pushed(p);
  }

  logandstreamConfigRewrittenRangeCount(p: Handle): number {
    return this.x.shimmer_host_core_logandstream_config_rewritten_range_count(p);
  }

  logandstreamConfigRewrittenRangeStart(p: Handle, i: number): number {
    return this.x.shimmer_host_core_logandstream_config_rewritten_range_start(p, i);
  }

  logandstreamConfigRewrittenRangeLength(p: Handle, i: number): number {
    return this.x.shimmer_host_core_logandstream_config_rewritten_range_length(p, i);
  }

  logandstreamConfigRewrittenRangeMask(p: Handle, i: number): number {
    return this.x.shimmer_host_core_logandstream_config_rewritten_range_mask(p, i);
  }

  logandstreamDevice(p: Handle, item: number): number {
    return this.x.shimmer_host_core_logandstream_device(p, item);
  }

  logandstreamMacAddress(p: Handle): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_mac_address(p));
  }

  logandstreamCalibrationCount(p: Handle): number {
    return this.x.shimmer_host_core_logandstream_calibration_count(p);
  }

  logandstreamCalibrationSensorId(p: Handle, i: number): number {
    return this.x.shimmer_host_core_logandstream_calibration_sensor_id(p, i);
  }

  logandstreamCalibrationRange(p: Handle, i: number): number {
    return this.x.shimmer_host_core_logandstream_calibration_range(p, i);
  }

  logandstreamCalibrationSensorKey(p: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_calibration_sensor_key(p, i));
  }

  logandstreamCalibrationRangeLabel(p: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_calibration_range_label(p, i));
  }

  logandstreamCalibrationValues(p: Handle, i: number): Float64Array {
    return this.doublesOut(this.x.shimmer_host_core_logandstream_calibration_values(p, i, this.scratch));
  }

  logandstreamCalibrationWarningCount(p: Handle): number {
    return this.x.shimmer_host_core_logandstream_calibration_warning_count(p);
  }

  logandstreamCalibrationWarningKey(p: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_calibration_warning_key(p, i));
  }

  logandstreamCalibrationWarning(p: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_calibration_warning(p, i));
  }

  logandstreamSdEntryCount(p: Handle): number {
    return this.x.shimmer_host_core_logandstream_sd_entry_count(p);
  }

  logandstreamSdEntryName(p: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_sd_entry_name(p, i));
  }

  logandstreamSdEntryValues(p: Handle, i: number): Float64Array {
    return this.doublesOut(this.x.shimmer_host_core_logandstream_sd_entry_values(p, i, this.scratch));
  }

  logandstreamNames(p: Handle, field: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_names(p, field));
  }

  logandstreamNamesValid(p: Handle): number {
    return this.x.shimmer_host_core_logandstream_names_valid(p);
  }

  logandstreamNamesPlatform(p: Handle): number {
    return this.x.shimmer_host_core_logandstream_names_platform(p);
  }

  logandstreamNameLimit(p: Handle, field: number): number {
    return this.x.shimmer_host_core_logandstream_name_limit(p, field);
  }

  logandstreamNameProblem(p: Handle, field: number, text: string): string | null {
    return this.withText(text, (t) => this.text(this.x.shimmer_host_core_logandstream_name_problem(p, field, t)));
  }

  logandstreamNamePreview(p: Handle, field: number, text: string): string | null {
    return this.withText(text, (t) => this.text(this.x.shimmer_host_core_logandstream_name_preview(p, field, t)));
  }

  logandstreamStockName(p: Handle, field: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_stock_name(p, field));
  }

  logandstreamSdBackupPath(p: Handle, cardPath: string, importStamp: string): string | null {
    return this.withText(cardPath, (card) =>
      this.withText(importStamp, (stamp) => this.text(this.x.shimmer_host_core_logandstream_sd_backup_path(p, card, stamp))),
    );
  }

  logandstreamSdCompanionKindCount(): number {
    return this.x.shimmer_host_core_logandstream_sd_companion_kind_count();
  }

  logandstreamSdCompanionKindName(kind: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_sd_companion_kind_name(kind));
  }

  logandstreamSdCompanionExtensionCount(kind: number): number {
    return this.x.shimmer_host_core_logandstream_sd_companion_extension_count(kind);
  }

  logandstreamSdCompanionExtension(kind: number, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_sd_companion_extension(kind, i));
  }

  logandstreamSdCompanionPath(p: Handle, dataPath: string, kind: number, extension: number): string | null {
    return this.withText(dataPath, (data) =>
      this.text(this.x.shimmer_host_core_logandstream_sd_companion_path(p, data, kind, extension)),
    );
  }

  logandstreamSdDataPathForCompanion(p: Handle, path: string): string | null {
    return this.withText(path, (t) => this.text(this.x.shimmer_host_core_logandstream_sd_data_path_for_companion(p, t)));
  }

  logandstreamNextWrite(p: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_logandstream_next_write(p, this.scratch));
  }

  logandstreamNextEvent(p: Handle): number {
    return this.x.shimmer_host_core_logandstream_next_event(p);
  }

  logandstreamEventState(p: Handle): number {
    return this.x.shimmer_host_core_logandstream_event_state(p);
  }

  logandstreamEventText(p: Handle): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_event_text(p));
  }

  logandstreamEventValues(p: Handle): Float64Array {
    return this.doublesOut(this.x.shimmer_host_core_logandstream_event_values(p, this.scratch));
  }

  logandstreamEventPacket(p: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_logandstream_event_packet(p, this.scratch));
  }

  // --- Configurations --------------------------------------------------------------------------

  logandstreamConfigNewFromDevice(p: Handle): Handle {
    return this.x.shimmer_host_core_logandstream_config_new_from_device(p);
  }

  logandstreamConfigNewFromOlderDevice(p: Handle): Handle {
    return this.x.shimmer_host_core_logandstream_config_new_from_older_device(p);
  }

  logandstreamConfigNew(
    hardware: number,
    firmwareMajor: number,
    firmwareMinor: number,
    firmwareInternal: number,
    boardId: number,
    boardRevision: number,
    boardSpecial: number,
    data: Uint8Array,
  ): Handle {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_logandstream_config_new(
        hardware,
        firmwareMajor,
        firmwareMinor,
        firmwareInternal,
        boardId,
        boardRevision,
        boardSpecial,
        ptr,
        len,
      ),
    );
  }

  logandstreamConfigFree(c: Handle): void {
    this.x.shimmer_host_core_logandstream_config_free(c);
  }

  logandstreamConfigBytes(c: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_logandstream_config_bytes(c, this.scratch));
  }

  logandstreamConfigSamplingRate(c: Handle): number {
    return this.x.shimmer_host_core_logandstream_config_sampling_rate(c);
  }

  logandstreamConfigSetSamplingRate(c: Handle, rateHz: number): number {
    return this.x.shimmer_host_core_logandstream_config_set_sampling_rate(c, rateHz);
  }

  logandstreamConfigSettingCount(c: Handle): number {
    return this.x.shimmer_host_core_logandstream_config_setting_count(c);
  }

  logandstreamConfigSettingKey(c: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_config_setting_key(c, i));
  }

  logandstreamConfigSettingLabel(c: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_config_setting_label(c, i));
  }

  logandstreamConfigSettingIsText(c: Handle, i: number): number {
    return this.x.shimmer_host_core_logandstream_config_setting_is_text(c, i);
  }

  logandstreamConfigSettingReadOnly(c: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_config_setting_read_only(c, i));
  }

  logandstreamConfigSettingOptionCount(c: Handle, i: number): number {
    return this.x.shimmer_host_core_logandstream_config_setting_option_count(c, i);
  }

  logandstreamConfigSettingOptionValue(c: Handle, i: number, j: number): number {
    return Number(this.x.shimmer_host_core_logandstream_config_setting_option_value(c, i, j));
  }

  logandstreamConfigSettingOptionLabel(c: Handle, i: number, j: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_config_setting_option_label(c, i, j));
  }

  logandstreamConfigGet(c: Handle, key: string): [code: number, value: number] {
    return this.withText(key, (k) =>
      this.withBuffer(8, (out) => {
        const code = this.x.shimmer_host_core_logandstream_config_get(c, k, out);
        return [code, Number(new DataView(this.x.memory.buffer).getBigInt64(out, true))];
      }),
    );
  }

  logandstreamConfigSet(c: Handle, key: string, value: number): number {
    return this.withText(key, (k) => this.x.shimmer_host_core_logandstream_config_set(c, k, BigInt(value)));
  }

  logandstreamConfigGetText(c: Handle, key: string): string | null {
    return this.withText(key, (k) => this.text(this.x.shimmer_host_core_logandstream_config_get_text(c, k)));
  }

  logandstreamConfigSetText(c: Handle, key: string, text: string): number {
    return this.withText(key, (k) =>
      this.withText(text, (t) => this.x.shimmer_host_core_logandstream_config_set_text(c, k, t)),
    );
  }

  logandstreamConfigSensorCount(c: Handle): number {
    return this.x.shimmer_host_core_logandstream_config_sensor_count(c);
  }

  logandstreamConfigSensorKey(c: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_config_sensor_key(c, i));
  }

  logandstreamConfigSensorEnabled(c: Handle, key: string): number {
    return this.withText(key, (k) => this.x.shimmer_host_core_logandstream_config_sensor_enabled(c, k));
  }

  logandstreamConfigSetSensorEnabled(c: Handle, key: string, on: boolean): number {
    return this.withText(key, (k) => this.x.shimmer_host_core_logandstream_config_set_sensor_enabled(c, k, on ? 1 : 0));
  }

  logandstreamConfigSensorUnavailable(c: Handle, key: string): string | null {
    return this.withText(key, (k) => this.text(this.x.shimmer_host_core_logandstream_config_sensor_unavailable(c, k)));
  }

  logandstreamConfigExgModeCount(c: Handle): number {
    return this.x.shimmer_host_core_logandstream_config_exg_mode_count(c);
  }

  logandstreamConfigExgModeLabel(c: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_config_exg_mode_label(c, i));
  }

  logandstreamConfigExgModeSensor(c: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_config_exg_mode_sensor(c, i));
  }

  logandstreamConfigExgMode(c: Handle): number {
    return this.x.shimmer_host_core_logandstream_config_exg_mode(c);
  }

  logandstreamConfigSetExgMode(c: Handle, i: number): number {
    return this.x.shimmer_host_core_logandstream_config_set_exg_mode(c, i);
  }

  logandstreamConfigSetExgRegisters(c: Handle, chip: number, registers: Uint8Array): number {
    return this.withBytes(registers, (ptr, len) =>
      this.x.shimmer_host_core_logandstream_config_set_exg_registers(c, chip, ptr, len),
    );
  }

  logandstreamConfigApplyCalibrationDump(c: Handle, data: Uint8Array): number {
    return this.withBytes(data, (ptr, len) => this.x.shimmer_host_core_logandstream_config_apply_calibration_dump(c, ptr, len));
  }

  logandstreamConfigSetCalibrationForRange(
    c: Handle,
    sensorId: number,
    range: number,
    offset: ArrayLike<number>,
    sensitivity: ArrayLike<number>,
    alignment: ArrayLike<number>,
    calibTimeMs: number,
  ): number {
    const values = [...Array.from(offset), ...Array.from(sensitivity), ...Array.from(alignment)];
    const [s, a] = [8 * offset.length, 8 * (offset.length + sensitivity.length)];
    return this.withDoubles(values, (ptr) =>
      this.x.shimmer_host_core_logandstream_config_set_calibration_for_range(
        c,
        sensorId,
        range,
        ptr,
        ptr + s,
        ptr + a,
        BigInt(calibTimeMs),
      ),
    );
  }

  logandstreamConfigCalibrationDump(c: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_logandstream_config_calibration_dump(c, this.scratch));
  }

  logandstreamConfigRateRowCount(c: Handle): number {
    return this.x.shimmer_host_core_logandstream_config_rate_row_count(c);
  }

  logandstreamConfigRateRow(c: Handle, i: number): [code: number, sensor: string | null, hz: number, covers: number] {
    return this.withBuffer(24, (out) => {
      const code = this.x.shimmer_host_core_logandstream_config_rate_row(c, i, out, out + 8, out + 16);
      const view = new DataView(this.x.memory.buffer);
      return [code, this.text(view.getUint32(out, true)), view.getFloat64(out + 8, true), view.getInt32(out + 16, true)];
    });
  }

  logandstreamConfigSettingGate(c: Handle, key: string): string | null {
    return this.withText(key, (k) => this.text(this.x.shimmer_host_core_logandstream_config_setting_gate(c, k)));
  }

  logandstreamConfigNoteCount(c: Handle): number {
    return this.x.shimmer_host_core_logandstream_config_note_count(c);
  }

  logandstreamConfigNote(c: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_config_note(c, i));
  }

  logandstreamConfigProblemCount(c: Handle): number {
    return this.x.shimmer_host_core_logandstream_config_problem_count(c);
  }

  logandstreamConfigProblem(c: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_config_problem(c, i));
  }

  logandstreamConfigMessage(c: Handle): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_config_message(c));
  }

  logandstreamConfigSetEventChannel(c: Handle, on: boolean): number {
    return this.x.shimmer_host_core_logandstream_config_set_event_channel(c, on ? 1 : 0);
  }

  logandstreamConfigSetAudio(c: Handle, on: boolean): number {
    return this.x.shimmer_host_core_logandstream_config_set_audio(c, on ? 1 : 0);
  }

  logandstreamConfigApplyFirmwareRules(p: Handle, c: Handle): number {
    return this.x.shimmer_host_core_logandstream_config_apply_firmware_rules(p, c);
  }

  logandstreamAudioModeRecordsSpeech(value: number): number {
    return this.x.shimmer_host_core_logandstream_audio_mode_records_speech(value);
  }

  logandstreamConfigBoardSupport(c: Handle): number {
    return this.x.shimmer_host_core_logandstream_config_board_support(c);
  }

  logandstreamConfigButtonLogModeBehaviour(c: Handle): number {
    return this.x.shimmer_host_core_logandstream_config_button_log_mode_behaviour(c);
  }

  logandstreamSoundLevelSupportedByReadback(written: number, readBack: number): number {
    return this.x.shimmer_host_core_logandstream_sound_level_supported_by_readback(written, readBack);
  }

  logandstreamConfigDefaultText(c: Handle, key: string): string | null {
    return this.withText(key, (k) => this.text(this.x.shimmer_host_core_logandstream_config_default_text(c, k)));
  }

  logandstreamConfigBlank(c: Handle): number {
    return this.x.shimmer_host_core_logandstream_config_blank(c);
  }

  logandstreamCalibrationCodecNew(): Handle {
    return this.x.shimmer_host_core_logandstream_calibration_codec_new();
  }

  logandstreamCalibrationCodecFree(c: Handle): void {
    this.x.shimmer_host_core_logandstream_calibration_codec_free(c);
  }

  logandstreamCalibrationCodecParseDump(c: Handle, data: Uint8Array): number {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_logandstream_calibration_codec_parse_dump(c, ptr, len),
    );
  }

  logandstreamCalibrationCodecStartDump(
    c: Handle,
    hardwareVersion: number,
    firmwareIdentifier: number,
    firmwareMajor: number,
    firmwareMinor: number,
    firmwareInternal: number,
  ): number {
    return this.x.shimmer_host_core_logandstream_calibration_codec_start_dump(
      c,
      hardwareVersion,
      firmwareIdentifier,
      firmwareMajor,
      firmwareMinor,
      firmwareInternal,
    );
  }

  logandstreamCalibrationCodecDumpHeader(c: Handle): Float64Array {
    return this.doublesOut(this.x.shimmer_host_core_logandstream_calibration_codec_dump_header(c, this.scratch));
  }

  logandstreamCalibrationCodecRecordCount(c: Handle): number {
    return this.x.shimmer_host_core_logandstream_calibration_codec_record_count(c);
  }

  logandstreamCalibrationCodecRecordSensorId(c: Handle, i: number): number {
    return this.x.shimmer_host_core_logandstream_calibration_codec_record_sensor_id(c, i);
  }

  logandstreamCalibrationCodecRecordRange(c: Handle, i: number): number {
    return this.x.shimmer_host_core_logandstream_calibration_codec_record_range(c, i);
  }

  logandstreamCalibrationCodecRecordTime(c: Handle, i: number): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_logandstream_calibration_codec_record_time(c, i, this.scratch));
  }

  logandstreamCalibrationCodecRecordBytes(c: Handle, i: number): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_logandstream_calibration_codec_record_bytes(c, i, this.scratch));
  }

  logandstreamCalibrationCodecAddRecord(
    c: Handle,
    sensorId: number,
    range: number,
    time: Uint8Array,
    data: Uint8Array,
  ): number {
    return this.withBytes(time, (timePtr, timeLen) =>
      this.withBytes(data, (dataPtr, dataLen) =>
        this.x.shimmer_host_core_logandstream_calibration_codec_add_record(
          c,
          sensorId,
          range,
          timePtr,
          timeLen,
          dataPtr,
          dataLen,
        ),
      ),
    );
  }

  logandstreamCalibrationCodecDump(c: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_logandstream_calibration_codec_dump(c, this.scratch));
  }

  logandstreamCalibrationCodecParseRecord(c: Handle, data: Uint8Array, sensitivityScale: number): Float64Array {
    return this.withBytes(data, (ptr, len) =>
      this.doublesOut(
        this.x.shimmer_host_core_logandstream_calibration_codec_parse_record(c, ptr, len, sensitivityScale, this.scratch),
      ),
    );
  }

  logandstreamCalibrationCodecRecord(
    c: Handle,
    offset: ArrayLike<number>,
    sensitivity: ArrayLike<number>,
    alignment: ArrayLike<number>,
    sensitivityScale: number,
  ): Uint8Array<ArrayBuffer> | null {
    const values = [...Array.from(offset), ...Array.from(sensitivity), ...Array.from(alignment)];
    const [s, a] = [8 * offset.length, 8 * (offset.length + sensitivity.length)];
    return this.withDoubles(values, (ptr) =>
      this.bytesOut(
        this.x.shimmer_host_core_logandstream_calibration_codec_record(
          c,
          ptr,
          ptr + s,
          ptr + a,
          sensitivityScale,
          this.scratch,
        ),
      ),
    );
  }

  logandstreamCalibrationCodecDefault(c: Handle, imu: number, sensorId: number, range: number): Float64Array {
    return this.doublesOut(
      this.x.shimmer_host_core_logandstream_calibration_codec_default(c, imu, sensorId, range, this.scratch),
    );
  }

  logandstreamDefaultCalibrationRanges(imu: number, sensorId: number): number {
    return this.x.shimmer_host_core_logandstream_default_calibration_ranges(imu, sensorId) >>> 0;
  }

  logandstreamDefaultCalibrationRange(imu: number, sensorId: number, range: number): number {
    return this.x.shimmer_host_core_logandstream_default_calibration_range(imu, sensorId, range);
  }

  logandstreamCalibrationSensitivityScale(sensorId: number): number {
    return this.x.shimmer_host_core_logandstream_calibration_sensitivity_scale(sensorId);
  }

  logandstreamCalibrationUnit(sensorId: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_calibration_unit(sensorId));
  }

  logandstreamButtonModeRecordsPresses(raw: number): number {
    return this.x.shimmer_host_core_logandstream_button_mode_records_presses(raw);
  }

  logandstreamButtonModeLogging(raw: number): number {
    return this.x.shimmer_host_core_logandstream_button_mode_logging(raw);
  }

  logandstreamJoinButtonMode(recordsPresses: boolean, logging: number): number {
    return this.x.shimmer_host_core_logandstream_join_button_mode(recordsPresses ? 1 : 0, logging);
  }

  logandstreamCanRecordPressesWith(logging: number): number {
    return this.x.shimmer_host_core_logandstream_can_record_presses_with(logging);
  }

  logandstreamWithPressRecording(raw: number, userButtonEnable: boolean): number {
    return this.x.shimmer_host_core_logandstream_with_press_recording(raw, userButtonEnable ? 1 : 0);
  }

  logandstreamButtonLoggingOptionCount(): number {
    return this.x.shimmer_host_core_logandstream_button_logging_option_count();
  }

  logandstreamButtonLoggingOptionValue(i: number): number {
    return this.x.shimmer_host_core_logandstream_button_logging_option_value(i);
  }

  logandstreamButtonLoggingOptionLabel(i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_button_logging_option_label(i));
  }

  logandstreamSrBoardCount(hardware: number): number {
    return this.x.shimmer_host_core_logandstream_sr_board_count(hardware >>> 0);
  }

  logandstreamSrBoardId(hardware: number, i: number): number {
    return this.x.shimmer_host_core_logandstream_sr_board_id(hardware >>> 0, i);
  }

  logandstreamSrBoardName(hardware: number, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_sr_board_name(hardware >>> 0, i));
  }

  logandstreamSrBoardLabel(hardware: number, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_sr_board_label(hardware >>> 0, i));
  }

  // --- A Verisense's messages ------------------------------------------------------------------

  verisenseNew(): Handle {
    return this.x.shimmer_host_core_verisense_new();
  }

  verisenseFree(m: Handle): void {
    this.x.shimmer_host_core_verisense_free(m);
  }

  verisenseRequest(m: Handle, request: number, timeMs: number, data: Uint8Array): number {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_verisense_request(m, request, BigInt(timeMs), ptr, len),
    );
  }

  verisenseBuildProductionConfig(
    m: Handle,
    verisenseId: string,
    hardwareMajor: number,
    hardwareMinor: number,
    hardwareInternal: number,
    firmwareMajor: number,
    firmwareMinor: number,
    firmwareInternal: number,
    passkeyId: string,
    passkey: string,
    advertisingNamePrefix: string,
    dfuEnabled: boolean,
  ): number {
    return this.withText(verisenseId, (id) =>
      this.withText(passkeyId, (keyId) =>
        this.withText(passkey, (key) =>
          this.withText(advertisingNamePrefix, (prefix) =>
            this.x.shimmer_host_core_verisense_build_production_config(
              m,
              id,
              hardwareMajor,
              hardwareMinor,
              hardwareInternal,
              firmwareMajor,
              firmwareMinor,
              firmwareInternal,
              keyId,
              key,
              prefix,
              dfuEnabled ? 1 : 0,
            ),
          ),
        ),
      ),
    );
  }

  verisenseRequestBytes(m: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_verisense_request_bytes(m, this.scratch));
  }

  verisenseReceive(m: Handle, data: Uint8Array): number {
    return this.withBytes(data, (ptr, len) => this.x.shimmer_host_core_verisense_receive(m, ptr, len));
  }

  verisenseReset(m: Handle): number {
    return this.x.shimmer_host_core_verisense_reset(m);
  }

  verisenseNextReceived(m: Handle): number {
    return this.x.shimmer_host_core_verisense_next_received(m);
  }

  verisenseReceivedHeader(m: Handle): number {
    return this.x.shimmer_host_core_verisense_received_header(m);
  }

  verisenseReceivedPayload(m: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_verisense_received_payload(m, this.scratch));
  }

  verisenseReceivedDropped(m: Handle): number {
    return this.x.shimmer_host_core_verisense_received_dropped(m);
  }

  verisenseParsePayload(m: Handle, kind: number, data: Uint8Array): number {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_verisense_parse_payload(m, kind, ptr, len),
    );
  }

  verisensePayloadRecordCount(m: Handle): number {
    return this.x.shimmer_host_core_verisense_payload_record_count(m);
  }

  verisensePayloadFieldCount(m: Handle, record: number): number {
    return this.x.shimmer_host_core_verisense_payload_field_count(m, record);
  }

  verisensePayloadFieldKey(m: Handle, record: number, i: number): string | null {
    return this.text(this.x.shimmer_host_core_verisense_payload_field_key(m, record, i));
  }

  verisensePayloadFieldNumber(m: Handle, record: number, i: number): number {
    return this.x.shimmer_host_core_verisense_payload_field_number(m, record, i);
  }

  verisensePayloadFieldText(m: Handle, record: number, i: number): string | null {
    return this.text(this.x.shimmer_host_core_verisense_payload_field_text(m, record, i));
  }

  verisenseRefusal(m: Handle): string | null {
    return this.text(this.x.shimmer_host_core_verisense_refusal(m));
  }

  verisenseCrcCheck(data: Uint8Array): number {
    return this.withBytes(data, (ptr, len) => this.x.shimmer_host_core_verisense_crc_check(ptr, len));
  }

  // --- A Verisense's operational configuration ------------------------------------------------

  verisenseConfigNew(
    hardwareMajor: number,
    hardwareMinor: number,
    firmwareMajor: number,
    firmwareMinor: number,
    firmwareInternal: number,
    data: Uint8Array,
  ): Handle {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_verisense_config_new(
        hardwareMajor,
        hardwareMinor,
        firmwareMajor,
        firmwareMinor,
        firmwareInternal,
        ptr,
        len,
      ),
    );
  }

  verisenseConfigFree(c: Handle): void {
    this.x.shimmer_host_core_verisense_config_free(c);
  }

  verisenseConfigBytes(c: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_verisense_config_bytes(c, this.scratch));
  }

  verisenseConfigSettingCount(c: Handle): number {
    return this.x.shimmer_host_core_verisense_config_setting_count(c);
  }

  verisenseConfigSettingKey(c: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_verisense_config_setting_key(c, i));
  }

  verisenseConfigSettingLabel(c: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_verisense_config_setting_label(c, i));
  }

  verisenseConfigSettingOptionCount(c: Handle, i: number): number {
    return this.x.shimmer_host_core_verisense_config_setting_option_count(c, i);
  }

  verisenseConfigSettingOptionValue(c: Handle, i: number, j: number): number {
    return Number(this.x.shimmer_host_core_verisense_config_setting_option_value(c, i, j));
  }

  verisenseConfigSettingOptionLabel(c: Handle, i: number, j: number): string | null {
    return this.text(this.x.shimmer_host_core_verisense_config_setting_option_label(c, i, j));
  }

  verisenseConfigGet(c: Handle, key: string): [code: number, value: number] {
    return this.withText(key, (k) =>
      this.withBuffer(8, (out) => {
        const code = this.x.shimmer_host_core_verisense_config_get(c, k, out);
        return [code, Number(new DataView(this.x.memory.buffer).getBigInt64(out, true))];
      }),
    );
  }

  verisenseConfigSet(c: Handle, key: string, value: number): number {
    return this.withText(key, (k) => this.x.shimmer_host_core_verisense_config_set(c, k, BigInt(value)));
  }

  verisenseConfigSensorCount(c: Handle): number {
    return this.x.shimmer_host_core_verisense_config_sensor_count(c);
  }

  verisenseConfigSensorKey(c: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_verisense_config_sensor_key(c, i));
  }

  verisenseConfigSensorEnabled(c: Handle, key: string): number {
    return this.withText(key, (k) => this.x.shimmer_host_core_verisense_config_sensor_enabled(c, k));
  }

  verisenseConfigSetSensorEnabled(c: Handle, key: string, on: boolean): number {
    return this.withText(key, (k) =>
      this.x.shimmer_host_core_verisense_config_set_sensor_enabled(c, k, on ? 1 : 0),
    );
  }

  verisenseConfigNoteCount(c: Handle): number {
    return this.x.shimmer_host_core_verisense_config_note_count(c);
  }

  verisenseConfigNote(c: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_verisense_config_note(c, i));
  }

  verisenseConfigRefusal(c: Handle): string | null {
    return this.text(this.x.shimmer_host_core_verisense_config_refusal(c));
  }

  verisenseConfigPpgNeedsAlgorithmHub(c: Handle): number {
    return this.x.shimmer_host_core_verisense_config_ppg_needs_algorithm_hub(c);
  }

  verisenseConfigIssueCount(c: Handle): number {
    return this.x.shimmer_host_core_verisense_config_issue_count(c);
  }

  verisenseConfigIssueKey(c: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_verisense_config_issue_key(c, i));
  }

  verisenseConfigIssue(c: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_verisense_config_issue(c, i));
  }

  // --- A Verisense's data: its stream, its files, their blocks ------------------------------------

  verisenseStreamNew(config: Handle): Handle {
    return this.x.shimmer_host_core_verisense_stream_new(config);
  }

  verisenseStreamFree(s: Handle): void {
    this.x.shimmer_host_core_verisense_stream_free(s);
  }

  verisenseStreamDecode(s: Handle, data: Uint8Array): number {
    return this.withBytes(data, (ptr, len) => this.x.shimmer_host_core_verisense_stream_decode(s, ptr, len));
  }

  verisenseStreamBlock(s: Handle): Handle {
    return this.x.shimmer_host_core_verisense_stream_block(s);
  }

  verisenseStreamRefusal(s: Handle): string | null {
    return this.text(this.x.shimmer_host_core_verisense_stream_refusal(s));
  }

  verisenseFilesNew(): Handle {
    return this.x.shimmer_host_core_verisense_files_new();
  }

  verisenseFilesFree(f: Handle): void {
    this.x.shimmer_host_core_verisense_files_free(f);
  }

  verisenseFilesRead(f: Handle, data: Uint8Array): number {
    return this.withBytes(data, (ptr, len) => this.x.shimmer_host_core_verisense_files_read(f, ptr, len));
  }

  verisenseFilesRecoverRtc(f: Handle): number {
    return this.x.shimmer_host_core_verisense_files_recover_rtc(f);
  }

  verisenseFilesCount(f: Handle): number {
    return this.x.shimmer_host_core_verisense_files_count(f);
  }

  verisenseFilesPayloadCount(f: Handle, file: number): number {
    return this.x.shimmer_host_core_verisense_files_payload_count(f, file);
  }

  verisenseFilesPayloadFieldCount(f: Handle, file: number, payload: number): number {
    return this.x.shimmer_host_core_verisense_files_payload_field_count(f, file, payload);
  }

  verisenseFilesPayloadFieldKey(f: Handle, file: number, payload: number, i: number): string | null {
    return this.text(this.x.shimmer_host_core_verisense_files_payload_field_key(f, file, payload, i));
  }

  verisenseFilesPayloadFieldNumber(f: Handle, file: number, payload: number, i: number): number {
    return this.x.shimmer_host_core_verisense_files_payload_field_number(f, file, payload, i);
  }

  verisenseFilesPayloadFieldText(f: Handle, file: number, payload: number, i: number): string | null {
    return this.text(this.x.shimmer_host_core_verisense_files_payload_field_text(f, file, payload, i));
  }

  verisenseFilesBlockCount(f: Handle, file: number, payload: number): number {
    return this.x.shimmer_host_core_verisense_files_block_count(f, file, payload);
  }

  verisenseFilesBlock(f: Handle, file: number, payload: number, block: number): Handle {
    return this.x.shimmer_host_core_verisense_files_block(f, file, payload, block);
  }

  verisenseFilesProblemCount(f: Handle, file: number): number {
    return this.x.shimmer_host_core_verisense_files_problem_count(f, file);
  }

  verisenseFilesProblemFieldCount(f: Handle, file: number, problem: number): number {
    return this.x.shimmer_host_core_verisense_files_problem_field_count(f, file, problem);
  }

  verisenseFilesProblemFieldKey(f: Handle, file: number, problem: number, i: number): string | null {
    return this.text(this.x.shimmer_host_core_verisense_files_problem_field_key(f, file, problem, i));
  }

  verisenseFilesProblemFieldNumber(f: Handle, file: number, problem: number, i: number): number {
    return this.x.shimmer_host_core_verisense_files_problem_field_number(f, file, problem, i);
  }

  verisenseFilesProblemFieldText(f: Handle, file: number, problem: number, i: number): string | null {
    return this.text(this.x.shimmer_host_core_verisense_files_problem_field_text(f, file, problem, i));
  }

  verisenseBlockFieldCount(b: Handle): number {
    return this.x.shimmer_host_core_verisense_block_field_count(b);
  }

  verisenseBlockFieldKey(b: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_verisense_block_field_key(b, i));
  }

  verisenseBlockFieldNumber(b: Handle, i: number): number {
    return this.x.shimmer_host_core_verisense_block_field_number(b, i);
  }

  verisenseBlockFieldText(b: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_verisense_block_field_text(b, i));
  }

  verisenseBlockChannelCount(b: Handle): number {
    return this.x.shimmer_host_core_verisense_block_channel_count(b);
  }

  verisenseBlockChannelName(b: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_verisense_block_channel_name(b, i));
  }

  verisenseBlockChannelUnits(b: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_verisense_block_channel_units(b, i));
  }

  verisenseBlockChannelHasRaw(b: Handle, i: number): number {
    return this.x.shimmer_host_core_verisense_block_channel_has_raw(b, i);
  }

  verisenseBlockTimes(b: Handle): Float64Array {
    return this.doublesOut(this.x.shimmer_host_core_verisense_block_times(b, this.scratch));
  }

  verisenseBlockCalibrated(b: Handle): Float64Array {
    return this.doublesOut(this.x.shimmer_host_core_verisense_block_calibrated(b, this.scratch));
  }

  verisenseBlockRaw(b: Handle): Float64Array {
    return this.doublesOut(this.x.shimmer_host_core_verisense_block_raw(b, this.scratch));
  }

  // --- SD data files ---------------------------------------------------------------------------

  logandstreamSdDataFileNew(): Handle {
    return this.x.shimmer_host_core_logandstream_sd_data_file_new();
  }

  logandstreamSdDataFileFree(f: Handle): void {
    this.x.shimmer_host_core_logandstream_sd_data_file_free(f);
  }

  logandstreamSdDataFileReceive(f: Handle, data: Uint8Array): number {
    return this.withBytes(data, (ptr, len) => this.x.shimmer_host_core_logandstream_sd_data_file_receive(f, ptr, len));
  }

  logandstreamSdDataFileFinish(f: Handle): number {
    return this.x.shimmer_host_core_logandstream_sd_data_file_finish(f);
  }

  logandstreamSdDataFileSamplingRate(f: Handle): number {
    return this.x.shimmer_host_core_logandstream_sd_data_file_sampling_rate(f);
  }

  logandstreamSdDataFileRecords(f: Handle): number {
    return this.x.shimmer_host_core_logandstream_sd_data_file_records(f);
  }

  logandstreamSdDataFileDroppedRecords(f: Handle): number {
    return this.x.shimmer_host_core_logandstream_sd_data_file_dropped_records(f);
  }

  logandstreamSdDataFileChannelCount(f: Handle): number {
    return this.x.shimmer_host_core_logandstream_sd_data_file_channel_count(f);
  }

  logandstreamSdDataFileChannelName(f: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_sd_data_file_channel_name(f, i));
  }

  logandstreamSdDataFileChannelUnits(f: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_sd_data_file_channel_units(f, i));
  }

  logandstreamSdDataFileChannelFormat(f: Handle, i: number): number {
    return this.x.shimmer_host_core_logandstream_sd_data_file_channel_format(f, i);
  }

  logandstreamSdDataFileNextEvent(f: Handle): number {
    return this.x.shimmer_host_core_logandstream_sd_data_file_next_event(f);
  }

  logandstreamSdDataFileEventText(f: Handle): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_sd_data_file_event_text(f));
  }

  logandstreamSdDataFileEventValues(f: Handle): Float64Array {
    return this.doublesOut(this.x.shimmer_host_core_logandstream_sd_data_file_event_values(f, this.scratch));
  }

  logandstreamSdDataFileEventPacket(f: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_logandstream_sd_data_file_event_packet(f, this.scratch));
  }

  logandstreamSdDataFileButtonLogMode(f: Handle): number {
    return this.x.shimmer_host_core_logandstream_sd_data_file_button_log_mode(f);
  }

  logandstreamSdDataFileAudioMode(f: Handle): number {
    return this.x.shimmer_host_core_logandstream_sd_data_file_audio_mode(f);
  }

  logandstreamSdDataFileCalibrationWarningCount(f: Handle): number {
    return this.x.shimmer_host_core_logandstream_sd_data_file_calibration_warning_count(f);
  }

  logandstreamSdDataFileCalibrationWarningKey(f: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_sd_data_file_calibration_warning_key(f, i));
  }

  logandstreamSdDataFileCalibrationWarning(f: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_sd_data_file_calibration_warning(f, i));
  }

  if820UpdateNew(image: Uint8Array, firstChunk: number): Handle {
    return this.withBytes(image, (ptr, len) => this.x.shimmer_host_core_if820_update_new(ptr, len, firstChunk));
  }

  if820UpdateFree(u: Handle): void {
    this.x.shimmer_host_core_if820_update_free(u);
  }

  if820UpdateStart(u: Handle, monotonicMs: number): number {
    return this.x.shimmer_host_core_if820_update_start(u, BigInt(monotonicMs));
  }

  if820UpdateOpened(u: Handle, attempt: number, secure: number, monotonicMs: number): number {
    return this.x.shimmer_host_core_if820_update_opened(u, attempt, secure, BigInt(monotonicMs));
  }

  if820UpdateOpenFailed(u: Handle, attempt: number, why: string, transient: number, monotonicMs: number): number {
    return this.withText(why, (w) =>
      this.x.shimmer_host_core_if820_update_open_failed(u, attempt, w, transient, BigInt(monotonicMs)),
    );
  }

  if820UpdateWritten(u: Handle, id: number, ok: number, monotonicMs: number): number {
    return this.x.shimmer_host_core_if820_update_written(u, id, ok, BigInt(monotonicMs));
  }

  if820UpdateStatus(u: Handle, status: number, monotonicMs: number): number {
    return this.x.shimmer_host_core_if820_update_status(u, status, BigInt(monotonicMs));
  }

  if820UpdateLinkLost(u: Handle, monotonicMs: number): number {
    return this.x.shimmer_host_core_if820_update_link_lost(u, BigInt(monotonicMs));
  }

  if820UpdateCancel(u: Handle, monotonicMs: number): number {
    return this.x.shimmer_host_core_if820_update_cancel(u, BigInt(monotonicMs));
  }

  if820UpdateTick(u: Handle, monotonicMs: number): number {
    return this.x.shimmer_host_core_if820_update_tick(u, BigInt(monotonicMs));
  }

  if820UpdateNextDeadline(u: Handle): number {
    return Number(this.x.shimmer_host_core_if820_update_next_deadline(u));
  }

  if820UpdateNextStep(u: Handle): number {
    return this.x.shimmer_host_core_if820_update_next_step(u);
  }

  if820UpdateStepValues(u: Handle): Float64Array {
    const ptr = this.x.shimmer_host_core_if820_update_step_values(u, this.scratch);
    return ptr ? this.doublesOut(ptr) : new Float64Array(0);
  }

  if820UpdateStepBytes(u: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_if820_update_step_bytes(u, this.scratch));
  }

  if820UpdateStepText(u: Handle): string | null {
    return this.text(this.x.shimmer_host_core_if820_update_step_text(u));
  }

  if820Unsupported(p: Handle): string | null {
    return this.text(this.x.shimmer_host_core_if820_unsupported(p));
  }

  if820UnsupportedReason(p: Handle): number {
    return this.x.shimmer_host_core_if820_unsupported_reason(p);
  }

  if820Crc32(data: Uint8Array): number {
    return this.withBytes(data, (ptr, len) => this.x.shimmer_host_core_if820_crc32(ptr, len)) >>> 0;
  }

  if820ModuleVersion(p: Handle, banner: string): string | null {
    return this.withText(banner, (b) => this.text(this.x.shimmer_host_core_if820_module_version(p, b)));
  }

  if820UpdateAvailable(banner: string, latest: string): number {
    return this.withText(banner, (b) =>
      this.withText(latest, (l) => this.x.shimmer_host_core_if820_update_available(b, l)),
    );
  }

  if820UnsupportedReasonFor(p: Handle, testBuild: boolean): number {
    return this.x.shimmer_host_core_if820_unsupported_reason_for(p, testBuild ? 1 : 0);
  }

  if820UnsupportedFor(p: Handle, testBuild: boolean): string | null {
    return this.text(this.x.shimmer_host_core_if820_unsupported_for(p, testBuild ? 1 : 0));
  }

  if820ModuleBuild(p: Handle, banner: string): string | null {
    return this.withText(banner, (b) => this.text(this.x.shimmer_host_core_if820_module_build(p, b)));
  }

  if820UpdateOffered(banner: string, version: string, build: string, replaces: string): number {
    return this.withText(banner, (b) =>
      this.withText(version, (v) =>
        this.withText(build, (u) =>
          this.withText(replaces, (r) => this.x.shimmer_host_core_if820_update_offered(b, v, u, r)),
        ),
      ),
    );
  }

  if820UpdateInstalled(banner: string, version: string, build: string): number {
    return this.withText(banner, (b) =>
      this.withText(version, (v) =>
        this.withText(build, (u) => this.x.shimmer_host_core_if820_update_installed(b, v, u)),
      ),
    );
  }

  logandstreamBluetoothModuleLabel(p: Handle, text: string): string | null {
    return this.withText(text, (t) => this.text(this.x.shimmer_host_core_logandstream_bluetooth_module_label(p, t)));
  }

  // --- Reconnecting after a lost link (ABI 33) ---------------------------------------------------

  reconnectorNew(nowMs: number): Handle {
    return this.x.shimmer_host_core_reconnector_new(BigInt(nowMs));
  }

  reconnectorNewWithPolicy(
    initialDelayMs: number,
    retryDelayMs: number,
    backoffFactor: number,
    maxDelayMs: number,
    attemptTimeoutMs: number,
    settleMs: number,
    maxAttempts: number,
    maxDurationMs: number,
    nowMs: number,
  ): Handle {
    return this.x.shimmer_host_core_reconnector_new_with_policy(
      BigInt(initialDelayMs),
      BigInt(retryDelayMs),
      backoffFactor,
      BigInt(maxDelayMs),
      BigInt(attemptTimeoutMs),
      BigInt(settleMs),
      BigInt(maxAttempts),
      BigInt(maxDurationMs),
      BigInt(nowMs),
    );
  }

  reconnectorFree(r: Handle): void {
    this.x.shimmer_host_core_reconnector_free(r);
  }

  reconnectorNextDeadline(r: Handle): number {
    return Number(this.x.shimmer_host_core_reconnector_next_deadline(r));
  }

  reconnectorTick(r: Handle, nowMs: number): number {
    return this.x.shimmer_host_core_reconnector_tick(r, BigInt(nowMs));
  }

  reconnectorAttemptSucceeded(r: Handle, attempt: number, nowMs: number): number {
    return this.x.shimmer_host_core_reconnector_attempt_succeeded(r, attempt, BigInt(nowMs));
  }

  reconnectorAttemptFailed(r: Handle, attempt: number, nowMs: number): number {
    return this.x.shimmer_host_core_reconnector_attempt_failed(r, attempt, BigInt(nowMs));
  }

  reconnectorCancel(r: Handle): number {
    return this.x.shimmer_host_core_reconnector_cancel(r);
  }

  reconnectorNextAction(r: Handle): number {
    return this.x.shimmer_host_core_reconnector_next_action(r);
  }

  reconnectorActionValues(r: Handle): Float64Array {
    const ptr = this.x.shimmer_host_core_reconnector_action_values(r, this.scratch);
    return ptr ? this.doublesOut(ptr) : new Float64Array(0);
  }

  logandstreamPlanStreamResume(streamingBefore: number, sdLoggingBefore: number, streamingAfter: number, sdLoggingAfter: number): number {
    return this.x.shimmer_host_core_logandstream_plan_stream_resume(streamingBefore, sdLoggingBefore, streamingAfter, sdLoggingAfter);
  }

  // --- The clock drift (ABI 50) ----------------------------------------------------------------

  clockDriftNew(): Handle {
    return this.x.shimmer_host_core_clock_drift_new();
  }

  clockDriftNewWithThresholds(deviceStepS: number, hostStepS: number): Handle {
    return this.x.shimmer_host_core_clock_drift_new_with_thresholds(deviceStepS, hostStepS);
  }

  clockDriftFree(m: Handle): void {
    this.x.shimmer_host_core_clock_drift_free(m);
  }

  clockDriftAdd(m: Handle, hostS: number, deviceS: number, roundTripMs: number, monotonicMs: number): number {
    return this.x.shimmer_host_core_clock_drift_add(m, hostS, deviceS, roundTripMs, monotonicMs);
  }

  clockDriftLastStepS(m: Handle): number {
    return this.x.shimmer_host_core_clock_drift_last_step_s(m);
  }

  clockDriftRebaseline(m: Handle): number {
    return this.x.shimmer_host_core_clock_drift_rebaseline(m);
  }

  clockDriftReset(m: Handle): number {
    return this.x.shimmer_host_core_clock_drift_reset(m);
  }

  clockDriftPpm(m: Handle): number {
    return this.x.shimmer_host_core_clock_drift_ppm(m);
  }

  clockDriftElapsedMinutes(m: Handle): number {
    return this.x.shimmer_host_core_clock_drift_elapsed_minutes(m);
  }

  clockDriftDeviceSteps(m: Handle): number {
    return this.x.shimmer_host_core_clock_drift_device_steps(m) >>> 0;
  }

  clockDriftHostSteps(m: Handle): number {
    return this.x.shimmer_host_core_clock_drift_host_steps(m) >>> 0;
  }

  clockDriftReadingCount(m: Handle): number {
    return this.x.shimmer_host_core_clock_drift_reading_count(m) >>> 0;
  }

  clockDriftReading(m: Handle, index: number): Float64Array {
    const ptr = this.x.shimmer_host_core_clock_drift_reading(m, index, this.scratch);
    return ptr ? this.doublesOut(ptr) : new Float64Array(0);
  }

  clockDriftCsvRow(m: Handle, index: number): string | null {
    return this.text(this.x.shimmer_host_core_clock_drift_csv_row(m, index));
  }

  clockDriftCsvMetadataRow(m: Handle, name: string, value: string): string | null {
    return this.withText(name, (n) =>
      this.withText(value, (v) => this.text(this.x.shimmer_host_core_clock_drift_csv_metadata_row(m, n, v))),
    );
  }

  // --- The dock protocol -----------------------------------------------------------------------

  logandstreamDockNew(): Handle {
    return this.x.shimmer_host_core_logandstream_dock_new();
  }

  logandstreamDockFree(d: Handle): void {
    this.x.shimmer_host_core_logandstream_dock_free(d);
  }

  logandstreamDockConnect(d: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_dock_connect(d, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamDockReceive(d: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_logandstream_dock_receive(d, ptr, len, BigInt(monotonicMs), BigInt(wallMs)),
    );
  }

  logandstreamDockTick(d: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_dock_tick(d, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamDockLinkLost(d: Handle, reason: string, monotonicMs: number, wallMs: number): number {
    return this.withText(reason, (r) =>
      this.x.shimmer_host_core_logandstream_dock_link_lost(d, r, BigInt(monotonicMs), BigInt(wallMs)),
    );
  }

  logandstreamDockReadBattery(d: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_dock_read_battery(d, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamDockReadRealTimeClock(d: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_dock_read_real_time_clock(d, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamDockSetRealTimeClock(d: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_dock_set_real_time_clock(d, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamDockReadConfiguration(d: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_dock_read_configuration(d, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamDockWriteConfiguration(d: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_logandstream_dock_write_configuration(d, ptr, len, BigInt(monotonicMs), BigInt(wallMs)),
    );
  }

  logandstreamDockSetClockWithConfiguration(d: Handle, on: boolean): number {
    return this.x.shimmer_host_core_logandstream_dock_set_clock_with_configuration(d, on ? 1 : 0);
  }

  logandstreamDockClockWithConfiguration(d: Handle): number {
    return this.x.shimmer_host_core_logandstream_dock_clock_with_configuration(d);
  }

  logandstreamDockReadExpansionBoardMemory(d: Handle, offset: number, length: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_dock_read_expansion_board_memory(
      d,
      offset,
      length,
      BigInt(monotonicMs),
      BigInt(wallMs),
    );
  }

  logandstreamDockWriteExpansionBoardMemory(d: Handle, offset: number, data: Uint8Array, monotonicMs: number, wallMs: number): number {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_logandstream_dock_write_expansion_board_memory(d, offset, ptr, len, BigInt(monotonicMs), BigInt(wallMs)),
    );
  }

  logandstreamDockReadBluetoothModuleVersion(d: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_dock_read_bluetooth_module_version(d, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamDockBluetoothModuleLabel(d: Handle, text: string): string | null {
    return this.withText(text, (t) =>
      this.text(this.x.shimmer_host_core_logandstream_dock_bluetooth_module_label(d, t)),
    );
  }

  logandstreamDockStartFactoryTest(d: Handle, suite: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_dock_start_factory_test(d, suite, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamDockReadClockSetTime(d: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_dock_read_clock_set_time(d, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamDockClockSetTime(d: Handle): number {
    return this.x.shimmer_host_core_logandstream_dock_clock_set_time(d);
  }

  logandstreamDockWriteExpansionBoardId(d: Handle, offset: number, data: Uint8Array, monotonicMs: number, wallMs: number): number {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_logandstream_dock_write_expansion_board_id(d, offset, ptr, len, BigInt(monotonicMs), BigInt(wallMs)),
    );
  }

  logandstreamDockEnterBootloader(d: Handle, seconds: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_logandstream_dock_enter_bootloader(d, seconds, BigInt(monotonicMs), BigInt(wallMs));
  }

  logandstreamDockWriteExpansionBoard(
    d: Handle,
    boardId: number,
    revision: number,
    specialRevision: number,
    monotonicMs: number,
    wallMs: number,
  ): number {
    return this.x.shimmer_host_core_logandstream_dock_write_expansion_board(
      d,
      boardId,
      revision,
      specialRevision,
      BigInt(monotonicMs),
      BigInt(wallMs),
    );
  }

  logandstreamDockState(d: Handle): number {
    return this.x.shimmer_host_core_logandstream_dock_state(d);
  }

  logandstreamDockNextDeadline(d: Handle): number {
    return Number(this.x.shimmer_host_core_logandstream_dock_next_deadline(d));
  }

  logandstreamDockMacAddress(d: Handle): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_dock_mac_address(d));
  }

  logandstreamDockConfiguration(d: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_logandstream_dock_configuration(d, this.scratch));
  }

  logandstreamDockDevice(d: Handle, item: number): number {
    return this.x.shimmer_host_core_logandstream_dock_device(d, item);
  }

  logandstreamConfigNewFromDock(d: Handle): Handle {
    return this.x.shimmer_host_core_logandstream_config_new_from_dock(d);
  }

  logandstreamDockCalibrationCount(d: Handle): number {
    return this.x.shimmer_host_core_logandstream_dock_calibration_count(d);
  }

  logandstreamDockCalibrationSensorId(d: Handle, i: number): number {
    return this.x.shimmer_host_core_logandstream_dock_calibration_sensor_id(d, i);
  }

  logandstreamDockCalibrationRange(d: Handle, i: number): number {
    return this.x.shimmer_host_core_logandstream_dock_calibration_range(d, i);
  }

  logandstreamDockCalibrationSensorKey(d: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_dock_calibration_sensor_key(d, i));
  }

  logandstreamDockCalibrationRangeLabel(d: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_dock_calibration_range_label(d, i));
  }

  logandstreamDockCalibrationValues(d: Handle, i: number): Float64Array {
    return this.doublesOut(this.x.shimmer_host_core_logandstream_dock_calibration_values(d, i, this.scratch));
  }

  logandstreamDockCalibrationWarningCount(d: Handle): number {
    return this.x.shimmer_host_core_logandstream_dock_calibration_warning_count(d);
  }

  logandstreamDockCalibrationWarningKey(d: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_dock_calibration_warning_key(d, i));
  }

  logandstreamDockCalibrationWarning(d: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_dock_calibration_warning(d, i));
  }

  logandstreamDockConfigRewrittenRangeCount(d: Handle): number {
    return this.x.shimmer_host_core_logandstream_dock_config_rewritten_range_count(d);
  }

  logandstreamDockConfigRewrittenRangeStart(d: Handle, i: number): number {
    return this.x.shimmer_host_core_logandstream_dock_config_rewritten_range_start(d, i);
  }

  logandstreamDockConfigRewrittenRangeLength(d: Handle, i: number): number {
    return this.x.shimmer_host_core_logandstream_dock_config_rewritten_range_length(d, i);
  }

  logandstreamDockConfigRewrittenRangeMask(d: Handle, i: number): number {
    return this.x.shimmer_host_core_logandstream_dock_config_rewritten_range_mask(d, i);
  }

  logandstreamDockNextWrite(d: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_logandstream_dock_next_write(d, this.scratch));
  }

  logandstreamDockNextEvent(d: Handle): number {
    return this.x.shimmer_host_core_logandstream_dock_next_event(d);
  }

  logandstreamDockEventState(d: Handle): number {
    return this.x.shimmer_host_core_logandstream_dock_event_state(d);
  }

  logandstreamDockEventText(d: Handle): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_dock_event_text(d));
  }

  logandstreamDockEventValues(d: Handle): Float64Array {
    const ptr = this.x.shimmer_host_core_logandstream_dock_event_values(d, this.scratch);
    return ptr ? this.doublesOut(ptr) : new Float64Array(0);
  }

  logandstreamDockEventBytes(d: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_logandstream_dock_event_bytes(d, this.scratch));
  }

  logandstreamDockNamesUnsupported(d: Handle): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_dock_names_unsupported(d));
  }

  logandstreamDockReadNames(d: Handle, record: Uint8Array): number {
    return this.withBytes(record, (ptr, len) => this.x.shimmer_host_core_logandstream_dock_read_names(d, ptr, len));
  }

  logandstreamDockNames(d: Handle, field: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_dock_names(d, field));
  }

  logandstreamDockNamesProblem(d: Handle): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_dock_names_problem(d));
  }

  logandstreamDockNamesPlatform(d: Handle): number {
    return this.x.shimmer_host_core_logandstream_dock_names_platform(d);
  }

  logandstreamDockBuildNames(
    d: Handle,
    btClassic: string,
    ble: string,
    usbProduct: string,
    usbManufacturer: string,
  ): Uint8Array<ArrayBuffer> | null {
    return this.withText(btClassic, (c) =>
      this.withText(ble, (b) =>
        this.withText(usbProduct, (u) =>
          this.withText(usbManufacturer, (m) =>
            this.bytesOut(this.x.shimmer_host_core_logandstream_dock_build_names(d, c, b, u, m, this.scratch)),
          ),
        ),
      ),
    );
  }

  logandstreamDockNameLimit(d: Handle, field: number): number {
    return this.x.shimmer_host_core_logandstream_dock_name_limit(d, field);
  }

  logandstreamDockNameProblem(d: Handle, field: number, text: string): string | null {
    return this.withText(text, (t) => this.text(this.x.shimmer_host_core_logandstream_dock_name_problem(d, field, t)));
  }

  logandstreamDockNamePreview(d: Handle, field: number, text: string): string | null {
    return this.withText(text, (t) => this.text(this.x.shimmer_host_core_logandstream_dock_name_preview(d, field, t)));
  }

  logandstreamDockStockName(d: Handle, field: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_dock_stock_name(d, field));
  }

  // --- A multi-slot dock's own protocol ----------------------------------------------------------

  smartdockNew(): Handle {
    return this.x.shimmer_host_core_smartdock_new();
  }

  smartdockFree(b: Handle): void {
    this.x.shimmer_host_core_smartdock_free(b);
  }

  smartdockConnect(b: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_smartdock_connect(b, BigInt(monotonicMs), BigInt(wallMs));
  }

  smartdockReceive(b: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_smartdock_receive(b, ptr, len, BigInt(monotonicMs), BigInt(wallMs)),
    );
  }

  smartdockTick(b: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_smartdock_tick(b, BigInt(monotonicMs), BigInt(wallMs));
  }

  smartdockLinkLost(b: Handle, reason: string, monotonicMs: number, wallMs: number): number {
    return this.withText(reason, (r) =>
      this.x.shimmer_host_core_smartdock_link_lost(b, r, BigInt(monotonicMs), BigInt(wallMs)),
    );
  }

  smartdockReadOccupancy(b: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_smartdock_read_occupancy(b, BigInt(monotonicMs), BigInt(wallMs));
  }

  smartdockReadActiveSlot(b: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_smartdock_read_active_slot(b, BigInt(monotonicMs), BigInt(wallMs));
  }

  smartdockSelectSlot(b: Handle, slot: number, access: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_smartdock_select_slot(b, slot, access, BigInt(monotonicMs), BigInt(wallMs));
  }

  smartdockDisconnectAllSlots(b: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_smartdock_disconnect_all_slots(b, BigInt(monotonicMs), BigInt(wallMs));
  }

  smartdockState(b: Handle): number {
    return this.x.shimmer_host_core_smartdock_state(b);
  }

  smartdockNextDeadline(b: Handle): number {
    return Number(this.x.shimmer_host_core_smartdock_next_deadline(b));
  }

  smartdockBase(b: Handle, item: number): number {
    return this.x.shimmer_host_core_smartdock_base(b, item);
  }

  smartdockSlotCount(b: Handle): number {
    return this.x.shimmer_host_core_smartdock_slot_count(b);
  }

  smartdockNextWrite(b: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_smartdock_next_write(b, this.scratch));
  }

  smartdockNextEvent(b: Handle): number {
    return this.x.shimmer_host_core_smartdock_next_event(b);
  }

  smartdockEventState(b: Handle): number {
    return this.x.shimmer_host_core_smartdock_event_state(b);
  }

  smartdockEventText(b: Handle): string | null {
    return this.text(this.x.shimmer_host_core_smartdock_event_text(b));
  }

  smartdockEventValues(b: Handle): Float64Array {
    const ptr = this.x.shimmer_host_core_smartdock_event_values(b, this.scratch);
    return ptr ? this.doublesOut(ptr) : new Float64Array(0);
  }

  // --- The NeuroLynQ Span ----------------------------------------------------------------------

  neurolynqSpanNew(): Handle {
    return this.x.shimmer_host_core_neurolynq_span_new();
  }

  neurolynqSpanFree(s: Handle): void {
    this.x.shimmer_host_core_neurolynq_span_free(s);
  }

  neurolynqSpanConnect(s: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_span_connect(s, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqSpanReceive(s: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_neurolynq_span_receive(s, ptr, len, BigInt(monotonicMs), BigInt(wallMs)),
    );
  }

  neurolynqSpanTick(s: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_span_tick(s, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqSpanLinkLost(s: Handle, reason: string, monotonicMs: number, wallMs: number): number {
    return this.withText(reason, (r) =>
      this.x.shimmer_host_core_neurolynq_span_link_lost(s, r, BigInt(monotonicMs), BigInt(wallMs)),
    );
  }

  neurolynqSpanReadSettings(s: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_span_read_settings(s, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqSpanWriteSettings(
    s: Handle,
    channel: number,
    group: number,
    address: number,
    windowTicks: number,
    monotonicMs: number,
    wallMs: number,
  ): number {
    return this.x.shimmer_host_core_neurolynq_span_write_settings(
      s,
      channel,
      group,
      address,
      windowTicks,
      BigInt(monotonicMs),
      BigInt(wallMs),
    );
  }

  neurolynqSpanSpectrumScan(s: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_span_spectrum_scan(s, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqSpanSend(s: Handle, destination: number, payload: Uint8Array, monotonicMs: number, wallMs: number): number {
    return this.withBytes(payload, (ptr, len) =>
      this.x.shimmer_host_core_neurolynq_span_send(s, destination, ptr, len, BigInt(monotonicMs), BigInt(wallMs)),
    );
  }

  neurolynqSpanRequestData(s: Handle, destination: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_span_request_data(s, destination, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqSpanRequestStatus(s: Handle, destination: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_span_request_status(s, destination, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqSpanStartRecording(s: Handle, destination: number, session: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_span_start_recording(
      s,
      destination,
      session,
      BigInt(monotonicMs),
      BigInt(wallMs),
    );
  }

  neurolynqSpanStopRecording(s: Handle, destination: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_span_stop_recording(s, destination, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqSpanStopAll(s: Handle, destination: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_span_stop_all(s, destination, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqSpanTestCommand(s: Handle, destination: number, sub: number, led: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_span_test_command(s, destination, sub, led, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqSpanSync(s: Handle, destination: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_span_sync(s, destination, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqSpanSetSweep(s: Handle, windowTicks: number, highestAddress: number): number {
    return this.x.shimmer_host_core_neurolynq_span_set_sweep(s, windowTicks, highestAddress);
  }

  neurolynqSpanState(s: Handle): number {
    return this.x.shimmer_host_core_neurolynq_span_state(s);
  }

  neurolynqSpanNextDeadline(s: Handle): number {
    return Number(this.x.shimmer_host_core_neurolynq_span_next_deadline(s));
  }

  neurolynqSpanVersion(s: Handle, item: number): number {
    return this.x.shimmer_host_core_neurolynq_span_version(s, item);
  }

  neurolynqSpanSettings(s: Handle, item: number): number {
    return this.x.shimmer_host_core_neurolynq_span_settings(s, item);
  }

  neurolynqSpanNextWrite(s: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_neurolynq_span_next_write(s, this.scratch));
  }

  neurolynqSpanNextEvent(s: Handle): number {
    return this.x.shimmer_host_core_neurolynq_span_next_event(s);
  }

  neurolynqSpanEventState(s: Handle): number {
    return this.x.shimmer_host_core_neurolynq_span_event_state(s);
  }

  neurolynqSpanEventText(s: Handle): string | null {
    return this.text(this.x.shimmer_host_core_neurolynq_span_event_text(s));
  }

  neurolynqSpanEventValues(s: Handle): Float64Array {
    const ptr = this.x.shimmer_host_core_neurolynq_span_event_values(s, this.scratch);
    return ptr ? this.doublesOut(ptr) : new Float64Array(0);
  }

  neurolynqSpanEventBytes(s: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_neurolynq_span_event_bytes(s, this.scratch));
  }

  // --- A NeuroLynQ node over its own link ------------------------------------------------------

  neurolynqNodeNew(): Handle {
    return this.x.shimmer_host_core_neurolynq_node_new();
  }

  neurolynqNodeFree(n: Handle): void {
    this.x.shimmer_host_core_neurolynq_node_free(n);
  }

  neurolynqNodeConnect(n: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_node_connect(n, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqNodeReceive(n: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_neurolynq_node_receive(n, ptr, len, BigInt(monotonicMs), BigInt(wallMs)),
    );
  }

  neurolynqNodeTick(n: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_node_tick(n, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqNodeLinkLost(n: Handle, reason: string, monotonicMs: number, wallMs: number): number {
    return this.withText(reason, (r) => this.x.shimmer_host_core_neurolynq_node_link_lost(n, r, BigInt(monotonicMs), BigInt(wallMs)));
  }

  neurolynqNodeReadBattery(n: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_node_read_battery(n, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqNodeReadRealTimeClock(n: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_node_read_real_time_clock(n, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqNodeSetRealTimeClock(n: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_node_set_real_time_clock(n, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqNodeReadClockSetTime(n: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_node_read_clock_set_time(n, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqNodeReadInfomem(n: Handle, offset: number, length: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_node_read_infomem(n, offset, length, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqNodeWriteInfomem(n: Handle, offset: number, data: Uint8Array, monotonicMs: number, wallMs: number): number {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_neurolynq_node_write_infomem(n, offset, ptr, len, BigInt(monotonicMs), BigInt(wallMs)),
    );
  }

  neurolynqNodeReadRadioSettings(n: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_node_read_radio_settings(n, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqNodeReadLiveRadioSettings(n: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_node_read_live_radio_settings(n, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqNodeWriteRadioSettings(
    n: Handle,
    channel: number,
    group: number,
    address: number,
    windowTicks: number,
    monotonicMs: number,
    wallMs: number,
  ): number {
    return this.x.shimmer_host_core_neurolynq_node_write_radio_settings(
      n,
      channel,
      group,
      address,
      windowTicks,
      BigInt(monotonicMs), BigInt(wallMs),
    );
  }

  neurolynqNodeSetLed(n: Handle, state: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_node_set_led(n, state, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqNodeEnterBootloader(n: Handle, seconds: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_node_enter_bootloader(n, seconds, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqNodeReadStorageInfo(n: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_node_read_storage_info(n, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqNodeReadStorageSession(n: Handle, index: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_node_read_storage_session(n, index, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqNodeReadStorageFiles(n: Handle, handle: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_node_read_storage_files(n, handle, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqNodeListStorage(n: Handle, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_node_list_storage(n, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqNodeReadStorageWindow(
    n: Handle,
    handle: number,
    file: number,
    offset: number,
    length: number,
    monotonicMs: number,
    wallMs: number,
  ): number {
    return this.x.shimmer_host_core_neurolynq_node_read_storage_window(
      n,
      handle,
      file,
      offset,
      length,
      BigInt(monotonicMs),
      BigInt(wallMs),
    );
  }

  neurolynqNodeReadStorageFile(n: Handle, handle: number, file: number, size: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_node_read_storage_file(n, handle, file, size, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqNodeDownloadStorage(n: Handle, stamp: string, monotonicMs: number, wallMs: number): number {
    return this.withText(stamp, (s) =>
      this.x.shimmer_host_core_neurolynq_node_download_storage(n, s, BigInt(monotonicMs), BigInt(wallMs)),
    );
  }

  neurolynqNodeEraseStorage(n: Handle, scope: number, handle: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_node_erase_storage(n, scope, handle, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqNodeFormatStorage(n: Handle, mode: number, monotonicMs: number, wallMs: number): number {
    return this.x.shimmer_host_core_neurolynq_node_format_storage(n, mode, BigInt(monotonicMs), BigInt(wallMs));
  }

  neurolynqNodeState(n: Handle): number {
    return this.x.shimmer_host_core_neurolynq_node_state(n);
  }

  neurolynqNodeNextDeadline(n: Handle): number {
    return Number(this.x.shimmer_host_core_neurolynq_node_next_deadline(n));
  }

  neurolynqNodeKind(n: Handle): number {
    return this.x.shimmer_host_core_neurolynq_node_kind(n);
  }

  neurolynqNodeVersion(n: Handle, item: number): number {
    return this.x.shimmer_host_core_neurolynq_node_version(n, item);
  }

  neurolynqNodeMac(n: Handle): string | null {
    return this.text(this.x.shimmer_host_core_neurolynq_node_mac(n));
  }

  neurolynqNodeBoard(n: Handle, item: number): number {
    return this.x.shimmer_host_core_neurolynq_node_board(n, item);
  }

  neurolynqNodeStoredSettings(n: Handle, item: number): number {
    return this.x.shimmer_host_core_neurolynq_node_stored_settings(n, item);
  }

  neurolynqNodeClockSetTime(n: Handle): number {
    return Number(this.x.shimmer_host_core_neurolynq_node_clock_set_time(n));
  }

  neurolynqNodeNextWrite(n: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_neurolynq_node_next_write(n, this.scratch));
  }

  neurolynqNodeNextEvent(n: Handle): number {
    return this.x.shimmer_host_core_neurolynq_node_next_event(n);
  }

  neurolynqNodeEventState(n: Handle): number {
    return this.x.shimmer_host_core_neurolynq_node_event_state(n);
  }

  neurolynqNodeEventText(n: Handle): string | null {
    return this.text(this.x.shimmer_host_core_neurolynq_node_event_text(n));
  }

  neurolynqNodeEventValues(n: Handle): Float64Array {
    const ptr = this.x.shimmer_host_core_neurolynq_node_event_values(n, this.scratch);
    return ptr ? this.doublesOut(ptr) : new Float64Array(0);
  }

  neurolynqNodeEventBytes(n: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_neurolynq_node_event_bytes(n, this.scratch));
  }

  // --- A NeuroLynQ node's files ----------------------------------------------------------------

  neurolynqGqFileCheck(data: Uint8Array, recordBytes: number, mac: string): Handle {
    return this.withBytes(data, (ptr, len) =>
      this.withText(mac, (macPtr) => this.x.shimmer_host_core_neurolynq_gq_file_check(ptr, len, recordBytes, macPtr)),
    );
  }

  neurolynqGqFileFree(file: Handle): void {
    this.x.shimmer_host_core_neurolynq_gq_file_free(file);
  }

  neurolynqGqFileRefusal(file: Handle): string | null {
    return this.text(this.x.shimmer_host_core_neurolynq_gq_file_refusal(file));
  }

  neurolynqGqFileFieldCount(file: Handle): number {
    return this.x.shimmer_host_core_neurolynq_gq_file_field_count(file);
  }

  neurolynqGqFileFieldKey(file: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_neurolynq_gq_file_field_key(file, i));
  }

  neurolynqGqFileFieldNumber(file: Handle, i: number): number {
    return this.x.shimmer_host_core_neurolynq_gq_file_field_number(file, i);
  }

  neurolynqGqFileFieldText(file: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_neurolynq_gq_file_field_text(file, i));
  }

  neurolynqGqFileProblemCount(file: Handle): number {
    return this.x.shimmer_host_core_neurolynq_gq_file_problem_count(file);
  }

  neurolynqGqFileProblem(file: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_neurolynq_gq_file_problem(file, i));
  }

  neurolynqGqFileRecordCount(file: Handle): number {
    return this.x.shimmer_host_core_neurolynq_gq_file_record_count(file);
  }

  neurolynqGqFileRecords(file: Handle, column: number): Float64Array {
    return this.doublesOut(this.x.shimmer_host_core_neurolynq_gq_file_records(file, column, this.scratch));
  }

  neurolynqNodeBackupPlanNew(): Handle {
    return this.x.shimmer_host_core_neurolynq_node_backup_plan_new();
  }

  neurolynqNodeBackupPlanFree(plan: Handle): void {
    this.x.shimmer_host_core_neurolynq_node_backup_plan_free(plan);
  }

  neurolynqNodeBackupPlanAddSession(plan: Handle, handle: number, dbSession: number, trialFolder: string, sessionFolder: string): number {
    return this.withText(trialFolder, (trial) =>
      this.withText(sessionFolder, (session) =>
        this.x.shimmer_host_core_neurolynq_node_backup_plan_add_session(plan, handle, dbSession, trial, session),
      ),
    );
  }

  neurolynqNodeBackupPlanAddFile(plan: Handle, file: number, size: number): number {
    return this.x.shimmer_host_core_neurolynq_node_backup_plan_add_file(plan, file, size);
  }

  neurolynqNodeBackupPlanMake(plan: Handle, mac: string, stamp: string): number {
    return this.withText(mac, (macPtr) =>
      this.withText(stamp, (stampPtr) => this.x.shimmer_host_core_neurolynq_node_backup_plan_make(plan, macPtr, stampPtr)),
    );
  }

  neurolynqNodeBackupPlanRefusal(plan: Handle): string | null {
    return this.text(this.x.shimmer_host_core_neurolynq_node_backup_plan_refusal(plan));
  }

  neurolynqNodeBackupPlanMac(plan: Handle): string | null {
    return this.text(this.x.shimmer_host_core_neurolynq_node_backup_plan_mac(plan));
  }

  neurolynqNodeBackupPlanStamp(plan: Handle): string | null {
    return this.text(this.x.shimmer_host_core_neurolynq_node_backup_plan_stamp(plan));
  }

  neurolynqNodeBackupPlanBytes(plan: Handle): number {
    return Number(this.x.shimmer_host_core_neurolynq_node_backup_plan_bytes(plan));
  }

  neurolynqNodeBackupPlanFileCount(plan: Handle): number {
    return this.x.shimmer_host_core_neurolynq_node_backup_plan_file_count(plan);
  }

  neurolynqNodeBackupPlanFilePath(plan: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_neurolynq_node_backup_plan_file_path(plan, i));
  }

  neurolynqNodeBackupPlanFileSession(plan: Handle, i: number): number {
    return this.x.shimmer_host_core_neurolynq_node_backup_plan_file_session(plan, i);
  }

  neurolynqNodeBackupPlanFileHandle(plan: Handle, i: number): number {
    return this.x.shimmer_host_core_neurolynq_node_backup_plan_file_handle(plan, i);
  }

  neurolynqNodeBackupPlanFileNumber(plan: Handle, i: number): number {
    return this.x.shimmer_host_core_neurolynq_node_backup_plan_file_number(plan, i);
  }

  neurolynqNodeBackupPlanFileSize(plan: Handle, i: number): number {
    return Number(this.x.shimmer_host_core_neurolynq_node_backup_plan_file_size(plan, i));
  }

  neurolynqNodeBackupPlanVerify(plan: Handle, i: number, data: Uint8Array, deviceMac: string): string | null {
    return this.withBytes(data, (ptr, len) =>
      this.withText(deviceMac, (macPtr) =>
        this.text(this.x.shimmer_host_core_neurolynq_node_backup_plan_verify(plan, i, ptr, len, macPtr)),
      ),
    );
  }

  neurolynqNodeStorageRefusal(state: number, flags: number): string | null {
    return this.text(this.x.shimmer_host_core_neurolynq_node_storage_refusal(state, flags));
  }

  // --- A NeuroLynQ trial's plan --------------------------------------------------------------

  neurolynqSlotIndex(address: number): number {
    return this.x.shimmer_host_core_neurolynq_slot_index(address);
  }

  neurolynqAddressesCollide(a: number, b: number): number {
    return this.x.shimmer_host_core_neurolynq_addresses_collide(a, b);
  }

  neurolynqWindowMs(ticks: number): number {
    return this.x.shimmer_host_core_neurolynq_window_ms(ticks);
  }

  neurolynqWindowTicks(windowMs: number): number {
    return this.x.shimmer_host_core_neurolynq_window_ticks(windowMs) >>> 0;
  }

  neurolynqSlotOffsetMs(address: number, windowMs: number): number {
    return this.x.shimmer_host_core_neurolynq_slot_offset_ms(address, windowMs);
  }

  neurolynqSweepDurationMs(addresses: Uint8Array, windowMs: number): number {
    return this.withBytes(addresses, (ptr, len) =>
      this.x.shimmer_host_core_neurolynq_sweep_duration_ms(ptr, len, windowMs),
    );
  }

  neurolynqMaxNodesPerSpan(samplingHz: number, windowMs: number): number {
    return this.x.shimmer_host_core_neurolynq_max_nodes_per_span(samplingHz, windowMs) >>> 0;
  }

  neurolynqSlotFitNew(): Handle {
    return this.x.shimmer_host_core_neurolynq_slot_fit_new();
  }

  neurolynqSlotFitFree(f: Handle): void {
    this.x.shimmer_host_core_neurolynq_slot_fit_free(f);
  }

  neurolynqSlotFitAdd(f: Handle, address: number, offsetMs: number): number {
    return this.x.shimmer_host_core_neurolynq_slot_fit_add(f, address, offsetMs);
  }

  neurolynqSlotFitValues(f: Handle): Float64Array {
    return this.doublesOut(this.x.shimmer_host_core_neurolynq_slot_fit_values(f, this.scratch));
  }

  neurolynqChannelValue(spectrum: ArrayLike<number>, channel: number, item: number): number {
    return this.withSpectrum(spectrum, (ptr) => this.x.shimmer_host_core_neurolynq_channel_value(ptr, channel, item));
  }

  neurolynqChannelRanked(spectrum: ArrayLike<number>, allowed: number, metric: number, place: number): number {
    return this.withSpectrum(spectrum, (ptr) =>
      this.x.shimmer_host_core_neurolynq_channel_ranked(ptr, allowed, metric, place),
    );
  }

  neurolynqChannelRated(spectrum: ArrayLike<number>, metric: number): number {
    return this.withSpectrum(spectrum, (ptr) => this.x.shimmer_host_core_neurolynq_channel_rated(ptr, metric));
  }

  neurolynqChannelAssigned(spectrum: ArrayLike<number>, allowed: number, metric: number, span: number): number {
    return this.withSpectrum(spectrum, (ptr) =>
      this.x.shimmer_host_core_neurolynq_channel_assigned(ptr, allowed, metric, span),
    );
  }

  neurolynqSpectrumSurveyNew(samplesToGet: number, percentile: number): Handle {
    return this.x.shimmer_host_core_neurolynq_spectrum_survey_new(samplesToGet, percentile);
  }

  neurolynqSpectrumSurveyFree(s: Handle): void {
    this.x.shimmer_host_core_neurolynq_spectrum_survey_free(s);
  }

  neurolynqSpectrumSurveyAdd(s: Handle, spectrum: ArrayLike<number>): number {
    return this.withSpectrum(spectrum, (ptr) => this.x.shimmer_host_core_neurolynq_spectrum_survey_add(s, ptr));
  }

  neurolynqSpectrumSurveySweeps(s: Handle): number {
    return this.x.shimmer_host_core_neurolynq_spectrum_survey_sweeps(s) >>> 0;
  }

  neurolynqSpectrumSurveyComplete(s: Handle): number {
    return this.x.shimmer_host_core_neurolynq_spectrum_survey_complete(s);
  }

  neurolynqSpectrumSurveyProgress(s: Handle): number {
    return this.x.shimmer_host_core_neurolynq_spectrum_survey_progress(s);
  }

  neurolynqSpectrumSurveyReduce(s: Handle): Float64Array {
    return this.doublesOut(this.x.shimmer_host_core_neurolynq_spectrum_survey_reduce(s, this.scratch));
  }

  neurolynqTrialPlanNew(): Handle {
    return this.x.shimmer_host_core_neurolynq_trial_plan_new();
  }

  neurolynqTrialPlanFree(p: Handle): void {
    this.x.shimmer_host_core_neurolynq_trial_plan_free(p);
  }

  neurolynqTrialPlanSet(p: Handle, option: number, value: number): number {
    return this.x.shimmer_host_core_neurolynq_trial_plan_set(p, option, value);
  }

  neurolynqTrialPlanAddIdInUse(p: Handle, channel: number, id: number): number {
    return this.x.shimmer_host_core_neurolynq_trial_plan_add_id_in_use(p, channel, id);
  }

  neurolynqTrialPlanPair(p: Handle, channels: Uint8Array, nodes: number): number {
    return this.withBytes(channels, (ptr, len) => this.x.shimmer_host_core_neurolynq_trial_plan_pair(p, ptr, len, nodes));
  }

  neurolynqTrialPlanPlan(
    p: Handle,
    spectrum: ArrayLike<number>,
    allowed: number,
    metric: number,
    spans: number,
    nodes: number,
  ): number {
    return this.withSpectrum(spectrum, (ptr) =>
      this.x.shimmer_host_core_neurolynq_trial_plan_plan(p, ptr, allowed, metric, spans, nodes),
    );
  }

  neurolynqTrialPlanValue(p: Handle, item: number): number {
    return this.x.shimmer_host_core_neurolynq_trial_plan_value(p, item);
  }

  neurolynqTrialPlanSpan(p: Handle, span: number, item: number): number {
    return this.x.shimmer_host_core_neurolynq_trial_plan_span(p, span, item);
  }

  neurolynqTrialPlanNode(p: Handle, node: number, item: number): number {
    return this.x.shimmer_host_core_neurolynq_trial_plan_node(p, node, item);
  }

  neurolynqTrialPlanNodeText(p: Handle, node: number): string | null {
    return this.text(this.x.shimmer_host_core_neurolynq_trial_plan_node_text(p, node));
  }

  // --- A serial port's probe -----------------------------------------------------------------

  neurolynqUsbPortKind(vendor: number, product: number): number {
    return this.x.shimmer_host_core_neurolynq_usb_port_kind(vendor, product);
  }

  neurolynqPortProbeNew(usbVendor: number, usbProduct: number, timeoutMs: number, nativeFirst: number): Handle {
    return this.x.shimmer_host_core_neurolynq_port_probe_new(usbVendor, usbProduct, timeoutMs, nativeFirst);
  }

  neurolynqPortProbeFree(p: Handle): void {
    this.x.shimmer_host_core_neurolynq_port_probe_free(p);
  }

  neurolynqPortProbeStart(p: Handle, monotonicMs: number): number {
    return this.x.shimmer_host_core_neurolynq_port_probe_start(p, BigInt(monotonicMs));
  }

  neurolynqPortProbeReceive(p: Handle, data: Uint8Array, monotonicMs: number): number {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_neurolynq_port_probe_receive(p, ptr, len, BigInt(monotonicMs)),
    );
  }

  neurolynqPortProbeTick(p: Handle, monotonicMs: number): number {
    return this.x.shimmer_host_core_neurolynq_port_probe_tick(p, BigInt(monotonicMs));
  }

  neurolynqPortProbeNextDeadline(p: Handle): number {
    return Number(this.x.shimmer_host_core_neurolynq_port_probe_next_deadline(p));
  }

  neurolynqPortProbeNextWrite(p: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_neurolynq_port_probe_next_write(p, this.scratch));
  }

  neurolynqPortProbeRole(p: Handle): number {
    return this.x.shimmer_host_core_neurolynq_port_probe_role(p);
  }

  neurolynqPortProbeVersion(p: Handle, item: number): number {
    return this.x.shimmer_host_core_neurolynq_port_probe_version(p, item);
  }

  neurolynqPortProbeStepCount(p: Handle): number {
    return this.x.shimmer_host_core_neurolynq_port_probe_step_count(p) >>> 0;
  }

  neurolynqPortProbeStepText(p: Handle, step: number, item: number): string | null {
    return this.text(this.x.shimmer_host_core_neurolynq_port_probe_step_text(p, step, item));
  }

  // --- SD sessions ---------------------------------------------------------------------------

  logandstreamSdSessionNew(): Handle {
    return this.x.shimmer_host_core_logandstream_sd_session_new();
  }

  logandstreamSdSessionFree(s: Handle): void {
    this.x.shimmer_host_core_logandstream_sd_session_free(s);
  }

  logandstreamSdSessionChooseFiles(s: Handle, names: string): number {
    return this.withText(names, (t) => this.x.shimmer_host_core_logandstream_sd_session_choose_files(s, t));
  }

  logandstreamSdSessionFileName(s: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_sd_session_file_name(s, i));
  }

  logandstreamSdSessionRefusal(s: Handle): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_sd_session_refusal(s));
  }

  logandstreamSdSessionStartFile(s: Handle, name: string): number {
    return this.withText(name, (t) => this.x.shimmer_host_core_logandstream_sd_session_start_file(s, t));
  }

  logandstreamSdSessionReceive(s: Handle, data: Uint8Array): number {
    return this.withBytes(data, (ptr, len) => this.x.shimmer_host_core_logandstream_sd_session_receive(s, ptr, len));
  }

  logandstreamSdSessionFinishFile(s: Handle): number {
    return this.x.shimmer_host_core_logandstream_sd_session_finish_file(s);
  }

  logandstreamSdSessionFinish(s: Handle): number {
    return this.x.shimmer_host_core_logandstream_sd_session_finish(s);
  }

  logandstreamSdSessionSamplingRate(s: Handle): number {
    return this.x.shimmer_host_core_logandstream_sd_session_sampling_rate(s);
  }

  logandstreamSdSessionRecords(s: Handle): number {
    return this.x.shimmer_host_core_logandstream_sd_session_records(s);
  }

  logandstreamSdSessionDroppedRecords(s: Handle): number {
    return this.x.shimmer_host_core_logandstream_sd_session_dropped_records(s);
  }

  logandstreamSdSessionChannelCount(s: Handle): number {
    return this.x.shimmer_host_core_logandstream_sd_session_channel_count(s);
  }

  logandstreamSdSessionChannelName(s: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_sd_session_channel_name(s, i));
  }

  logandstreamSdSessionChannelUnits(s: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_sd_session_channel_units(s, i));
  }

  logandstreamSdSessionChannelFormat(s: Handle, i: number): number {
    return this.x.shimmer_host_core_logandstream_sd_session_channel_format(s, i);
  }

  logandstreamSdSessionNextEvent(s: Handle): number {
    return this.x.shimmer_host_core_logandstream_sd_session_next_event(s);
  }

  logandstreamSdSessionEventText(s: Handle): string | null {
    return this.text(this.x.shimmer_host_core_logandstream_sd_session_event_text(s));
  }

  logandstreamSdSessionEventValues(s: Handle): Float64Array {
    return this.doublesOut(this.x.shimmer_host_core_logandstream_sd_session_event_values(s, this.scratch));
  }

  logandstreamSdSessionEventPacket(s: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_logandstream_sd_session_event_packet(s, this.scratch));
  }

  logandstreamSdSessionButtonLogMode(s: Handle): number {
    return this.x.shimmer_host_core_logandstream_sd_session_button_log_mode(s);
  }

  logandstreamSdSessionAudioMode(s: Handle): number {
    return this.x.shimmer_host_core_logandstream_sd_session_audio_mode(s);
  }

  // --- The factory test report -----------------------------------------------------------------

  logandstreamFactoryTestReportParse(text: string): Handle {
    return this.withText(text, (t) => this.x.shimmer_host_core_logandstream_factory_test_report_parse(t));
  }

  factoryTestReportFree(r: Handle): void {
    this.x.shimmer_host_core_factory_test_report_free(r);
  }

  factoryTestReportRecordCount(r: Handle): number {
    return this.x.shimmer_host_core_factory_test_report_record_count(r);
  }

  factoryTestReportFieldCount(r: Handle, record: number): number {
    return this.x.shimmer_host_core_factory_test_report_field_count(r, record);
  }

  factoryTestReportFieldKey(r: Handle, record: number, i: number): string | null {
    return this.text(this.x.shimmer_host_core_factory_test_report_field_key(r, record, i));
  }

  factoryTestReportFieldNumber(r: Handle, record: number, i: number): number {
    return this.x.shimmer_host_core_factory_test_report_field_number(r, record, i);
  }

  factoryTestReportFieldText(r: Handle, record: number, i: number): string | null {
    return this.text(this.x.shimmer_host_core_factory_test_report_field_text(r, record, i));
  }

  factoryTestReportFailedCount(r: Handle): number {
    return this.x.shimmer_host_core_factory_test_report_failed_count(r);
  }

  factoryTestReportFailedNumber(r: Handle, i: number): number {
    return this.x.shimmer_host_core_factory_test_report_failed_number(r, i);
  }

  factoryTestReportFailedTest(r: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_factory_test_report_failed_test(r, i));
  }

  // --- A Verisense on one link, its firmware update, its calibration blob and its report ------

  verisenseSessionNew(): Handle {
    return this.x.shimmer_host_core_verisense_session_new();
  }

  verisenseSessionFree(s: Handle): void {
    this.x.shimmer_host_core_verisense_session_free(s);
  }

  verisenseSessionConnect(s: Handle, monotonicMs: number): number {
    return this.x.shimmer_host_core_verisense_session_connect(s, BigInt(monotonicMs));
  }

  verisenseSessionReceive(s: Handle, data: Uint8Array, monotonicMs: number): number {
    return this.withBytes(data, (dataPtr, dataLen) =>
      this.x.shimmer_host_core_verisense_session_receive(s, dataPtr, dataLen, BigInt(monotonicMs)),
    );
  }

  verisenseSessionTick(s: Handle, monotonicMs: number): number {
    return this.x.shimmer_host_core_verisense_session_tick(s, BigInt(monotonicMs));
  }

  verisenseSessionLinkLost(s: Handle, monotonicMs: number): number {
    return this.x.shimmer_host_core_verisense_session_link_lost(s, BigInt(monotonicMs));
  }

  verisenseSessionStartStreaming(s: Handle, monotonicMs: number): number {
    return this.x.shimmer_host_core_verisense_session_start_streaming(s, BigInt(monotonicMs));
  }

  verisenseSessionStopStreaming(s: Handle, monotonicMs: number): number {
    return this.x.shimmer_host_core_verisense_session_stop_streaming(s, BigInt(monotonicMs));
  }

  verisenseSessionWriteOperationalConfig(s: Handle, data: Uint8Array, monotonicMs: number): number {
    return this.withBytes(data, (dataPtr, dataLen) =>
      this.x.shimmer_host_core_verisense_session_write_operational_config(s, dataPtr, dataLen, BigInt(monotonicMs)),
    );
  }

  verisenseSessionSync(s: Handle, monotonicMs: number): number {
    return this.x.shimmer_host_core_verisense_session_sync(s, BigInt(monotonicMs));
  }

  verisenseSessionState(s: Handle): number {
    return this.x.shimmer_host_core_verisense_session_state(s);
  }

  verisenseSessionNextDeadline(s: Handle): number {
    return Number(this.x.shimmer_host_core_verisense_session_next_deadline(s));
  }

  verisenseSessionProductionFieldCount(s: Handle): number {
    return this.x.shimmer_host_core_verisense_session_production_field_count(s);
  }

  verisenseSessionProductionFieldKey(s: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_verisense_session_production_field_key(s, i));
  }

  verisenseSessionProductionFieldNumber(s: Handle, i: number): number {
    return this.x.shimmer_host_core_verisense_session_production_field_number(s, i);
  }

  verisenseSessionProductionFieldText(s: Handle, i: number): string | null {
    return this.text(this.x.shimmer_host_core_verisense_session_production_field_text(s, i));
  }

  verisenseSessionOperational(s: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_verisense_session_operational(s, this.scratch));
  }

  verisenseSessionNextWrite(s: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_verisense_session_next_write(s, this.scratch));
  }

  verisenseSessionWriteWithResponse(s: Handle): number {
    return this.x.shimmer_host_core_verisense_session_write_with_response(s);
  }

  verisenseSessionNextEvent(s: Handle): number {
    return this.x.shimmer_host_core_verisense_session_next_event(s);
  }

  verisenseSessionEventState(s: Handle): number {
    return this.x.shimmer_host_core_verisense_session_event_state(s);
  }

  verisenseSessionEventText(s: Handle): string | null {
    return this.text(this.x.shimmer_host_core_verisense_session_event_text(s));
  }

  verisenseSessionEventValues(s: Handle): Float64Array {
    return this.doublesOut(this.x.shimmer_host_core_verisense_session_event_values(s, this.scratch));
  }

  verisenseSessionEventBytes(s: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_verisense_session_event_bytes(s, this.scratch));
  }

  verisenseSessionReadCalibration(s: Handle, monotonicMs: number): number {
    return this.x.shimmer_host_core_verisense_session_read_calibration(s, BigInt(monotonicMs));
  }

  verisenseSessionWriteCalibration(s: Handle, data: Uint8Array, monotonicMs: number): number {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_verisense_session_write_calibration(s, ptr, len, BigInt(monotonicMs)),
    );
  }

  verisenseSessionMax86xxxLedTest(s: Handle, start: boolean, monotonicMs: number): number {
    return this.x.shimmer_host_core_verisense_session_max86xxx_led_test(s, start ? 1 : 0, BigInt(monotonicMs));
  }

  verisenseSessionDebugCommand(s: Handle, command: number, arg0: number, arg1: number, monotonicMs: number): number {
    return this.x.shimmer_host_core_verisense_session_debug_command(s, command, arg0, arg1, BigInt(monotonicMs));
  }

  verisenseSessionRunFactoryTestReport(
    s: Handle,
    hardwareMajor: number,
    hardwareMinor: number,
    hardwareInternal: number,
    suite: number,
    quietMs: number,
    monotonicMs: number,
  ): number {
    return this.x.shimmer_host_core_verisense_session_run_factory_test_report(
      s,
      hardwareMajor,
      hardwareMinor,
      hardwareInternal,
      suite,
      BigInt(quietMs),
      BigInt(monotonicMs),
    );
  }

  verisenseSessionQuery(s: Handle, query: number, timeMs: number, monotonicMs: number): number {
    return this.x.shimmer_host_core_verisense_session_query(s, query, BigInt(timeMs), BigInt(monotonicMs));
  }

  verisenseSessionStopFactoryTestReport(s: Handle, monotonicMs: number): number {
    return this.x.shimmer_host_core_verisense_session_stop_factory_test_report(s, BigInt(monotonicMs));
  }

  verisenseSessionWriteProductionConfig(s: Handle, data: Uint8Array, monotonicMs: number): number {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_verisense_session_write_production_config(s, ptr, len, BigInt(monotonicMs)),
    );
  }

  verisenseSessionRunHardwareTest(
    s: Handle,
    test: number,
    hardwareMajor: number,
    hardwareMinor: number,
    hardwareInternal: number,
    monotonicMs: number,
  ): number {
    return this.x.shimmer_host_core_verisense_session_run_hardware_test(
      s,
      test,
      hardwareMajor,
      hardwareMinor,
      hardwareInternal,
      BigInt(monotonicMs),
    );
  }

  verisenseSessionEnterDfuMode(s: Handle, link: number, monotonicMs: number): number {
    return this.x.shimmer_host_core_verisense_session_enter_dfu_mode(s, link, BigInt(monotonicMs));
  }

  verisenseSessionRunThroughputTest(s: Handle, durationMs: number, monotonicMs: number): number {
    return this.x.shimmer_host_core_verisense_session_run_throughput_test(s, durationMs, BigInt(monotonicMs));
  }

  verisenseSessionUploadHubFirmware(s: Handle, data: Uint8Array, link: number, monotonicMs: number): number {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_verisense_session_upload_hub_firmware(s, ptr, len, link, BigInt(monotonicMs)),
    );
  }

  verisenseConnectRetryNew(retries: number): Handle {
    return this.x.shimmer_host_core_verisense_connect_retry_new(retries);
  }

  verisenseConnectRetryFree(r: Handle): void {
    this.x.shimmer_host_core_verisense_connect_retry_free(r);
  }

  verisenseConnectRetryBegin(r: Handle): number {
    return this.x.shimmer_host_core_verisense_connect_retry_begin(r);
  }

  verisenseConnectRetryCancel(r: Handle): number {
    return this.x.shimmer_host_core_verisense_connect_retry_cancel(r);
  }

  verisenseConnectRetryFailed(r: Handle, cause: number): number {
    return this.x.shimmer_host_core_verisense_connect_retry_failed(r, cause);
  }

  verisenseConnectRetryAgain(r: Handle): number {
    return this.x.shimmer_host_core_verisense_connect_retry_again(r);
  }

  verisenseConnectRetryReason(r: Handle): string | null {
    return this.text(this.x.shimmer_host_core_verisense_connect_retry_reason(r));
  }

  verisenseDfuNew(
    transport: number,
    writeSize: number,
    packetGapMs: number,
    init: Uint8Array,
    image: Uint8Array,
    pingId: number,
    objectAttempts: number,
    requestTimeoutMs: number,
  ): Handle {
    return this.withBytes(init, (initPtr, initLen) =>
      this.withBytes(image, (imagePtr, imageLen) =>
        this.x.shimmer_host_core_verisense_dfu_new(
          transport,
          writeSize,
          packetGapMs,
          initPtr,
          initLen,
          imagePtr,
          imageLen,
          pingId,
          objectAttempts,
          requestTimeoutMs,
        ),
      ),
    );
  }

  verisenseDfuNewButtonless(): Handle {
    return this.x.shimmer_host_core_verisense_dfu_new_buttonless();
  }

  verisenseDfuFree(d: Handle): void {
    this.x.shimmer_host_core_verisense_dfu_free(d);
  }

  verisenseDfuStart(d: Handle, monotonicMs: number): number {
    return this.x.shimmer_host_core_verisense_dfu_start(d, BigInt(monotonicMs));
  }

  verisenseDfuReceived(d: Handle, data: Uint8Array, monotonicMs: number): number {
    return this.withBytes(data, (dataPtr, dataLen) =>
      this.x.shimmer_host_core_verisense_dfu_received(d, dataPtr, dataLen, BigInt(monotonicMs)),
    );
  }

  verisenseDfuWritten(d: Handle, id: number, ok: number, monotonicMs: number): number {
    return this.x.shimmer_host_core_verisense_dfu_written(d, id, ok, BigInt(monotonicMs));
  }

  verisenseDfuLinkLost(d: Handle, monotonicMs: number): number {
    return this.x.shimmer_host_core_verisense_dfu_link_lost(d, BigInt(monotonicMs));
  }

  verisenseDfuCancel(d: Handle, monotonicMs: number): number {
    return this.x.shimmer_host_core_verisense_dfu_cancel(d, BigInt(monotonicMs));
  }

  verisenseDfuTick(d: Handle, monotonicMs: number): number {
    return this.x.shimmer_host_core_verisense_dfu_tick(d, BigInt(monotonicMs));
  }

  verisenseDfuNextDeadline(d: Handle): number {
    return Number(this.x.shimmer_host_core_verisense_dfu_next_deadline(d));
  }

  verisenseDfuWriteSize(d: Handle): number {
    return this.x.shimmer_host_core_verisense_dfu_write_size(d);
  }

  verisenseDfuNextStep(d: Handle): number {
    return this.x.shimmer_host_core_verisense_dfu_next_step(d);
  }

  verisenseDfuStepValues(d: Handle): Float64Array {
    return this.doublesOut(this.x.shimmer_host_core_verisense_dfu_step_values(d, this.scratch));
  }

  verisenseDfuStepBytes(d: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_verisense_dfu_step_bytes(d, this.scratch));
  }

  verisenseDfuStepText(d: Handle): string | null {
    return this.text(this.x.shimmer_host_core_verisense_dfu_step_text(d));
  }

  verisenseDfuAttemptsNew(stage: number, total: number): Handle {
    return this.x.shimmer_host_core_verisense_dfu_attempts_new(stage, total);
  }

  verisenseDfuAttemptsFree(a: Handle): void {
    this.x.shimmer_host_core_verisense_dfu_attempts_free(a);
  }

  verisenseDfuAttemptsTotal(a: Handle): number {
    return this.x.shimmer_host_core_verisense_dfu_attempts_total(a);
  }

  verisenseDfuAttemptsAttempt(a: Handle): number {
    return this.x.shimmer_host_core_verisense_dfu_attempts_attempt(a);
  }

  verisenseDfuAttemptsFailed(a: Handle, complete: number, cancelled: number, transient: number): number {
    return this.x.shimmer_host_core_verisense_dfu_attempts_failed(a, complete, cancelled, transient);
  }

  verisenseDfuAttemptsStatus(a: Handle): string | null {
    return this.text(this.x.shimmer_host_core_verisense_dfu_attempts_status(a));
  }

  verisenseUsbDfuRefused(header: number): number {
    return this.x.shimmer_host_core_verisense_usb_dfu_refused(header);
  }

  verisenseCalibrationNew(): Handle {
    return this.x.shimmer_host_core_verisense_calibration_new();
  }

  verisenseCalibrationFree(c: Handle): void {
    this.x.shimmer_host_core_verisense_calibration_free(c);
  }

  verisenseCalibrationParse(c: Handle, data: Uint8Array): number {
    return this.withBytes(data, (dataPtr, dataLen) =>
      this.x.shimmer_host_core_verisense_calibration_parse(c, dataPtr, dataLen),
    );
  }

  verisenseCalibrationSeed(
    c: Handle,
    hardwareMajor: number,
    hardwareMinor: number,
    firmwareMajor: number,
    firmwareMinor: number,
    firmwareInternal: number,
  ): number {
    return this.x.shimmer_host_core_verisense_calibration_seed(
      c,
      hardwareMajor,
      hardwareMinor,
      firmwareMajor,
      firmwareMinor,
      firmwareInternal,
    );
  }

  verisenseCalibrationRefusal(c: Handle): string | null {
    return this.text(this.x.shimmer_host_core_verisense_calibration_refusal(c));
  }

  verisenseCalibrationBytes(c: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_verisense_calibration_bytes(c, this.scratch));
  }

  verisenseCalibrationValues(c: Handle): Float64Array {
    return this.doublesOut(this.x.shimmer_host_core_verisense_calibration_values(c, this.scratch));
  }

  verisenseCalibrationBlockCount(c: Handle): number {
    return this.x.shimmer_host_core_verisense_calibration_block_count(c);
  }

  verisenseCalibrationBlockValues(c: Handle, i: number): Float64Array {
    return this.doublesOut(this.x.shimmer_host_core_verisense_calibration_block_values(c, i, this.scratch));
  }

  verisenseCalibrationBlockData(c: Handle, i: number): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_verisense_calibration_block_data(c, i, this.scratch));
  }

  verisenseCalibrationImu(c: Handle, sensorId: number, range: number): Float64Array {
    return this.doublesOut(this.x.shimmer_host_core_verisense_calibration_imu(c, sensorId, range, this.scratch));
  }

  verisenseCalibrationCrc(data: Uint8Array): number {
    return this.withBytes(data, (dataPtr, dataLen) =>
      this.x.shimmer_host_core_verisense_calibration_crc(dataPtr, dataLen),
    );
  }

  verisenseCalibrationSensorCount(hardwareMajor: number, hardwareMinor: number): number {
    return this.x.shimmer_host_core_verisense_calibration_sensor_count(hardwareMajor, hardwareMinor);
  }

  verisenseCalibrationSensor(hardwareMajor: number, hardwareMinor: number, i: number): number {
    return this.x.shimmer_host_core_verisense_calibration_sensor(hardwareMajor, hardwareMinor, i);
  }

  verisenseCalibrationFirmwareHasBlob(firmwareMajor: number, firmwareMinor: number, firmwareInternal: number): number {
    return this.x.shimmer_host_core_verisense_calibration_firmware_has_blob(
      firmwareMajor,
      firmwareMinor,
      firmwareInternal,
    );
  }

  verisenseStreamSetCalibration(s: Handle, c: Handle): number {
    return this.x.shimmer_host_core_verisense_stream_set_calibration(s, c);
  }

  verisenseFilesSetCalibration(f: Handle, c: Handle): number {
    return this.x.shimmer_host_core_verisense_files_set_calibration(f, c);
  }

  verisenseFactoryTestReportParse(text: string): Handle {
    return this.withText(text, (textPtr) => this.x.shimmer_host_core_verisense_factory_test_report_parse(textPtr));
  }

  // --- The files written beside a data file ----------------------------------------------------

  logandstreamEventFileParse(data: Uint8Array): Handle {
    return this.withBytes(data, (ptr, len) => this.x.shimmer_host_core_logandstream_event_file_parse(ptr, len));
  }

  logandstreamAudioWavHeaderParse(data: Uint8Array, fileLength: number): Handle {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_logandstream_audio_wav_header_parse(ptr, len, BigInt(fileLength)),
    );
  }

  logandstreamAudioFingerprintFileParse(data: Uint8Array): Handle {
    return this.withBytes(data, (ptr, len) => this.x.shimmer_host_core_logandstream_audio_fingerprint_file_parse(ptr, len));
  }

  fileRecordsFree(r: Handle): void {
    this.x.shimmer_host_core_file_records_free(r);
  }

  fileRecordsRefusal(r: Handle): string | null {
    return this.text(this.x.shimmer_host_core_file_records_refusal(r));
  }

  fileRecordsRecordCount(r: Handle): number {
    return this.x.shimmer_host_core_file_records_record_count(r);
  }

  fileRecordsFieldCount(r: Handle, record: number): number {
    return this.x.shimmer_host_core_file_records_field_count(r, record);
  }

  fileRecordsFieldKey(r: Handle, record: number, i: number): string | null {
    return this.text(this.x.shimmer_host_core_file_records_field_key(r, record, i));
  }

  fileRecordsFieldNumber(r: Handle, record: number, i: number): number {
    return this.x.shimmer_host_core_file_records_field_number(r, record, i);
  }

  fileRecordsFieldText(r: Handle, record: number, i: number): string | null {
    return this.text(this.x.shimmer_host_core_file_records_field_text(r, record, i));
  }

  // --- A Verisense host's utilities ------------------------------------------------------------

  verisensePairingPin(m: Handle, uniqueId: string): string | null {
    return this.withText(uniqueId, (id) => this.text(this.x.shimmer_host_core_verisense_pairing_pin(m, id)));
  }

  verisenseDefaultPasskey(passkeyId: string): string | null {
    return this.withText(passkeyId, (id) => this.text(this.x.shimmer_host_core_verisense_default_passkey(id)));
  }

  verisenseAdvertisedNamePart(m: Handle, name: string, part: number): string | null {
    return this.withText(name, (n) => this.text(this.x.shimmer_host_core_verisense_advertised_name_part(m, n, part)));
  }

  verisenseBuildAdvertisedName(m: Handle, prefix: string, passkeyId: string, uniqueId: string): string | null {
    return this.withText(prefix, (a) =>
      this.withText(passkeyId, (b) =>
        this.withText(uniqueId, (c) => this.text(this.x.shimmer_host_core_verisense_build_advertised_name(m, a, b, c))),
      ),
    );
  }

  verisenseMacIdFromName(m: Handle, name: string): string | null {
    return this.withText(name, (n) => this.text(this.x.shimmer_host_core_verisense_mac_id_from_name(m, n)));
  }

  verisenseDeviceFileTag(m: Handle, idOrName: string): string | null {
    return this.withText(idOrName, (n) => this.text(this.x.shimmer_host_core_verisense_device_file_tag(m, n)));
  }

  verisenseBinaryFileName(m: Handle, uploadTimeMs: number, firstPayloadIndex: number): string | null {
    return this.text(this.x.shimmer_host_core_verisense_binary_file_name(m, BigInt(uploadTimeMs), firstPayloadIndex));
  }

  verisenseCalibrationFileName(m: Handle, readTimeMs: number, calibrationCrc: number): string | null {
    return this.text(this.x.shimmer_host_core_verisense_calibration_file_name(m, BigInt(readTimeMs), calibrationCrc));
  }

  verisenseParsedCsvFileName(m: Handle, startTimeMs: number, dataSource: string, firstPayloadIndex: number): string | null {
    return this.withText(dataSource, (source) =>
      this.text(
        this.x.shimmer_host_core_verisense_parsed_csv_file_name(m, BigInt(startTimeMs), source, firstPayloadIndex),
      ),
    );
  }

  verisenseSensorFolder(m: Handle, trialId: string, participantId: string, sensorUniqueId: string, i: number): string | null {
    return this.withText(trialId, (a) =>
      this.withText(participantId, (b) =>
        this.withText(sensorUniqueId, (c) => this.text(this.x.shimmer_host_core_verisense_sensor_folder(m, a, b, c, i))),
      ),
    );
  }

  verisenseDuplicateFileName(m: Handle, fileName: string, duplicateIndex: number): string | null {
    return this.withText(fileName, (n) =>
      this.text(this.x.shimmer_host_core_verisense_duplicate_file_name(m, n, duplicateIndex)),
    );
  }

  verisenseNextAvailableFileName(m: Handle, fileName: string, existing: Uint8Array): string | null {
    return this.withText(fileName, (n) =>
      this.withBytes(existing, (ptr, len) =>
        this.text(this.x.shimmer_host_core_verisense_next_available_file_name(m, n, ptr, len)),
      ),
    );
  }

  verisenseChargerStatusText(
    hardwareMajor: number,
    hardwareMinor: number,
    hardwareInternal: number,
    statusValue: number,
  ): string | null {
    return this.text(
      this.x.shimmer_host_core_verisense_charger_status_text(hardwareMajor, hardwareMinor, hardwareInternal, statusValue),
    );
  }

  verisenseFirmwareVersionText(m: Handle, major: number, minor: number, internal: number): string | null {
    return this.text(this.x.shimmer_host_core_verisense_firmware_version_text(m, major, minor, internal));
  }

  // --- The recorded sensor (ABI 25) --------------------------------------------------------------

  recordedNew(): Handle {
    return this.x.shimmer_host_core_recorded_new();
  }

  recordedFree(r: Handle): void {
    this.x.shimmer_host_core_recorded_free(r);
  }

  recordedAddTrace(r: Handle, text: string): number {
    return this.withText(text, (t) => this.x.shimmer_host_core_recorded_add_trace(r, t));
  }

  recordedAnswers(r: Handle): number {
    return this.x.shimmer_host_core_recorded_answers(r);
  }

  recordedSetOption(r: Handle, option: number, value: number): number {
    return this.x.shimmer_host_core_recorded_set_option(r, option, BigInt(value));
  }

  recordedSetVersionAfterUpdate(r: Handle, text: string): number {
    return this.withText(text, (t) => this.x.shimmer_host_core_recorded_set_version_after_update(r, t));
  }

  recordedOpen(r: Handle, monotonicMs: number): number {
    return this.x.shimmer_host_core_recorded_open(r, BigInt(monotonicMs));
  }

  recordedIsOpen(r: Handle): number {
    return this.x.shimmer_host_core_recorded_is_open(r);
  }

  recordedWrite(r: Handle, data: Uint8Array, monotonicMs: number): number {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_recorded_write(r, ptr, len, BigInt(monotonicMs)),
    );
  }

  recordedSent(r: Handle, id: number): number {
    return this.x.shimmer_host_core_recorded_sent(r, id);
  }

  recordedClose(r: Handle): number {
    return this.x.shimmer_host_core_recorded_close(r);
  }

  recordedDrop(r: Handle, reason: string): number {
    return this.withText(reason, (t) => this.x.shimmer_host_core_recorded_drop(r, t));
  }

  recordedHold(r: Handle, prefix: Uint8Array): number {
    return this.withBytes(prefix, (ptr, len) => this.x.shimmer_host_core_recorded_hold(r, ptr, len)) >>> 0;
  }

  recordedHeld(r: Handle, hold: number): number {
    return this.x.shimmer_host_core_recorded_held(r, hold) >>> 0;
  }

  recordedRelease(r: Handle, hold: number, monotonicMs: number): number {
    return this.x.shimmer_host_core_recorded_release(r, hold, BigInt(monotonicMs));
  }

  recordedFailNext(r: Handle, prefix: Uint8Array, reply: Uint8Array): number {
    return this.withBytes(prefix, (p, pl) =>
      this.withBytes(reply, (q, ql) => this.x.shimmer_host_core_recorded_fail_next(r, p, pl, q, ql)),
    );
  }

  recordedPush(r: Handle, data: Uint8Array, monotonicMs: number): number {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_recorded_push(r, ptr, len, BigInt(monotonicMs)),
    );
  }

  recordedUpdateOpen(r: Handle, monotonicMs: number): number {
    return this.x.shimmer_host_core_recorded_update_open(r, BigInt(monotonicMs));
  }

  recordedUpdateReconnect(r: Handle, monotonicMs: number): number {
    return this.x.shimmer_host_core_recorded_update_reconnect(r, BigInt(monotonicMs));
  }

  recordedUpdateWrite(r: Handle, toData: number, data: Uint8Array, monotonicMs: number): number {
    return this.withBytes(data, (ptr, len) =>
      this.x.shimmer_host_core_recorded_update_write(r, toData, ptr, len, BigInt(monotonicMs)),
    );
  }

  recordedUpdateClose(r: Handle): number {
    return this.x.shimmer_host_core_recorded_update_close(r);
  }

  recordedNextAction(r: Handle): number {
    return this.x.shimmer_host_core_recorded_next_action(r);
  }

  recordedActionId(r: Handle): number {
    return this.x.shimmer_host_core_recorded_action_id(r) >>> 0;
  }

  recordedActionAfterMs(r: Handle): number {
    return Number(this.x.shimmer_host_core_recorded_action_after_ms(r));
  }

  recordedActionBytes(r: Handle): Uint8Array<ArrayBuffer> | null {
    return this.bytesOut(this.x.shimmer_host_core_recorded_action_bytes(r, this.scratch));
  }

  recordedActionText(r: Handle): string | null {
    return this.text(this.x.shimmer_host_core_recorded_action_text(r));
  }

  recordedActionStatus(r: Handle): number {
    return this.x.shimmer_host_core_recorded_action_status(r);
  }

  // --- Memory. Views are made afresh each time: the memory can grow during a call. ------------

  /** A copy of the bytes at `ptr`, as long as the length the call wrote to `scratch`; null for NULL. */
  private bytesOut(ptr: Ptr): Uint8Array<ArrayBuffer> | null {
    if (!ptr) return null;
    const p = ptr >>> 0;
    const len = new DataView(this.x.memory.buffer).getUint32(this.scratch, true);
    return new Uint8Array(this.x.memory.buffer).slice(p, p + len);
  }

  /** A copy of the doubles at `ptr`, as many as the count the call wrote to `scratch`. */
  private doublesOut(ptr: Ptr): Float64Array {
    if (!ptr) return new Float64Array(0);
    const p = ptr >>> 0;
    const view = new DataView(this.x.memory.buffer);
    const count = view.getUint32(this.scratch, true);
    const out = new Float64Array(count);
    for (let i = 0; i < count; i++) out[i] = view.getFloat64(p + 8 * i, true);
    return out;
  }

  /** The NUL-terminated UTF-8 string at `ptr`, or null for NULL. */
  private text(ptr: Ptr): string | null {
    if (!ptr) return null;
    const p = ptr >>> 0;
    const m = new Uint8Array(this.x.memory.buffer);
    let end = p;
    while (end < m.length && m[end] !== 0) end++;
    return decoder.decode(m.subarray(p, end));
  }

  /** Copies `data` into the module, runs `f` with its address and length, and frees it. */
  private withBytes<T>(data: Uint8Array, f: (ptr: Ptr, len: number) => T): T {
    if (data.length > 0xffffffff) throw new RangeError("buffer exceeds 4 GiB WASM address space");
    const ptr = this.x.shimmer_host_core_buffer_alloc(data.length) >>> 0;
    try {
      if (!ptr) throw new Error("WASM buffer allocation failed");
      new Uint8Array(this.x.memory.buffer).set(data, ptr);
      return f(ptr, data.length);
    } finally {
      if (ptr) this.x.shimmer_host_core_buffer_free(ptr, data.length);
    }
  }

  /** As `withBytes`, for a string passed NUL-terminated. */
  private withText<T>(text: string, f: (ptr: Ptr) => T): T {
    return this.withBytes(encoder.encode(text + "\0"), (ptr) => f(ptr));
  }

  /** `len` zeroed bytes in the module, aligned for a double or an int64, for `f`; freed after. */
  private withBuffer<T>(len: number, f: (ptr: Ptr) => T): T {
    return this.withBytes(new Uint8Array(len + 7), (ptr) => f(Math.ceil(ptr / 8) * 8));
  }

  /** As `withDoubles`, for a NeuroLynQ spectrum: 86 points, or a RangeError. */
  private withSpectrum<T>(values: ArrayLike<number>, f: (ptr: Ptr) => T): T {
    if (values.length !== 86) throw new RangeError(`a spectrum is 86 points, not ${values.length}`);
    return this.withDoubles(values, f);
  }

  /** As `withBytes`, for doubles: `f` gets their address. */
  private withDoubles<T>(values: ArrayLike<number>, f: (ptr: Ptr) => T): T {
    return this.withBuffer(8 * values.length, (ptr) => {
      const view = new DataView(this.x.memory.buffer);
      for (let i = 0; i < values.length; i++) view.setFloat64(ptr + 8 * i, values[i]!, true);
      return f(ptr);
    });
  }
}
