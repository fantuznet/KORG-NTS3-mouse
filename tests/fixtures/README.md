# NTS-3 input fixtures

## Synthetic controls

These two sequences are hand-written from the MIDI implementation.

| File | Expected result |
| --- | --- |
| `xy-depth.csv` | One diagonal relative move, one left click and one right click. Mirrored FX and a different channel are ignored. |
| `incomplete.csv` | Unrelated controls, malformed touch-on and partial coordinates cannot enable mouse control or move the pointer. |

## Hardware gestures

[`gestures.csv`](gestures.csv) contains selected control changes from a
physical NTS-3 on Windows 11, MIDI channel 1, Total FX, in Perform mode.
The firmware version was not recorded. The operator touched the pad,
tapped the button while touching, lifted, then held the blinking button
and released it with the pad clear. The recordings establish effect states
for that gesture. They do not establish independent key-down or key-up events.

| Gesture | Observed reports |
| --- | --- |
| FX1 | CC105 freeze switched on during contact and off after lift. |
| FX2 | CC110 enabled the module, CC109 switched on and off, a separate pad stroke followed, then CC110 returned to off. |
| FX3 | CC114 enabled the module for the CC113 freeze test and returned to off afterward. |
| FX4 | CC117 was cleared first. A fresh freeze arrived in window 2. The subsequent release was captured in window 3. |
| PERFORM | CC103 HOLD switched on and off. The next stroke sent XY without a fresh CC102 touch-down. Its final lift sent CC102 off. |

The columns are `gesture,window,elapsed_ms,channel,cc,value`. Each gesture
is an independent scenario. The window number identifies a recording
session whose clock starts at zero. Preserve row order within a gesture,
including ties. Only compare timestamps within the same window. For FX4,
the interval between recordings is unknown.

The fixture preserves switch events and module coordinates within the
selected excerpts. For each of CC12, CC13, CC44 and CC45 it keeps the
first and last report between switches, in the original order. This
retains the first real coarse and fine coordinates and the delayed
post-HOLD lift. Missing intermediate motion makes this unsuitable for
measuring smoothness or throughput. No port identifiers or wall-clock
timestamps are included.

## How to reproduce

1. Run `cargo test --locked --release reliability` to check the simulated
   MIDI input path, prompt shutdown on errors, optional heartbeat handling,
   rendering intervals and click suppression. Run `cargo test --locked
   --release` for the complete suite, including simulated UI gestures.
2. For a four-column regression, copy the **MIDI monitor** trace in preview, store it
   under a new filename, and add a test next to
   `performance_fixture_is_independent_of_redraw_batching` in
   [reliability.rs](../../src/reliability.rs). Use
   `replay(include_str!("../tests/fixtures/your-gesture.csv"), 1)` for one
   poll per event. The helper defaults to Total FX, channel 1, relative
   mode. Adapt the test configuration to the recording if needed.
3. Verify the expected actions with multiple polling intervals. Replay
   calls the production MIDI callback parser and a memory-only output
   recorder. It cannot instantiate the system mouse.

Monitor traces have four decimal fields, in chronological order. Timestamps are
elapsed milliseconds from the current session, channels range from 1 to
16, and controller and value range from 0 to 127. A 32-row trace may
start in the middle of a gesture. The CSV contains control changes only.
Disconnects, program changes, queue errors and clock/heartbeat traffic
are tested independently in the simulated transport.

Keep physical recordings separate from synthetic fixtures. Remove unrelated
channels and document the firmware version if known, operating system,
MIDI channel, FX group and gesture.

The procedure follows the fixture and randomized input approach in
[OpenTheremin Bridge](https://github.com/fantuz/OpenTheremin-Bridge/tree/424f46ec893c50a8facfa0806773bc98d118a896/tests).
A passing replay checks the software's interpretation of those events.
Physical USB timing and repeated touches still need a real NTS-3.
