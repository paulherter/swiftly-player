// The pause the app puts on a playing title when it leaves the foreground moved into the core
// (`crates/swiftly-vm/src/lifecycle_gate.rs`, exposed as `AppLifecycle`): one state machine decides play, pause and
// jump-back from the app state, the route, the user's presses and the wall-clock length of the pause, for Apple and
// Android alike. The shells only forward events (see `AetherPlayerEngine`). This file stays empty on purpose.
