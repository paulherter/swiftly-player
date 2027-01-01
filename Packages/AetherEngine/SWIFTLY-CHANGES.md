# AetherEngine in Swiftly Player

This folder is [AetherEngine](https://github.com/superuser404notfound/AetherEngine) 7.58.0 (revision
7ea27bff8d8fb4a457d6e0042b0537eb31253583), modified by Swiftly Player on 2026-12-29. The license is unchanged: GNU LGPL
version 3 with the App Store / DRM exception in [LICENSE](LICENSE).

## Changes

- `Sources/AetherEngine/Video/H264AVIDisplayOrder.swift` (new): H.264 in AVI is shown in display order. AVI states no
  presentation times, so pictures appeared in the order they were decoded. The slots are now assigned by the picture order
  count of the bitstream.
- `Sources/AetherEngine/Demuxer/Demuxer.swift`, `armCompositionRepairIfNeeded()`: arms that repair.
- `Sources/AetherEngine/Video/CFRFrameGrid.swift` and `HLSSegmentProducer.swift`: backported phase-tracking frame grid
  from upstream AetherEngine 7.77.0 (PR #1139 / issue #1195) so constant-rate Matroska tracks whose frame rate sits
  slightly off 24000/1001 do not drift off the anchored grid and flicker at fragment boundaries.
- `Package.swift`: reduced to the library Swiftly Player uses.

Not included: the SMB library, `aetherctl`, the examples, the documentation and the upstream tests.

## Building and replacing it

It is an ordinary Swift package: `swift build` in this folder builds it alone, and the app compiles it with its other
packages (`Packages/SwiftlyAether` names it and switches its traits on). To use another version, change this folder or
name the original package in `Packages/SwiftlyAether/Package.swift`, then build the app as in `Documentation/Building.md`.
