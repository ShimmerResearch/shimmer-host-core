# C ABI 41, a Verisense NeuroLynQ node's storage: its sessions listed, read and downloaded into the Backup tree

- **When:** 2026-12-10
- **Commit:** this change, on the merge of a trial's plan and the port probe (`475bd92b`), which is on the merge of a
  node's files (`38b4ddb2`)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (the GNU host) and the `wasm32-unknown-unknown` target; Node 24.16.0, TypeScript
  7.0.2

What changed:

- **`NodeProtocol`'s storage calls** (`src/neurolynq/node.rs`, `src/neurolynq/node/storage_job.rs`), for the
  storage component a Verisense node answers (0x0C, verisense-firmware `docs/VERISENSE_NEUROLYNQ_STORAGE.md` §7):
  INFO, one session, a session's files (40 at a time), the whole listing, one READ window, a file read whole, a
  download of every session into NeuroLynQ's Backup tree, ERASE and FORMAT. A READ is a burst: the library listens
  until the END, a gap of 1 s or the window's budget, and keeps what came in order. A file read whole asks again
  from the first byte it does not hold, and fails (READ_FAILED) after six windows running bring nothing usable. A
  download checks each file against its plan before handing it over (REFUSED if one fails) and erases nothing. A
  format polls INFO every 250 ms for up to 120 s. A ShimmerGQ has no storage on its dock link, so each call to one
  is NOT_SENT.
- **A node's frames may be as long as a byte says.** The node's link used the Shimmer3 dock's length limit (133),
  under which every full READ frame (LEN 255: 8 bytes of handle, file and offset, and 245 of data) and a FILES page
  of 40 files (LEN 247) were junk. The node protocol's own spec sizes its buffers for a LEN of 255
  (`docs/VERISENSE_NEUROLYNQ_DOCK_PROTOCOL.md` §2), so the node's link now takes any; the Shimmer dock and the Span
  keep 133.
- **C ABI 41, added to:** nine calls (`shimmer_host_core_node_read_storage_info` to `_format_storage`), eight
  events (NODE_STORAGE_INFO 53 to NODE_STORAGE_FILE 60), the outcomes REFUSED (10) and READ_FAILED (11), the
  requests 11 to 19, and INFO's 18 value indexes. Only the TypeScript binding carries the node.
- **Six storage traces** in `conformance/staged-traces/node/` (`node_storage_*`), written by
  `tests/neurolynq_node_storage.rs` and replayed by `tests/abi.rs`, `run_traces.mjs` and the TypeScript binding.
  Their bytes are built from the storage spec by the test's simulation of a node, with its files laid out as a GQ
  writes them.
- **TypeScript:** `NodeProtocol`'s nine storage methods and their events; `NodeSession`'s, whose `NodeReply` gathers
  what they read (`storage`, `sessions`, `files`, `window`, `data`, `plan`, `downloaded`). React Native's generated
  core gained the nine functions.

## Tests

| Run | Result |
|---|---|
| `cargo test --release --no-fail-fast` | 2,261 passed in 128 test binaries (2,220 before: `tests/neurolynq_node_storage.rs`'s 41 are new) |
| `cargo clippy --release --all-targets -- -D warnings`; the release and `wasm32-unknown-unknown` builds | clean once three needless clones of `Copy` values in `storage_job.rs`, which its first run found, were dropped; built |
| WebAssembly, `node conformance/run_traces.mjs` | 394 of 394 traces, 24 of 24 staged traces (8 of the Span, 16 of the node) and 9 of 9 Verisense vector files replayed identically (ABI 41) |
| TypeScript, `npm run typecheck`, `npm run build`, `npm test` | typecheck clean, built; 718 of 718 (710 before: the 6 storage traces, and `test/nodeSession.test.ts`'s download from a node answering as its trace does and a GQ's storage calls not sent, are new) |
| React Native, `node scripts/generate-core.mjs --check` and `npm test` | the generated core is what the header makes; 70 of 70 |

`tests/neurolynq_node_storage.rs` runs each call against a simulated node that can lose, damage or withhold frames,
send an END for another read, give a CRC-32 the bytes contradict, report a NAND error, size a file otherwise, stay
FORMATTING, refuse a session or leave a write unanswered.

Its first run failed 22 of 41. Six were its traces, not yet written. Eleven came from the length limit above, a
fault in the library. The other five were mistakes in the test, each fixed to match the spec and the library:

- the INFO request's CRC was written out by hand, wrongly;
- ERASE and FORMAT were expected without the spec's `'E' 'R' 'A' 'S'` and `'F' 'R' 'M' 'T'`;
- a file was expected to be read in three windows, where the second already reaches its end;
- an orphaned store's refusal was expected to say "orphaned".

The simulated node now refuses (BAD_ARG) an ERASE or FORMAT without its word, as the node does.

## Not run

**No Verisense node was run:** the bench has no Verisense running NeuroLynQ's node firmware. The storage calls are
tested against the spec, through the simulation and its traces, and not yet against a node. The Java, Python, C#,
Dart and Swift suites were not run again. None of them carries the node, and nothing they use changed: the header
only gained declarations and defines.
