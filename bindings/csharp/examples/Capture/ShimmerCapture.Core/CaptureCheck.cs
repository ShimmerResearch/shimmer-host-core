// The check bindings/CAPTURE.md asks of every Capture app: every command driven on one device, failing
// on any error. The tests run it against the recorded sensor; the app runs it on a real unit with
// --check, leaving out what changes the unit.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.LogAndStream;

namespace ShimmerCapture
{
    public static class CaptureCheck
    {
        /// <summary>
        /// The recorded sensor's session downloaded without Consensys' backup layout, in order
        /// (bindings/CAPTURE.md, sd_card_companions): each data file, then its event file, its WAV and its
        /// fingerprint file.
        /// </summary>
        public static readonly IReadOnlyList<string> SessionWithCompanions = new[]
        {
            "data/Trial_00/Shimmer_2F31-000/000", "events/Trial_00/Shimmer_2F31-000/000",
            "audio/Trial_00/Shimmer_2F31-000/000.WAV", "audio/Trial_00/Shimmer_2F31-000/000.AFP",
            "data/Trial_00/Shimmer_2F31-000/001", "events/Trial_00/Shimmer_2F31-000/001",
            "audio/Trial_00/Shimmer_2F31-000/001.WAV", "audio/Trial_00/Shimmer_2F31-000/001.AFP",
        };

        /// <summary>What <see cref="Read"/> finds in each of <see cref="SessionWithCompanions"/>, downloaded.</summary>
        public static readonly IReadOnlyList<string> SessionWithCompanionsRead = new[]
        {
            "3000 bytes, a logged file", "336 bytes, the header and 17 records", "712 bytes, 100 samples", "556 bytes, 2 CHUNK and 3 LANDMARK records",
            "2500 bytes, a logged file", "336 bytes, the header and 17 records", "812 bytes, 150 samples", "556 bytes, 2 CHUNK and 3 LANDMARK records",
        };

        /// <summary>
        /// A file downloaded from the card, read by the library as its path says: a logged file under
        /// data/ by <see cref="SdDataFile"/>; a file written beside one by its kind's parser, with its
        /// records, its samples, or its CHUNK and LANDMARK records. Its size and what was read, or why not.
        /// </summary>
        public static string Read(string file)
        {
            if (!File.Exists(file)) return "not there";
            var data = File.ReadAllBytes(file);
            var size = $"{data.Length} bytes";
            var parts = file.Replace(Path.DirectorySeparatorChar, '/').Split('/');
            var root = Array.FindLastIndex(parts, p => p == "data" || p == "events" || p == "audio");
            if (root < 0 || parts[root] == "data") return SdCard.Unverified(file, data.Length) is { } why ? $"{size}, {why}" : $"{size}, a logged file";
            var kind = OpenedFile.KindOf(file);
            try
            {
                var r = OpenedFile.Parse(kind, data);
                return kind switch
                {
                    CompanionFile.Wav => $"{size}, {Files.CsvNumber(r.Header.Number("samples"))} samples",
                    CompanionFile.Fingerprint =>
                        $"{size}, {r.Records.Count(x => x["kind"] as string == "CHUNK")} CHUNK and {r.Records.Count(x => x["kind"] as string == "LANDMARK")} LANDMARK records",
                    _ => $"{size}, the header and {r.Records.Count} records",
                };
            }
            catch (ShimmerRefusedException e)
            {
                return $"{size}, {e.Message}";
            }
        }

        /// <summary>
        /// Connect and handshake, read the battery and the status, start, record and check the CSV, stop,
        /// run the event markers and audio view as the recorded sensor holds it (the probes, the three
        /// settings written, the markers on, the records listed, both statuses read, the markers off),
        /// write the sampling rate, edit the configuration (a sensor turned on, the gyro's range changed)
        /// and write it, read the calibrations and write one, start and stop logging and update the SD
        /// configuration file, read the names and the platform that wrote them, write, preview and restore them and arm the reboot on
        /// disconnect, read the SD card, go down to a session, download its files (the files written
        /// beside them left on the card, and counted) and delete them, then with Consensys backup layout
        /// off another session, its files each followed by the files written beside it, all verified and
        /// deleted with their folders, run the data-rate test, run the factory test's chips suite and save its report, read the Bluetooth
        /// module's version (shown by its label), the MAC and the clock, set the clock, toggle the red LED
        /// twice, measure the clock drift and save it, choose an image (its name, size and CRC-32) and
        /// update the Bluetooth module with it (the recorded sensor only), disconnect, connect again.
        /// </summary>
        /// <param name="changes">Without it, what changes a unit is left out: the sampling rate, the
        /// configuration's write (it is only listed), the calibration's write (they are only read), SD
        /// logging, the names past their read, the event markers and audio view past its probes and its
        /// two status reads, the SD card past its free space and root, the factory test, the clock's
        /// setting and the LED.</param>
        /// <returns>What failed, in words; empty if nothing did.</returns>
        public static async Task<List<string>> RunAsync(Target target, string folder, double streamSeconds = 3, bool changes = true,
            Action<string>? say = null)
        {
            say ??= _ => { };
            var problems = new List<string>();
            // The recorded sensor is one device across the check's connections, as the app keeps it.
            using var recorded = target.Transport == Transport.Recorded ? Target.CreateRecordedDevice(target.Name) : null;
            var device = new Device(target);
            device.Log += e => say("  " + e.Line);
            void Step(string what, bool ok)
            {
                say((ok ? "ok   " : "FAIL ") + what);
                if (!ok) problems.Add(what);
            }
            // The check writes no Audio Recording that keeps raw audio: were it asked, the answer is no.
            var asked = false;
            Task<bool> NoRawAudio(string question)
            {
                asked = true;
                return Task.FromResult(false);
            }

            try
            {
                await device.ConnectAsync(recorded?.Link()).ConfigureAwait(false);
            }
            catch (Exception e)
            {
                Step($"connect and handshake: {e.Message}", false);
                return problems;
            }
            var f = device.Figures();
            Step($"connect and handshake: {f.Hardware ?? "-"}", f.Ready);

            Step("read battery", await device.ReadBatteryAsync().ConfigureAwait(false) && device.Figures().BatteryDetail != null);
            Step("read status", await device.ReadStatusAsync().ConfigureAwait(false) && device.Figures().Status != null);

            Step("start", await device.StartStreamingAsync().ConfigureAwait(false));
            try
            {
                device.StartRecording(folder);
            }
            catch (Exception e)
            {
                Step($"record: {e.Message}", false);
            }
            await Task.Delay(TimeSpan.FromSeconds(streamSeconds)).ConfigureAwait(false);
            f = device.Figures();
            var file = f.Recording;
            device.StopRecording();
            var rows = device.Figures().RecordedRows;
            Step($"stream {streamSeconds} s: {f.Samples} samples, {f.Missing} missing, reception {Text.Number(f.Reception, 2)} %", f.Samples > 0 && f.Missing == 0);
            Step($"record: {rows} rows in {(file == null ? "no file" : Path.GetFileName(file))}", file != null && Files.CsvIsWhole(file, rows));
            Step("stop", await device.StopStreamingAsync().ConfigureAwait(false));

            // Event markers and audio recording: the two probes, asked once at READY, when it connected.
            // With changes, the view as the recorded sensor holds it: the configuration taken after the
            // probes, with every press recorded, the TTL input recorded and the audio fingerprint,
            // checked and written; the markers on, the inputs' state and a press and its release
            // arriving; both statuses read; the markers off. On a unit, the probes, and each status its
            // probe said yes to. It comes before any other configuration write: the recorded sensor
            // answers every configuration read-back after the first write with the view's settings in,
            // and its Write would then find nothing to write.
            f = device.Figures();
            Step($"event markers and audio: the firmware has the event markers {Text.Asked(f.EventChannel)}, audio recording {Text.Asked(f.Audio)}",
                changes ? f.EventChannel == true && f.Audio == true : f.EventChannel != null && f.Audio != null);
            if (changes)
            {
                var edits = new (string Key, long Value)[] { ("button_mode", 5), ("ttl_input", 1), ("audio_mode", 1) };
                using (var c = device.EditConfiguration())
                {
                    string? refused = c == null ? "no configuration to edit" : null;
                    try
                    {
                        foreach (var (key, value) in edits) c?.Set(key, value);
                    }
                    catch (ShimmerRefusedException e)
                    {
                        refused = e.Message;
                    }
                    asked = false;
                    var changed = c == null ? 0 : Configure.ChangedBytes(c.Bytes, device.DeviceConfiguration());
                    var writes = f.ConfigurationWrites;
                    var written = c != null && refused == null && await device.WriteConfigurationAsync(c, NoRawAudio).ConfigureAwait(false);
                    f = device.Figures();
                    var kept = false;
                    using (var back = device.EditConfiguration())
                    {
                        try { kept = back != null && edits.All(e => back.Get(e.Key) == e.Value); }
                        catch (ShimmerRefusedException) { }
                    }
                    Step($"event markers and audio: every press recorded, the TTL input recorded and the audio fingerprint ({changed} bytes), checked " +
                        $"(the firmware's checks changed {f.FirmwareChecksChanged?.ToString() ?? "-"} byte(s)), written and read back: {refused ?? f.ConfigurationResult ?? "no result"}",
                        written && !asked && changed == 2 && f.FirmwareChecksChanged == 0 && f.ConfigurationWrites == writes + 1 && f.ConfigurationComplete == true && kept);
                }

                device.ClearMarkers();
                var on = await device.SetEventStreamAsync(true).ConfigureAwait(false);
                await device.WaitAsync(5, x => x.Markers >= 3).ConfigureAwait(false);
                var markers = device.Markers().Reverse().ToList();
                f = device.Figures();
                Step($"event markers on: {f.EventStreamResult ?? "no result"}; [{string.Join(", ", markers.Select(m => $"{m.Sequence} {m.What}"))}], {f.MarkersLost} lost on the link",
                    on && f.EventStream == true && f.MarkersLost == 0
                    && markers.Select(m => $"{m.Sequence} {m.What}").SequenceEqual(new[] { "0 Initial state", "1 Button pressed", "2 Button released" }));
            }
            if (f.EventChannel == true)
            {
                var answered = await device.ReadEventStatusAsync().ConfigureAwait(false);
                Step($"event status: {device.Figures().EventStatus ?? "no answer"}", answered && device.Figures().EventStatus != null);
            }
            if (f.Audio == true)
            {
                var answered = await device.ReadAudioStatusAsync().ConfigureAwait(false);
                Step($"audio status: {device.Figures().AudioStatus ?? "no answer"}", answered && device.Figures().AudioStatus != null);
            }
            if (changes)
            {
                var off = await device.SetEventStreamAsync(false).ConfigureAwait(false);
                f = device.Figures();
                Step($"event markers off: {f.EventStreamResult ?? "no result"}", off && f.EventStream == false);
            }

            if (changes)
            {
                var rate = device.Figures().RateHz;
                var written = await device.SetSamplingRateAsync(rate == 256 ? 51.2 : 256).ConfigureAwait(false);
                Step($"write the sampling rate: {device.Figures().ConfigurationResult ?? "no result"}", written);
            }

            using (var c = device.EditConfiguration())
            {
                if (c == null)
                {
                    Step("the configuration: none to edit", false);
                }
                else
                {
                    var settings = c.Settings;
                    var sensors = c.Sensors;
                    Step($"the configuration: {settings.Count} settings, {sensors.Count} sensors, problems [{string.Join("; ", c.Problems)}]",
                        settings.Count > 0 && sensors.Count > 0);
                    if (changes)
                    {
                        var off = sensors.FirstOrDefault(k => !c.SensorEnabled(k));
                        var noted = off == null ? (IReadOnlyList<string>)Array.Empty<string>() : c.SetSensorEnabled(off, true);
                        var range = settings.FirstOrDefault(s => s.Key == "gyro_range" && s.ReadOnly == null);
                        if (range != null)
                        {
                            var now = c.Get(range.Key);
                            var other = range.Options.FirstOrDefault(o => o.Value != now);
                            if (other != null) c.Set(range.Key, other.Value);
                        }
                        var changed = Configure.ChangedBytes(c.Bytes, device.DeviceConfiguration());
                        var written = await device.WriteConfigurationAsync(c, NoRawAudio).ConfigureAwait(false);
                        f = device.Figures();
                        Step($"write the configuration ({(off == null ? "no sensor" : Configure.SensorName(off))} on" +
                            (noted.Count == 0 ? "" : $", {string.Join("; ", noted)}") + $", the gyro's range; {changed} bytes; " +
                            $"the firmware's checks changed {f.FirmwareChecksChanged?.ToString() ?? "-"}): {f.ConfigurationResult ?? "no result"}",
                            written && changed > 0 && f.ConfigurationComplete == true);
                    }
                }
            }

            var calibrations = device.Calibrations();
            Step($"the calibrations: {calibrations.Count}, {calibrations.Count(c => c.Own)} the device's own", calibrations.Count > 0);
            var gyro = calibrations.FirstOrDefault(c => c.Sensor == "gyro") ?? calibrations.FirstOrDefault();
            if (changes && gyro != null)
            {
                var offset = gyro.InForce.Offset.ToArray();
                offset[0] += 1;
                var written = await device.WriteCalibrationAsync(gyro, gyro.InForce with { Offset = offset }).ConfigureAwait(false);
                f = device.Figures();
                Step($"write the calibration ({Configure.SensorName(gyro.Sensor)}, {gyro.RangeLabel}): {f.ConfigurationResult ?? "no result"}",
                    written && f.ConfigurationComplete == true);
            }

            if (changes)
            {
                Step("start logging", await device.StartLoggingAsync().ConfigureAwait(false));
                Step("stop logging", await device.StopLoggingAsync().ConfigureAwait(false));
                Step("update the SD card's configuration file", await device.UpdateSdLogConfigAsync().ConfigureAwait(false));
            }

            // The names: read; with changes, the Acme names written and read back, the reboot armed, the
            // stock names restored. On a unit without the record, the library's refusal.
            var names = new NamesCard(device);
            var readProblem = await names.ReadAsync().ConfigureAwait(false);
            var record = names.Record;
            Step("names: " + (readProblem ?? (record == null ? "-" :
                    $"{record.Names.BtClassic}, {record.Names.Ble}, {record.Names.UsbProduct}, {record.Names.UsbManufacturer}" + (record.Valid ? "" : " (not valid)"))),
                readProblem == null || (!changes && readProblem.Contains("not sent")));
            // The platform that wrote the record, once one is read.
            if (readProblem == null) Step($"names: {names.WrittenBy ?? "no platform read"}", names.WrittenBy != null);
            if (changes && readProblem == null)
            {
                names.Typed = new Names("Acme", "AcmeBLE", "Acme", "Acme Health Ltd.");
                var previews = NamesCard.Fields.Select(fd => names.Check(fd).Preview).ToList();
                Step($"names: previewed as [{string.Join(", ", previews)}]",
                    previews.SequenceEqual(new[] { "Acme-2F31-BT", "AcmeBLE-2F31-BLE", "Acme 2F31", "Acme Health Ltd." }));
                var written = await names.WriteAsync().ConfigureAwait(false);
                Step("names: written and read back" + (written == null ? "" : $": {written}"), written == null && names.Record?.Names.BtClassic == "Acme");
                var armed = await names.ArmRebootAsync().ConfigureAwait(false);
                Step("names: the reboot on disconnect armed" + (armed == null ? "" : $": {armed}"), armed == null);
                var restored = await names.RestoreStockAsync().ConfigureAwait(false);
                Step("names: the stock names restored" + (restored == null ? "" : $": {restored}"), restored == null && names.Stock);
            }

            // The SD card over Bluetooth: down to a session, its files downloaded and verified, then
            // deleted with the folders they leave; on a unit, its free space and root only, or the
            // library's refusal where the unit has no SD transfer.
            var card = new SdCard(device);
            var opened = await card.OpenAsync().ConfigureAwait(false);
            Step("SD card: " + (opened ?? (card.Free == null ? "-" : $"{Text.Bytes((long)card.Free[0] * 1024)} free, {card.Entries.Count} entries at its root")),
                opened == null || (!changes && opened.Contains("not sent")));
            if (changes && opened == null)
            {
                const string trial = "data/DefaultTrial_1790927000";
                const string session = trial + "/Shimmer_2F31-000";
                string? problem = null;
                foreach (var path in new[] { "data", trial, session })
                    if (problem == null) problem = await card.OpenFolderAsync(path).ConfigureAwait(false);
                var entries = card.Entries.Select(e => e.Name).ToList();
                Step($"SD card: down to the session{(problem == null ? "" : $": {problem}")}, [{string.Join(", ", entries)}]",
                    problem == null && entries.SequenceEqual(new[] { "000", "001" }));
                foreach (var name in entries) card.Selected.Add(SdCard.Child(session, name));
                var into = Path.Combine(folder, "sd");
                var downloaded = await card.DownloadAsync(into).ConfigureAwait(false);
                var run = card.Run;
                var stamp = run?.Stamp ?? "-";
                var sizes = entries.Select(n =>
                {
                    var p = Path.Combine(into, stamp, "e747aa7d2f31", session.Replace('/', Path.DirectorySeparatorChar), n);
                    return File.Exists(p) ? new FileInfo(p).Length : 0;
                }).ToList();
                // With Consensys backup layout, the session's 2 event files stay on the card, and it has no audio.
                Step($"SD card: downloaded under <stamp>/<MAC>/, {run?.Verified.Count ?? 0} verified, {run?.CompanionsLeft ?? 0} file(s) written beside them left on the card" +
                        (downloaded == null ? "" : $": {downloaded}"),
                    downloaded == null && run?.Verified.Count == 2 && sizes.SequenceEqual(new long[] { 3000, 2500 }) && run.CompanionsLeft == 2);
                var deleted = await card.DeleteVerifiedAsync().ConfigureAwait(false);
                var left = card.Entries.Select(e => e.Name).ToList();
                Step("SD card: the verified deleted, and their folders" + (deleted == null ? "" : $": {deleted}"),
                    deleted == null && card.At == "data" && left.Count == 18 && !left.Contains("DefaultTrial_1790927000"));

                // Without the layout: a session downloaded to its path on the card, each data file with
                // its event file, WAV and fingerprint file, each verified; all deleted, and their folders
                // under data/, events/ and audio/.
                const string companions = "data/Trial_00/Shimmer_2F31-000";
                card.Consensys = false;
                problem = null;
                foreach (var path in new[] { "data/Trial_00", companions })
                    if (problem == null) problem = await card.OpenFolderAsync(path).ConfigureAwait(false);
                entries = card.Entries.Select(e => e.Name).ToList();
                Step($"SD card: Consensys backup layout off, down to {companions}{(problem == null ? "" : $": {problem}")}, [{string.Join(", ", entries)}]",
                    problem == null && entries.SequenceEqual(new[] { "000", "001" }));
                foreach (var name in entries) card.Selected.Add(SdCard.Child(companions, name));
                downloaded = await card.DownloadAsync(into).ConfigureAwait(false);
                run = card.Run;
                var files = run?.Files.Select(x => x.Path).ToList() ?? new List<string>();
                var contents = files.Select(p => Read(Path.Combine(into, p.Replace('/', Path.DirectorySeparatorChar)))).ToList();
                Step($"SD card: downloaded with the files written beside them, {run?.Verified.Count ?? 0} verified: [{string.Join(", ", contents)}]" +
                        (downloaded == null ? "" : $": {downloaded}"),
                    downloaded == null && run?.Verified.Count == 8 && files.SequenceEqual(SessionWithCompanions) && contents.SequenceEqual(SessionWithCompanionsRead));
                deleted = await card.DeleteVerifiedAsync().ConfigureAwait(false);
                left = card.Entries.Select(e => e.Name).ToList();
                Step("SD card: the eight deleted, and their folders under data/, events/ and audio/" + (deleted == null ? "" : $": {deleted}"),
                    deleted == null && card.At == "data" && left.Count == 17 && !left.Contains("Trial_00"));
                card.Consensys = true;
            }

            var tested = await device.DataRateTestAsync(5).ConfigureAwait(false);
            f = device.Figures();
            Step($"data-rate test, 5 s: {f.DataRateMessage ?? f.LastError ?? "no result"}", tested && f.DataRateMessage != null);

            if (changes)
            {
                await device.FactoryTestAsync(2).ConfigureAwait(false);
                f = device.Figures();
                Step($"factory test: {(f.FactoryTest == null ? f.LastError ?? "no result" : Text.FactoryTestSummary(f.FactoryTest))}",
                    f.FactoryTest?.Outcome == FactoryTestOutcome.Complete);
                try
                {
                    var saved = device.SaveFactoryReport(folder);
                    Step($"save the report: {Path.GetFileName(saved)}", File.ReadAllText(saved).Contains("TEST END"));
                }
                catch (Exception e)
                {
                    Step($"save the report: {e.Message}", false);
                }
            }

            // The module by the library's label, as the window shows it: never the module's own text.
            var read = await device.ReadBluetoothModuleAsync().ConfigureAwait(false);
            f = device.Figures();
            Step($"Bluetooth module: {f.BluetoothModuleLabel ?? "no answer"}",
                read && f.BluetoothModule != null && !string.IsNullOrEmpty(f.BluetoothModuleLabel) && f.BluetoothModuleLabel != f.BluetoothModule);
            Step($"MAC address: {device.Figures().MacAddress ?? "none"}", device.Figures().MacAddress != null);

            var clocked = await device.ReadClockAsync().ConfigureAwait(false);
            var clock = device.Figures().Clock;
            Step($"read the clock: {(clock == null ? "no answer" : ClockDrift.Difference(clock.OffsetMs))}", clocked && clock != null);
            if (changes)
            {
                var set = await device.SetClockAsync().ConfigureAwait(false);
                var after = device.Figures().Clock;
                Step($"set the clock: {(after == null ? "no answer" : ClockDrift.Difference(after.OffsetMs))}", set && after != null && !ReferenceEquals(after, clock));
                // Twice, to leave it as it was.
                var toggled = await device.ToggleLedAsync().ConfigureAwait(false) && await device.ToggleLedAsync().ConfigureAwait(false);
                Step("toggle the red LED twice", toggled);
            }

            device.StartDrift(0.5);
            var measured = await device.WaitAsync(10, x => (x.Drift?.Samples.Count ?? 0) >= 3).ConfigureAwait(false);
            device.StopDrift();
            await device.WaitAsync(5, x => !x.MeasuringDrift && !x.Busy).ConfigureAwait(false);
            f = device.Figures();
            Step($"clock drift: {f.Drift?.Samples.Count ?? 0} samples, slope {(f.Drift == null ? "-" : f.Drift.Slope.ToString(System.Globalization.CultureInfo.InvariantCulture))}",
                measured && f.Drift != null && !double.IsNaN(f.Drift.Slope));
            try
            {
                var saved = device.SaveDrift(folder);
                var lines = File.ReadAllText(saved).Split(new[] { '\n' }, StringSplitOptions.RemoveEmptyEntries);
                Step($"save the clock drift: {Path.GetFileName(saved)}", lines.Length == 1 + (f.Drift?.Samples.Count ?? -1));
            }
            catch (Exception e)
            {
                Step($"save the clock drift: {e.Message}", false);
            }

            f = device.Figures();
            Step("no errors" + (f.Errors > 0 ? $": {f.Errors}, the last {f.LastError}" : ""), f.Errors == 0);

            // The Bluetooth module's update: an image taken and verified; the module restarts, which ends
            // the session. Never on a real unit from here.
            if (changes && target.Transport == Transport.Recorded)
            {
                // The image as chosen: its name, its size and its CRC-32, which is the one VERIFY carries.
                var image = new ModuleImage("if820.bin", Enumerable.Range(0, 1300).Select(i => (byte)((i * 7 + 3) & 0xFF)).ToArray());
                Step($"the module's image chosen: {image.Line}", image.Line == "if820.bin, 1.3 KB, CRC-32 5d8caf24");
                try
                {
                    var r = await device.UpdateModuleAsync(image.Bytes).ConfigureAwait(false);
                    var ended = await device.WaitAsync(5, x => x.Ended).ConfigureAwait(false);
                    Step($"update the Bluetooth module: {r.Message}, {r.Chunk}-byte writes; the session ended",
                        r.Complete && r.Chunk == 512 && r.Crc32 == image.Crc32 && device.Figures().ModuleSent == 1300 && ended);
                }
                catch (Exception e)
                {
                    Step($"update the Bluetooth module: {e.Message}", false);
                }
            }
            await device.DisconnectAsync().ConfigureAwait(false);
            Step("disconnect", device.Figures().Ended);

            if (target.Transport != Transport.Recorded) await Task.Delay(8000).ConfigureAwait(false); // the unit's rest
            var again = new Device(target);
            again.Log += e => say("  " + e.Line);
            try
            {
                await again.ConnectAsync(recorded?.Link()).ConfigureAwait(false);
                Step("connect again", again.Figures().Ready);
            }
            catch (Exception e)
            {
                Step($"connect again: {e.Message}", false);
            }
            await again.DisconnectAsync().ConfigureAwait(false);
            return problems;
        }
    }
}
