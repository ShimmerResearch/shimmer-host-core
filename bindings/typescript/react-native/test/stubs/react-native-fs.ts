/**
 * The file module the example app writes its files with (@dr.pogodin/react-native-fs), in memory, for
 * the Node tests of the app's model (in `test/`): only the calls the app makes, and `files`, what
 * each path holds, for the tests to read.
 */

export const DocumentDirectoryPath = "/documents";
export const ExternalDirectoryPath = "/external";

/** Each file's bytes by its path; each folder made. */
export const files = new Map<string, Uint8Array>();
export const folders = new Set<string>();

const encoder = new TextEncoder();
const decoder = new TextDecoder();
const bytesOf = (data: string | ArrayBuffer): Uint8Array => (typeof data === "string" ? encoder.encode(data) : new Uint8Array(data.slice(0)));

function held(path: string): Uint8Array {
  const b = files.get(path);
  if (!b) throw new Error(`ENOENT: ${path}`);
  return b;
}

export async function exists(path: string): Promise<boolean> {
  return files.has(path) || folders.has(path);
}

export async function mkdir(path: string): Promise<void> {
  const parts = path.split("/");
  for (let i = 1; i <= parts.length; i++) folders.add(parts.slice(0, i).join("/"));
}

export async function writeFile(path: string, data: string | ArrayBuffer): Promise<void> {
  files.set(path, bytesOf(data));
}

export async function appendFile(path: string, text: string): Promise<void> {
  const before = files.get(path) ?? new Uint8Array(0);
  const add = encoder.encode(text);
  const next = new Uint8Array(before.length + add.length);
  next.set(before);
  next.set(add, before.length);
  files.set(path, next);
}

export async function readFile(path: string, encoding: "utf8" | "ArrayBuffer"): Promise<string | ArrayBuffer> {
  const b = held(path);
  return encoding === "utf8" ? decoder.decode(b) : b.slice().buffer;
}

export async function stat(path: string): Promise<{ size: number }> {
  return { size: held(path).length };
}

/** Writes `data` at `offset`, the file grown to take it. */
export async function write(path: string, data: ArrayBuffer, offset: number): Promise<void> {
  const before = held(path);
  const add = new Uint8Array(data);
  const next = new Uint8Array(Math.max(before.length, offset + add.length));
  next.set(before);
  next.set(add, offset);
  files.set(path, next);
}
