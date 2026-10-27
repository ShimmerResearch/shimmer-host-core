/**
 * Streaming through the shimmer-logandstream library — the LogAndStream protocol and device
 * model in Rust, built as WebAssembly — in place of the SDK client's own stream. A prototype,
 * opted into with `?core=rust`; without it nothing here is loaded.
 *
 * The SDK client keeps the link for everything else. For a stream the page hands the link over:
 * the client disconnects, this module opens the same transport, runs the core's own handshake,
 * streams and stops, then closes the transport again, and the page reconnects the client. The
 * transport is the page's own, the tapped one, so the raw byte log shows the core's traffic too.
 *
 * Each sample comes out as an SDK `ObjectCluster` under the SDK's channel names, so the plot, the
 * stats strip and the recorder take it unchanged. The core's names are the Java driver's
 * (`Accel_LN_X`); `NAME_RULES` maps them. A channel it does not map keeps its Java name and
 * lands on the plot's "other" panel; the channels that are not signals are left out.
 *
 *     const lib = await loadCore();
 *     const stream = await startCoreStream({ lib, sdk, transport, deviceId, log, onFrame, onEnded });
 *     ...
 *     await stream.stop();
 */

import {
  EventType,
  Format,
  LogAndStream,
  State,
  nameOf,
} from "../vendor/logandstream/index.js";

const WASM_URL = new URL(
  "../vendor/logandstream/shimmer_logandstream.wasm",
  import.meta.url,
);

/** How long a stop waits for the core to be READY again before closing the link anyway. */
const STOP_TIMEOUT_MS = 5000;

/* Between one link and the next: Web Bluetooth's disconnect returns before the
   link is down, Windows can hold a closed link for a few seconds, and a Shimmer
   takes one link at a time (the HILs rest 8-10 s between sessions). A link
   opened too soon comes up and drops again, or fails its service discovery
   with "GATT Server is disconnected". In Chrome on Windows a Shimmer3R took
   about 7 s after the disconnect to accept the next link (2 s failed). */
const SETTLE_MS = 5000;
const RETRY_MS = 3000;
const OPEN_ATTEMPTS = 4;

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

let loading = null;

/**
 * Open a link the previous holder has just closed: wait for it to settle, then
 * open it, and if that fails close it and try again, a few times.
 *
 * @param {() => Promise<void>} open
 * @param {() => Promise<void>} close undoes a half-open attempt
 * @param {{log: Function, warn: Function}} log
 * @param {string} what for the log, e.g. "opening the link for the core"
 */
export async function openSettledLink(open, close, log, what) {
  log.log(
    `core: ${what} once the closed link has settled (${SETTLE_MS / 1000} s)`,
  );
  await sleep(SETTLE_MS);
  for (let attempt = 1; ; attempt++) {
    try {
      await open();
      return;
    } catch (err) {
      try {
        await close();
      } catch {
        /* already down */
      }
      if (attempt >= OPEN_ATTEMPTS) throw err;
      log.warn(
        `core: ${what} failed (${err?.message ?? err}); trying again in ${RETRY_MS / 1000} s`,
      );
      await sleep(RETRY_MS);
    }
  }
}

/** The core, loaded once per page. */
export function loadCore() {
  loading ??= LogAndStream.load(fetch(WASM_URL));
  return loading;
}

/**
 * The core's channel names (the Java driver's) to the SDK's, which the plot groups traces by.
 * The first rule that matches wins; `null` leaves the channel out.
 */
const NAME_RULES = [
  [/^Timestamp$/, "TIMESTAMP"],
  /* The Consensys plot time: the first sample's host time, then the device clock. The SDK's
     `Timestamp_Unix` is the same idea, and what the plot puts on a time-of-day axis. */
  [/^System_Timestamp_Plot$/, "Timestamp_Unix"],
  [/^Accel_LN_([XYZ])$/, "LN_ACCEL_$1"],
  [/^Accel_WR_([XYZ])$/, "WR_ACCEL_$1"],
  [/^Gyro_([XYZ])$/, "GYRO_$1"],
  [/^Mag_([XYZ])$/, "MAG_$1"],
  [/^Battery$/, "BATTERY"],
  [/^Pressure_/, "PRESSURE"],
  [/^Temperature_/, "TEMPERATURE"],
  [/^GSR_Skin_Conductance$/, "GSR"],
  [/^GSR_Skin_Resistance$/, "GSR_RESISTANCE"],
  [/^GSR_Range$/, "GSR_RANGE"],
  [/^Int_Exp_A(\d+)$/, "INT_EXP_ADC_A$1"],
  [/^Ext_Exp_A(\d+)$/, "EXT_EXP_ADC_A$1"],
  [/^(?:ExG|Test_CHIP)([12])_CH([12])_(16|24)BIT$/, "Exg$1_CH$2_$3Bit"],
  // Not signals: the host's own clocks and counters, and the battery's estimate.
  [
    /^(System_Timestamp|System_Timestamp_Plot_Zeroed|Packet_Reception_Rate_\w+|Event_Marker|Batt_Percentage|Clock .*)$/,
    null,
  ],
];

function sdkName(name) {
  for (const [pattern, replacement] of NAME_RULES) {
    if (pattern.test(name))
      return replacement === null ? null : name.replace(pattern, replacement);
  }
  return name;
}

/** Which of the core's columns go into each frame, under what name, unit and kind. */
function planFrames(channels) {
  const plan = [];
  channels.forEach((c, i) => {
    const kind = c.format === Format.CALIBRATED ? "cal" : "raw";
    const name = sdkName(c.name);
    // Timestamp_Unix is a calibrated time; a raw copy of it has no meaning to the plot.
    if (name === null || (name === "Timestamp_Unix" && kind === "raw")) return;
    plan.push({ i, name, unit: c.units, kind });
  });
  /* The raw counter first, as the SDK's own frames have it: the stats strip takes the first
     TIMESTAMP field as the device's ticks. */
  const raw = plan.findIndex((f) => f.name === "TIMESTAMP" && f.kind === "raw");
  if (raw > 0) plan.unshift(...plan.splice(raw, 1));
  return plan;
}

/**
 * Opens `transport`, hands the link to the core, and starts streaming. Resolves once the device
 * is streaming, with the means to stop; rejects, with the link closed again, if the handshake or
 * the start fails.
 *
 * @param {object} o
 * @param {LogAndStream} o.lib the core, from loadCore()
 * @param {object} o.sdk the SDK's namespace, for ObjectCluster
 * @param {object} o.transport the page's transport: closed, and nothing else subscribed to it
 * @param {string} o.deviceId each frame's device id
 * @param {{log: Function, warn: Function}} o.log
 * @param {(oc: object) => void} o.onFrame each sample, as an ObjectCluster
 * @param {(reason: string) => void} o.onEnded the stream ended without stop(): the link dropped
 *   or the core failed. The link is closed by then.
 */
export async function startCoreStream({
  lib,
  sdk,
  transport,
  deviceId,
  log,
  onFrame,
  onEnded,
}) {
  /* The SDK client has only just let the link go. Opened before anything below
     subscribes, so a late drop of the link it closed cannot end this one. */
  await openSettledLink(
    () => transport.connect(),
    () => transport.disconnect(),
    log,
    "opening the link for the core",
  );
  const p = lib.protocol();
  let plan = [];
  let timer;
  let closed = false;
  /** Set by stop(): a failure after it is the stop's to report, not onEnded's. */
  let stopping = false;
  let failure = null;
  let streamingSeen = false;
  // Writes go one at a time, in order.
  let writing = Promise.resolve();
  /** Resolvers waiting for a state, or for the session to fail. */
  let waiter = null;

  const settle = () => {
    if (!waiter) return;
    const state = p.state;
    if (failure !== null || state === State.FAILED)
      waiter.reject(new Error(failure ?? "the core failed"));
    else if (waiter.states.includes(state)) waiter.resolve(state);
    else return;
    waiter = null;
  };
  const waitFor = (states, ms) =>
    new Promise((resolve, reject) => {
      const t = setTimeout(() => {
        waiter = null;
        reject(
          new Error(
            `the core did not reach ${states.map((s) => nameOf(State, s)).join(" or ")} within ${ms} ms`,
          ),
        );
      }, ms);
      waiter = {
        states,
        resolve: (s) => (clearTimeout(t), resolve(s)),
        reject: (e) => (clearTimeout(t), reject(e)),
      };
      settle();
    });

  const onEvent = (e) => {
    switch (e.type) {
      case EventType.SAMPLE: {
        const oc = new sdk.ObjectCluster(deviceId);
        for (const f of plan) oc.add(f.name, e.values[f.i], f.unit, f.kind);
        oc.raw = e.packet;
        onFrame(oc);
        return;
      }
      case EventType.INITIALISED:
        plan = planFrames(p.channels);
        log.log(`core: ${e.message}`);
        return;
      case EventType.STATE_CHANGED:
        if (e.state === State.STREAMING) streamingSeen = true;
        return;
      case EventType.ERROR:
      case EventType.LINK_LOST:
        failure ??= e.message;
        log.warn(
          `core: ${nameOf(EventType, e.type).toLowerCase().replace("_", " ")}: ${e.message}`,
        );
        return;
      case EventType.DISCARDED:
        log.warn(`core: ${e.message}`);
        return;
      default:
        // BATTERY and STATUS: the page reads both through the SDK once it has the link back.
        return;
    }
  };

  const apply = (out) => {
    for (const w of out.writes) {
      writing = writing
        .then(() => transport.write(w))
        .catch((err) => {
          failure ??= `a write failed: ${err?.message ?? err}`;
          settle();
        });
    }
    for (const e of out.events) onEvent(e);
    schedule();
    settle();
    if (
      (failure !== null || p.state === State.FAILED) &&
      streamingSeen &&
      !stopping &&
      !closed
    ) {
      void close().then(() => onEnded(failure ?? "the core failed"));
    }
  };

  const schedule = () => {
    clearTimeout(timer);
    if (closed) return;
    const deadline = p.nextDeadline;
    if (deadline === null) return;
    timer = setTimeout(
      () => apply(p.tick()),
      Math.max(0, deadline - performance.now()),
    );
  };

  const unNotify = transport.onNotify((bytes) => {
    if (!closed) apply(p.receive(bytes));
  });
  const unDrop = transport.onDisconnect((reason) => {
    if (!closed) apply(p.linkLost(reason?.message ?? "the link dropped"));
  });

  async function close() {
    if (closed) return;
    closed = true;
    clearTimeout(timer);
    unNotify();
    unDrop();
    await writing;
    try {
      await transport.disconnect();
    } catch (err) {
      log.warn(`core: closing the link: ${err?.message ?? err}`);
    }
    p.close();
  }

  try {
    apply(p.connect());
    // The handshake: about a second, more if the device was left streaming.
    await waitFor([State.READY], 20000);
    log.log(
      `core: ready, ${p.samplingRate} Hz, ${plan.length} fields per frame`,
    );
    apply(p.startStreaming());
    await waitFor([State.STREAMING], 5000);
  } catch (err) {
    await close();
    throw err;
  }

  return {
    /** The sampling rate the core read from the device. */
    samplingRate: p.samplingRate,
    /** Stops the stream and closes the link. */
    async stop() {
      if (closed) return;
      stopping = true;
      if (p.state === State.STREAMING) {
        apply(p.stopStreaming());
        try {
          await waitFor([State.READY], STOP_TIMEOUT_MS);
        } catch (err) {
          log.warn(`core: ${err.message}; closing the link anyway`);
        }
      }
      await close();
    },
  };
}
