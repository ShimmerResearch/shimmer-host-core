#!/usr/bin/env node
/**
 * The React Native HIL on Android: opens the example app, already installed on the one phone adb
 * has, as logandstream://hil?unit=..., waits for the report line it logs (`SHIMMER-HIL {...}`),
 * and writes it, with this checkout's commit, to hil/out/<time>-react-native/report.json. Prints
 * the app's progress lines as they come and PASS, FAIL or NOT_COVERED per item; exits 1 if any item
 * failed, 2 if no report came.
 *
 *     npm run hil:android -- --unit Shimmer3R-2F31
 *     npm run hil:android -- --unit Shimmer3-3E36 --accel-tolerance 1.5 --items stream.rest
 *     npm run hil:android -- --unit Shimmer3R-2F31 --write --long      (the opt-ins)
 *
 * It installs nothing: build and install the app first (../README.md). The unit, lying still, must
 * be connected to nothing else.
 */

import { execFile } from "node:child_process";
import { mkdir, writeFile } from "node:fs/promises";
import { homedir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { parseArgs, promisify } from "node:util";

const APP = "shimmerresearch.logandstreamreactnative.example";
const REPORT = "SHIMMER-HIL ";
const LOG = "SHIMMER-HIL-LOG ";
const ROOT = new URL("../../../../../", import.meta.url);

/** The arguments, as a launch link and how long to wait for the report; throws on bad ones. */
export function parse(argv) {
  const { values } = parseArgs({
    args: argv,
    options: {
      unit: { type: "string" },
      write: { type: "boolean", default: false },
      long: { type: "boolean", default: false },
      items: { type: "string" },
      "accel-tolerance": { type: "string" },
      settle: { type: "string" },
      out: { type: "string" },
    },
  });
  if (!values.unit) throw new Error("usage: hil-android.mjs --unit <the start of its BLE name, e.g. Shimmer3R-2F31> [--write] [--long] [--items a,b] [--accel-tolerance 1.0] [--settle 8] [--out dir]");
  const query = [`unit=${encodeURIComponent(values.unit)}`];
  if (values.write) query.push("write=1");
  if (values.long) query.push("long=1");
  if (values.items) query.push(`items=${encodeURIComponent(values.items)}`);
  if (values["accel-tolerance"]) query.push(`accel=${encodeURIComponent(values["accel-tolerance"])}`);
  if (values.settle) query.push(`settle=${encodeURIComponent(values.settle)}`);
  // The quick items take about 4 minutes; a write adds 2, the 10-minute stream 11.
  const minutes = 10 + (values.write ? 5 : 0) + (values.long ? 12 : 0);
  return { url: `logandstream://hil?${query.join("&")}`, timeoutMs: minutes * 60000, out: values.out ?? null };
}

/** The report in logcat's text, or null if it has not come: the last `SHIMMER-HIL {` line's JSON. */
export function findReport(logcat) {
  let found = null;
  for (const line of logcat.split(/\r?\n/)) {
    const at = line.indexOf(REPORT);
    if (at >= 0 && line[at + REPORT.length] === "{") found = line.slice(at + REPORT.length);
  }
  return found === null ? null : JSON.parse(found);
}

/** The progress lines in logcat's text, without their prefix. */
export function progressLines(logcat) {
  return logcat.split(/\r?\n/).flatMap((line) => {
    const at = line.indexOf(LOG);
    return at >= 0 ? [line.slice(at + LOG.length)] : [];
  });
}

/** The report as written: the app's, with the commit and the phone's Android release this side
 * knows, the keys in hil/SPEC.md's order. The bench is "unnamed" and the operator empty: never a
 * name (hil/SPEC.md). */
export function finish(report, { commit, os }) {
  // eslint-disable-next-line no-unused-vars
  const { schema, kind, binding: _bi, subject, commit: _c, library, os: appOs, bench: _b, operator: _o, host: _h, created, duration_s, units, results, ...rest } = report;
  return {
    schema, kind, binding: "react-native", subject, commit, library, os: os || appOs || "Android",
    bench: "unnamed", operator: "", created, duration_s, units, results, ...rest,
  };
}

/** hil/out/<time>-react-native, the time as the other runners stamp it. */
export function outDir(root, now = new Date()) {
  const stamp = now.toISOString().replace(/[-:]/g, "").replace("T", "-").slice(0, 15);
  return join(root, "hil", "out", `${stamp}-react-native`);
}

function adbPath() {
  const sdk =
    process.env.ANDROID_HOME ??
    process.env.ANDROID_SDK_ROOT ??
    (process.platform === "win32"
      ? join(process.env.LOCALAPPDATA ?? "", "Android", "Sdk")
      : process.platform === "darwin"
        ? join(homedir(), "Library", "Android", "sdk")
        : join(homedir(), "Android", "Sdk"));
  return join(sdk, "platform-tools", process.platform === "win32" ? "adb.exe" : "adb");
}

async function commit(root) {
  const git = (...args) =>
    promisify(execFile)("git", ["-C", root, ...args]).then(
      (r) => r.stdout.trim(),
      () => "",
    );
  const head = await git("rev-parse", "HEAD");
  return head ? head + ((await git("status", "--porcelain", "--untracked-files=no")) ? "+dirty" : "") : "unknown";
}

async function main() {
  let args;
  try {
    args = parse(process.argv.slice(2));
  } catch (e) {
    console.error(e.message);
    process.exit(2);
  }
  const run = promisify(execFile);
  const adb = adbPath();
  const sh = (...a) => run(adb, a, { maxBuffer: 64 * 1024 * 1024 }).then((r) => r.stdout);

  await sh("shell", "am", "force-stop", APP);
  await sh("logcat", "-c");
  // adb shell joins its arguments into one command line for the phone's shell: quoted, so that
  // the link's & stays in it.
  await sh("shell", "am", "start", "-a", "android.intent.action.VIEW", "-d", `'${args.url}'`, "-n", `${APP}/.MainActivity`);
  console.log(`opened ${args.url}`);

  const until = Date.now() + args.timeoutMs;
  let shown = 0;
  let report = null;
  while (report === null && Date.now() < until) {
    await new Promise((r) => setTimeout(r, 2000));
    const text = await sh("logcat", "-d", "-s", "ReactNativeJS:V");
    const lines = progressLines(text);
    for (const line of lines.slice(shown)) console.log(`  ${line}`);
    shown = lines.length;
    report = findReport(text);
  }
  if (report === null) {
    console.error(`no report within ${args.timeoutMs / 60000} minutes`);
    process.exit(2);
  }
  if (report.error) {
    console.error(`the HIL mode could not run: ${report.error}`);
    process.exit(2);
  }

  const root = fileURLToPath(ROOT);
  const release = (await sh("shell", "getprop", "ro.build.version.release").catch(() => "")).trim();
  const written = finish(report, {
    commit: await commit(root),
    os: release ? `Android ${release}` : "",
  });
  const dir = args.out ?? outDir(root);
  await mkdir(dir, { recursive: true });
  await writeFile(join(dir, "report.json"), JSON.stringify(written, null, 2) + "\n");
  for (const r of written.results) console.log(`${r.status.toUpperCase().padEnd(12)} ${r.id}`);
  console.log(`report: ${join(dir, "report.json")}`);
  process.exit(written.results.some((r) => r.status === "fail") ? 1 : 0);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) await main();
