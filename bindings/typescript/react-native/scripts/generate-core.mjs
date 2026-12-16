// Writes cpp/NativeCoreFunctions.cpp from the core's C header (include/shimmer_host_core.h): a
// JSI function for each C function, named as the TypeScript binding's `Core` names it (without the
// shimmer_host_core_ prefix, in camel case; `new` and `free` as protocolNew and protocolFree), its
// arguments and result converted by their C types as NativeCoreSupport.h converts them.
//
//   node scripts/generate-core.mjs           writes it
//   node scripts/generate-core.mjs --check   exits 1 if it is not what would be written
//
// Run it whenever the header changes; test/core.test.ts holds the file to the header and to `Core`.

import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath, pathToFileURL } from "node:url";

const PREFIX = "shimmer_host_core_";
/** WebAssembly's alone: memory for its arguments. */
const SKIPPED = new Set(["buffer_alloc", "buffer_free"]);
/** The C ABI's opaque types, as NativeCoreSupport.h's Kind names them. */
export const KINDS = {
  ShimmerLogAndStream: "Protocol",
  ShimmerLogAndStreamConfiguration: "Configuration",
  ShimmerLogAndStreamSdDataFile: "SdDataFile",
  ShimmerVerisenseMessages: "VerisenseMessages",
  ShimmerVerisenseConfig: "VerisenseConfig",
  ShimmerVerisenseStream: "VerisenseStream",
  ShimmerVerisenseFiles: "VerisenseFiles",
  ShimmerVerisenseBlock: "VerisenseBlock",
  ShimmerIf820Update: "If820Update",
  ShimmerLogAndStreamDock: "Dock",
  ShimmerSmartDock: "SmartDock",
  ShimmerLogAndStreamSdSession: "SdSession",
  ShimmerFactoryTestReport: "FactoryTestReport",
  ShimmerVerisenseSession: "VerisenseSession",
  ShimmerVerisenseConnectRetry: "VerisenseConnectRetry",
  ShimmerVerisenseDfu: "VerisenseDfu",
  ShimmerVerisenseDfuAttempts: "VerisenseDfuAttempts",
  ShimmerVerisenseCalibration: "VerisenseCalibration",
  ShimmerFileRecords: "FileRecords",
  ShimmerRecordedSensor: "RecordedSensor",
  ShimmerReconnector: "Reconnector",
  ShimmerNeuroLynqSpan: "Span",
  ShimmerNeuroLynqNode: "Node",
  ShimmerNeuroLynqGqFile: "GqFile",
  ShimmerNeuroLynqNodeBackupPlan: "NodeBackupPlan",
  ShimmerNeuroLynqSlotFit: "SlotFit",
  ShimmerNeuroLynqSpectrumSurvey: "SpectrumSurvey",
  ShimmerNeuroLynqTrialPlan: "TrialPlan",
  ShimmerNeuroLynqPortProbe: "PortProbe",
};
/** Handles another lends rather than the app owning: a stream's one block (a new one ends the last),
 * and the files' blocks. */
const LENT = { verisense_stream_block: { onlyOne: true }, verisense_files_block: { onlyOne: false } };
/** Calls after which a lender's earlier blocks may be gone: the header's "a new stream starts
 * afresh" and "reads every file read so far again". */
const ENDS_LENT = new Set(["verisense_stream_decode", "verisense_files_read", "verisense_files_recover_rtc"]);
/** The fixed arrays write_calibration takes, and the NeuroLynQ spectrum (86 points), by parameter
 * name. */
const DOUBLE_ARRAYS = { offset: 3, sensitivity: 3, alignment: 9, spectrum: 86 };

/** `Core`'s name for a C function. */
export function jsName(cName) {
  // Core's names are those of C ABI 43: a LogAndStream call's without `logandstream_`, and a
  // base's `smartDock*`.
  let n = cName.slice(PREFIX.length);
  if (n.startsWith("logandstream_")) n = n.slice("logandstream_".length);
  if (n.startsWith("smartdock_")) n = "smart_dock_" + n.slice("smartdock_".length);
  if (n === "new") return "protocolNew";
  if (n === "free") return "protocolFree";
  const [first, ...rest] = n.split("_");
  return first + rest.map((p) => p.charAt(0).toUpperCase() + p.slice(1)).join("");
}

/** Every function the header declares: its return type, name and parameters. */
export function parseHeader(header) {
  const code = header.replace(/\/\*[\s\S]*?\*\//g, "");
  const found = [];
  const re = new RegExp(`^([A-Za-z][^;{}#]*?\\b${PREFIX}\\w+\\s*\\([^;]*?\\))\\s*;`, "gm");
  for (const m of code.matchAll(re)) {
    const decl = m[1].replace(/\s+/g, " ").trim();
    const open = decl.indexOf("(");
    const head = decl.slice(0, open).trim();
    const name = head.slice(head.indexOf(PREFIX)).trim();
    const ret = head.slice(0, head.indexOf(PREFIX)).trim();
    const inner = decl.slice(open + 1, -1).trim();
    const params =
      inner === "void" || inner === ""
        ? []
        : inner.split(",").map((p) => {
            const t = p.trim();
            const pm = /^(.*?)(\w+)$/.exec(t);
            if (!pm) throw new Error(`${name}: cannot read the parameter "${t}"`);
            return { type: pm[1].replace(/\s*\*\s*/g, " *").trim(), name: pm[2] };
          });
    found.push({ decl, ret: ret.replace(/\s*\*$/, " *").trim(), name, params });
  }
  return found;
}

const handleKind = (type) => {
  const m = /^(Shimmer\w+) \*$/.exec(type);
  if (!m) return null;
  const kind = KINDS[m[1]];
  if (!kind) throw new Error(`the C type ${m[1]} has no Kind: add it to KINDS and NativeCoreSupport.h`);
  return kind;
};

/** One C function as C++: its JSI function. */
function emitFunction(f) {
  const short = f.name.slice(PREFIX.length);
  const js = jsName(f.name);
  const lines = [];
  const call = [];
  let argc = 0;
  let outLen = false;
  let outValue = false;
  /** Out-parameters of any other kind (ABI 32): the return code comes back with them, in an array. */
  const outs = [];
  let firstHandle = null;
  for (let i = 0; i < f.params.length; i++) {
    const p = f.params[i];
    const next = f.params[i + 1];
    const kind = handleKind(p.type);
    if (kind) {
      lines.push(`  auto* ${p.name}_ = static_cast<${p.type.replace(" *", "")}*>(h.get(args, ${argc}, Kind::${kind}));`);
      if (firstHandle === null) firstHandle = argc;
      call.push(`${p.name}_`);
      argc++;
    } else if (p.type === "const uint8_t *" && next && next.type === "uint32_t") {
      lines.push(`  Bytes ${p.name}_(args, ${argc});`);
      call.push(`${p.name}_.data()`, `${p.name}_.size()`);
      argc++;
      i++;
    } else if (p.type === "const char *") {
      lines.push(`  std::string ${p.name}_ = args.text(${argc});`);
      call.push(`${p.name}_.c_str()`);
      argc++;
    } else if (p.type === "const double *") {
      const count = DOUBLE_ARRAYS[p.name];
      if (!count) throw new Error(`${f.name}: how many doubles ${p.name} holds is not known: add it to DOUBLE_ARRAYS`);
      lines.push(`  Doubles ${p.name}_(args, ${argc}, ${count});`);
      call.push(`${p.name}_.data()`);
      argc++;
    } else if (p.type === "uint32_t *" && i === f.params.length - 1) {
      outLen = true;
      call.push("&outLen");
    } else if (p.type === "int64_t *" && i === f.params.length - 1) {
      outValue = true;
      call.push("&outValue");
    } else if (["int32_t *", "double *", "const char * *"].includes(p.type)) {
      const name = `out_${p.name}`;
      const [type, zero] = { "int32_t *": ["int32_t", "0"], "double *": ["double", "0"], "const char * *": ["const char*", "nullptr"] }[p.type];
      outs.push({ name, declaration: `${type} ${name} = ${zero};` });
      call.push(`&${name}`);
    } else {
      const reader = { uint32_t: "u32", int32_t: "i32", uint64_t: "u64", int64_t: "i64", double: "f64" }[p.type];
      if (!reader) throw new Error(`${f.name}: no conversion for the parameter type "${p.type}"`);
      call.push(`args.${reader}(${argc})`);
      argc++;
    }
  }
  const cCall = `${f.name}(${call.join(", ")})`;
  const body = [`  Args args(rt, "${js}", a, n, ${argc});`, ...lines];
  // The functions that take no handle and make none leave the table alone.
  const usesHandles = firstHandle !== null || handleKind(f.ret) !== null;
  if (!usesHandles) body.push("  (void)h;");
  if (ENDS_LENT.has(short)) body.push(`  h.endLent(args.handle(${firstHandle}));`);
  if (outLen) body.push("  uint32_t outLen = 0;");
  if (outValue) body.push("  int64_t outValue = 0;");
  for (const o of outs) body.push(`  ${o.declaration}`);
  const retKind = handleKind(f.ret);
  if (f.ret === "void") {
    body.push(`  ${cCall};`);
    if (/(^|_)free$/.test(short)) body.push(`  h.remove(args.handle(${firstHandle}));`);
    body.push("  return jsi::Value::undefined();");
  } else if (retKind) {
    const lent = LENT[short];
    body.push(
      lent
        ? `  return h.lend(Kind::${retKind}, ${cCall}, args.handle(${firstHandle}), ${lent.onlyOne});`
        : `  return h.own(Kind::${retKind}, ${cCall});`,
    );
  } else if (f.ret === "const char *") {
    body.push(`  return text(rt, ${cCall});`);
  } else if (f.ret === "const uint8_t *") {
    if (!outLen) throw new Error(`${f.name} returns bytes with no length out-parameter`);
    body.push(`  const uint8_t* out = ${cCall};`, "  return bytes(rt, out, outLen);");
  } else if (f.ret === "const double *") {
    if (!outLen) throw new Error(`${f.name} returns doubles with no count out-parameter`);
    body.push(`  const double* out = ${cCall};`, "  return doubles(rt, out, outLen);");
  } else if (outs.length) {
    body.push(`  ${f.ret} code = ${cCall};`, `  return outputs(rt, code, ${outs.map((o) => o.name).join(", ")});`);
  } else if (outValue) {
    body.push(`  ${f.ret} code = ${cCall};`, "  return pair(rt, code, outValue);");
  } else if (["int32_t", "uint32_t", "int64_t", "uint64_t", "double"].includes(f.ret)) {
    body.push(`  return number(${cCall});`);
  } else {
    throw new Error(`${f.name}: no conversion for the return type "${f.ret}"`);
  }
  return {
    js,
    argc,
    text: [
      `// ${f.decl}`,
      `jsi::Value ${js}(jsi::Runtime& rt, Handles& h, const jsi::Value* a, size_t n) {`,
      ...body,
      "}",
    ].join("\n"),
  };
}

/** The whole of cpp/NativeCoreFunctions.cpp, from the header's text. */
export function generate(header) {
  const functions = parseHeader(header).filter((f) => !SKIPPED.has(f.name.slice(PREFIX.length)));
  const emitted = functions.map(emitFunction);
  const frees = Object.entries(KINDS).map(([type, kind]) => {
    const free = functions.find(
      (f) => /(^|_)free$/.test(f.name.slice(PREFIX.length)) && f.params.length === 1 && f.params[0].type === `${type} *`,
    );
    return free
      ? `    case Kind::${kind}:\n      ${free.name}(static_cast<${type}*>(ptr));\n      return;`
      : `    case Kind::${kind}:\n      return;  // lent, never owned`;
  });
  return [
    "// Generated by scripts/generate-core.mjs from include/shimmer_host_core.h: do not edit.",
    "// A JSI function for each function of the C ABI, as the TypeScript binding's `Core` names it.",
    "",
    '#include "NativeCoreSupport.h"',
    "",
    "namespace shimmer {",
    "",
    "namespace {",
    "",
    emitted.map((e) => e.text).join("\n\n"),
    "",
    "}  // namespace",
    "",
    "const CoreFunction kCoreFunctions[] = {",
    ...emitted.map((e) => `    {"${e.js}", ${e.argc}, ${e.js}},`),
    "};",
    "",
    `const size_t kCoreFunctionCount = ${emitted.length};`,
    "",
    "void freeOwned(Kind kind, void* ptr) {",
    "  switch (kind) {",
    ...frees,
    "  }",
    "}",
    "",
    "}  // namespace shimmer",
    "",
  ].join("\n");
}

export const HEADER_PATH = new URL("../../../../include/shimmer_host_core.h", import.meta.url);
export const OUTPUT_PATH = new URL("../cpp/NativeCoreFunctions.cpp", import.meta.url);

// Run as a script, not imported by the tests. The script's path as a URL, so that it matches on
// Windows too, where `file://` and the path ("C:\...") is not a URL.
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const text = generate(readFileSync(HEADER_PATH, "utf8"));
  if (process.argv.includes("--check")) {
    let current = "";
    try {
      current = readFileSync(OUTPUT_PATH, "utf8");
    } catch {}
    if (current !== text) {
      console.error("cpp/NativeCoreFunctions.cpp is not what the header makes: run npm run generate");
      process.exit(1);
    }
    console.log("cpp/NativeCoreFunctions.cpp is what the header makes");
  } else {
    writeFileSync(OUTPUT_PATH, text);
    console.log(`wrote ${fileURLToPath(OUTPUT_PATH)}`);
  }
}
