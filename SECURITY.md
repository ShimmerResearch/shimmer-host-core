# Security

## Reporting a vulnerability

Report a vulnerability privately, not in a public issue or pull request. On this repository's
**Security** tab, choose **Report a vulnerability**. The report goes to the maintainers alone.

Say in the report:

- what is affected: the core, the C ABI, a binding or an example app;
- the release tag or commit;
- the input or steps that show it, as small as you can make them.

## What counts

The library reads bytes that come from devices and from files, so it must hold up against any
input. These are vulnerabilities here:

- a crash, a hang or unbounded memory use from crafted input, through the core or the C ABI;
- a read or write outside a buffer in the C ABI or in a binding's native code;
- a binding or example app that runs or writes something its input should not be able to choose.

A fault in a device's firmware belongs to that firmware's repository. A dependency's own
vulnerability belongs to the dependency, unless this library's use of it is what exposes it.

## Supported versions

The library is a Pre-Alpha release. Fixes go to `main` and into the next release of each binding.
Earlier releases get no fixes of their own.
