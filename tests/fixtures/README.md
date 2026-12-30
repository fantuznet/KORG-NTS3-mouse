# NTS-3 input fixtures

These CSV sequences are hand-written from the MIDI implementation. They
are **synthetic**. Keep recordings from actual hardware in separate files
with firmware version, operating system, MIDI channel, FX group and the
gesture described. Remove unrelated channels before sharing a recording.

| File | Expected result |
| --- | --- |
| `xy-depth.csv` | One diagonal relative move, one left click and one right click. Mirrored FX and a different channel are ignored. |
| `incomplete.csv` | Unrelated controls, malformed touch-on and partial coordinates cannot enable mouse control or move the pointer. |

## How to reproduce

1. Run `cargo test --locked --release reliability` to check the simulated
   MIDI input path, prompt shutdown on errors, optional heartbeat handling,
   rendering intervals and click suppression. Run `cargo test --locked
   --release` for the complete suite, including simulated UI gestures.
2. For a new regression, copy the **MIDI monitor** trace in preview, store it
   under a new filename, and add a test next to
   `performance_fixture_is_independent_of_redraw_batching` in
   [reliability.rs](../../src/reliability.rs). Use
   `replay(include_str!("../tests/fixtures/your-gesture.csv"), 1)` for one
   poll per event. The helper defaults to Total FX, channel 1, relative
   mode. Adapt the test configuration to the recording if needed.
3. Verify the expected actions with multiple polling intervals. Replay
   calls the production MIDI callback parser and a memory-only output
   recorder. It cannot instantiate the system mouse.

Files have four decimal fields, in chronological order. Timestamps are
elapsed milliseconds from the current session, channels range from 1 to
16, and controller and value range from 0 to 127. A 32-row trace may
start in the middle of a gesture. The CSV contains control changes only.
Disconnects, program changes, queue errors and clock/heartbeat traffic
are tested independently in the simulated transport.

The procedure follows the fixture and randomized input approach in
[OpenTheremin Bridge](https://github.com/fantuz/OpenTheremin-Bridge/tree/424f46ec893c50a8facfa0806773bc98d118a896/tests).
A passing replay checks the software's interpretation of those events.
Physical USB timing and repeated touches still need a real NTS-3.
