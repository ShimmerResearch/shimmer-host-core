# NeuroLynQ

> **In development.** None of this is on `main` yet. It is being built in one draft pull request,
> [#231](https://github.com/ShimmerResearch/shimmer-host-core/pull/231) (DEV-1726). When that
> merges, this page will describe what it adds, as the other device pages do.

NeuroLynQ is a multi-node system. A host polls its nodes over an IEEE 802.15.4 radio through the
Span, a USB radio dongle. A node is a ShimmerGQ, or a Verisense running NeuroLynQ's node firmware.
Each node logs to its own storage, which a host reads back over the node's own link: a ShimmerGQ in
its dock, or a Verisense node over USB.

NeuroLynQ's host library is moving into shimmer-host-core, built the way the rest of it is. That
means I/O-free state machines behind the C ABI, held to bytes captured from real Spans and nodes,
with conformance traces that the bindings replay.

## What is coming

| Piece | What a host gets |
|---|---|
| The Span (`SpanProtocol`) | The Span identified; its radio settings read, written and read back; a spectrum scan; a command sent to one node or to every node, and the nodes' readings and statuses |
| A node over its own link (`NodeProtocol`) | A docked ShimmerGQ, or a Verisense node over USB: its identity, battery and clock, its configuration memory, its radio settings, its LED, and a Verisense node's bootloader |
| A node's storage | A Verisense node's logged sessions listed, downloaded and erased, and each downloaded file checked before it is filed in NeuroLynQ's Backup tree |
| A trial's plan | The band surveyed, each Span given a quiet channel, and the nodes dealt across the Spans and numbered into their reply slots |
| A port probe | What is at the other end of a serial port: a Span, a node, a Verisense, a Verisense's bootloader, or nothing |

The Span and the nodes all speak the dock protocol's `$` framing over their wired links, the same
framing a Shimmer3R speaks over USB-C ([SHIMMER3_DOCKS.md](SHIMMER3_DOCKS.md)). So they reuse the
library's dock framing rather than a framing of their own.

## The references

- **The firmware**: the ShimmerGQ node and the SR9 Span in shimmerGQ-firmware, and the Verisense
  node and the nRF52840 Span in verisense-firmware. Its NeuroLynQ documents are
  [architecture](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_NEUROLYNQ_ARCHITECTURE.md),
  [radio protocol](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_NEUROLYNQ_RADIO_PROTOCOL.md),
  [dock protocol](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_NEUROLYNQ_DOCK_PROTOCOL.md) and
  [storage](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_NEUROLYNQ_STORAGE.md). Both repositories are private.
- **The NeuroLynQ desktop application's Java Span driver**, for the order and timing of the
  requests it sends, where it agrees with the firmware.
