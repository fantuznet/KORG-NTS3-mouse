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

## Windows v0.1.2

The [physical test results](../../README.md#windows-11-hardware-results)
come from the published Windows x64 build, a USB-connected NTS-3 KAOSS PAD
kit and Windows 11 MIDI Services. The kit sent Total FX on MIDIIN2, channel
1. The firmware version was not recorded. The shortcuts use effect freeze
and HOLD states. The recordings below extend the earlier shortcut checks
with pointer, drawing, routing and reset tests.

Run the Windows capture regressions on any supported platform with
`cargo test --locked --release windows_v012`. No controller, MIDI loopback
or desktop permissions are needed. The tests use a simulated clock and
memory-only outputs.

| File | Events | What the regression checks |
| --- | ---: | --- |
| [absolute.csv](windows-v012/absolute.csv) | 1,184 | Five contacts, zero clicks and a stationary pointer between contacts. |
| [draw.csv](windows-v012/draw.csv) | 421 | Two distinct drags inside the centred 25% area. Each starts with a move before the press and ends with a release. |
| [fx4-input.csv](windows-v012/fx4-input.csv) | 1,210 | Two axes, the depth strip, fine values and four touch/lift pairs at their recorded times. |
| [fx4-received.csv](windows-v012/fx4-received.csv) | 452 | Every byte of the default route must match the independent virtual-port receiver in arrival order. |
| [perform.csv](windows-v012/perform.csv) | 28 | From MIDI preview, HOLD immediately parks the layout in Neutral. Clearing HOLD alone cannot rearm it. The delayed lift restores readiness. |

Each file uses the monitor header `elapsed_ms,channel,cc,value`. These
longer recordings came from independent listeners. We removed the input
port index and subtracted the first event time in each excerpt. Row order,
including ties, is significant. The first four files retain every control
change in their respective test windows. For PERFORM, we kept every switch
and the first and last value of each axis controller between switches, as
in the earlier gesture fixture. No clock traffic or host identifiers are
included.

**Pointer and pen.** The browser recorded closest passes at (958, 539),
(930, 308), (1404, 533), (474, 536) and (924, 832) in contact order.
The last position was (956, 882). These screen coordinates are independent
of the replay code. The drawing contacts lasted 1,083 ms and 1,104 ms,
separated by 792 ms. Keyboard state is absent from the MIDI data, so the
Shift preview check remains a manual observation.

**Forwarding.** The receiver recorded 138 X (CC12), 182 Y (CC13), 124
depth (CC14) and eight touch (CC102) messages. The 758 fine values
(CC44/45/46) stay out of the 7-bit route. The receiver and input clocks
started separately. Their timestamps cannot measure latency.

**HOLD recovery.** CC103 went high at 542 ms and low at 20,557 ms.
The reset swipe sent XY without a new touch-on. CC102 finally went low
at 26,868 ms. The replay surrounds this excerpt with simulated FX4
selections to check that the verified shortcuts survive the reset.

### FX1 before and after restart

The [live FX1 check](../../README.md#live-fx1-check) used Relative mouse
at 0.50× with smoothing and FX DEPTH clicks off. We selected Relative in
the app. The earlier Pad + FX1 test verified the shortcut separately.
Run just these tests with `cargo test --locked --release windows_v012_fx1`.

| Recording | Events | Contacts | What it contains |
| --- | ---: | ---: | --- |
| [Before restart](windows-v012/fx1-before-restart.csv) | 821 | 3 | Three consecutive stationary holds on the left side in preview. |
| [After restart](windows-v012/fx1-after-restart.csv) | 602 | 15 | Five consecutive centre, left, right groups in preview. |
| [FX1 web session](windows-v012/fx1-web.csv) | 2,296 | 13 | Both live passes and the intervening preview sweep, with zero reported drops. |

These are three independent recordings from 1 January 2027 (UTC). Each
file keeps every control change in its window, including fine values and
ties. We removed the port index and subtracted the first timestamp.
The preview excerpts start on touch and end on release. The web session
also retains ten CC14/46 strip messages between contacts 9 and 10.

**Measuring the pull.** Compare the last coarse X (CC12) known 100 ms
before release with the last X preceding CC102 = 0. Before restart the
pairs were **21 → 80, 28 → 86 and 20 → 88**. The last two updates share
the millisecond of release but arrived first. Keep the original row order.
After restart the absolute difference was at most two units in both
recordings. All five left-side preview holds ended with zero net change
over that interval.

**Reading the trail.** The first pass covered contacts 1–8. Contact 9
swept X from 0 to 127 and back in preview. Contacts 10–13 produced the
final right, up, left trail, with two distinct touches moving up. Chrome
reported largest steps of 5 and 65 CSS pixels and zero canvas clicks
on both passes. The page measures pointer events from any mouse. Only
the MIDI recording identifies the lifts.

**Regression coverage.** The [FX1 tests](../../src/reliability/relative.rs)
run the real mapper with one session per file at 1, 8, 16 and 33 ms polling
intervals. They check that the pointer stays put between contacts and
that no clicks occur, even when depth messages arrive. The first test
pins the faulty values to the input so a future filter can suppress them.
The recovered recordings check for sudden horizontal steps on re-touch.
The last four movements are compared using a 1920 × 1080 reference screen
before Windows pointer processing. They are independent of Chrome's
reported distances.

### Live FX2 positioning

For the [FX2 web check](../../README.md#live-fx2-check) on 1 January 2027,
we selected Absolute in the Windows v0.1.2 app with smoothing and FX DEPTH
off. Chrome showed **5/5 targets, 0 clicks** on a 1920 × 1080 display.
The earlier [absolute.csv](windows-v012/absolute.csv) came from the
Pad + FX2 shortcut test. This run contains no FX button messages.

The listener recorded 1,976 control changes across 12 contacts and
reported zero drops. [fx2-web.csv](windows-v012/fx2-web.csv) contains
all **961** messages from contacts 8–12, the five matching the web check.
We removed the port column and subtracted the first touch time. Preserve
arrival order, including ties. The excerpt spans 11,851 ms on channel 1
and retains both coarse and fine coordinates (CC12/44 and CC13/45) and
five CC102 touch and release pairs.

| Target in contact order | Target centre | First mapped point | Closest hit in Chrome | Last mapped point | Coarse X before lift |
| --- | --- | --- | --- | --- | --- |
| Centre | 960, 540 | 958, 461 | 958, 543 | 995, 522 | 67 → 66 |
| Right | 1440, 540 | 1764, 544 | 1441, 510 | 1441, 508 | 96 → 96 |
| Upper | 960, 270 | 1093, 181 | 961, 261 | 935, 252 | 62 → 62 |
| Left | 480, 540 | 97, 541 | 485, 541 | 480, 561 | 32 → 32 |
| Lower | 960, 810 | 958, 885 | 960, 799 | 960, 751 | 64 → 64 |

Chrome stored the closest pass to each centre and showed the final
pointer at (960, 751). The first and last points for each contact come
from the MIDI coordinates. The last column compares CC12 at 100 ms
before release with the last value before lift, as in the FX1 check.
No contact showed a large rightward pull in that interval.

Run `cargo test --locked --release windows_v012_fx2`. The
[desktop replay](../../src/desktop.rs) checks the first, closest and
last points at 1, 8, 16 and 33 ms polling intervals. It rejects clicks,
drags and relative movement. The [input tests](../../src/reliability.rs)
check the five X comparisons and verify that the simulated pointer stays
still between contacts and after the final release.

### Live FX3 drawing

For the [FX3 canvas check](../../README.md#live-fx3-check) on 1 January
2027, we selected Draw in the Windows v0.1.2 app with Absolute positioning,
smoothing off and a centred 25% × 25% area. The earlier
[draw.csv](windows-v012/draw.csv) covers the original two-stroke check
after selecting Pad + FX3. This run used the app controls.

| Phase | Physical contacts | MIDI messages | Chrome strokes | Releases | Interrupted |
| --- | ---: | ---: | ---: | ---: | ---: |
| Two separate lines | 2 | 538 | 2 | 2 | 0 |
| Three more lines | 3 | 418 | 5 | 5 | 0 |
| Three Shift holds during one touch | 1 | 2,077 | 9 | 9 | 0 |

Contacts and messages are per phase. Chrome counters are cumulative.
The first two contacts lasted 1,728 and 1,666 ms with a 417 ms gap.
The operator saw two separate colours without a connecting line. During
the last contact, the operator confirmed three Shift holds and saw a gap
while repositioning. The adapter also finished at nine strokes and pen up.
When we later brought Chrome forward, earlier marks were no longer visible
although the counters remained. The cause is unknown.

**Recording.** [fx3-web.csv](windows-v012/fx3-web.csv) contains all 3,033
live control changes. We excluded two preview touches, removed the port
column and subtracted the first live touch time. The file preserves the
pauses between phases and the order of messages with equal timestamps.
The listener reported zero drops. The last CC102 pair spans 72,001 to
84,726 ms, one 12,725 ms contact. The kit sent only X (CC12/44), Y
(CC13/45) and touch (CC102). No keyboard timing was recorded.

**Replay.** Run `cargo test --locked --release windows_v012_fx3`.
The [desktop tests](../../src/desktop.rs) replay one continuous session
at 1, 8, 16 and 33 ms polling intervals. Without modifiers the six
touches produce six strokes. The tests check the first and last mapped
points on a 1920 × 1080 reference display, every move inside the drawing
area, positioning before pressing, and silence between contacts.

The [replay helper](../../src/reliability.rs) simulates holding Shift
at 1,010–2,010, 4,510–5,510 and 9,010–10,010 ms **relative to the final
touch**. We chose these intervals to exercise motion right, left and
right again. With Shift the same pointer path produces four strokes
during that contact. Each gap covers over 100 horizontal pixels with
the button up. These checks exercise the adapter in memory. Canvas
rendering and physical keyboard timing require a live check.

### Live FX4 receiver

On 1 January 2027 (UTC) we ran the [live FX4 check](../../README.md#live-fx4-check)
in Chrome with the Windows v0.1.2 app. We selected MIDI in the app for
this run. The earlier 452-message run covered the Pad + FX4 shortcut.

Two listeners recorded the same session independently. Both files use
the four-column format above, with each clock starting at its first event.
They preserve every control change in arrival order, including timestamp
ties. Neither file contains device identifiers or MIDI clock traffic.

- [Kit input](windows-v012/fx4-web-input.csv) contains 1,733 events from
  MIDIIN2, including 1,038 fine values on CC44, CC45 and CC46.
- [Virtual cable](windows-v012/fx4-web-received.csv) contains 647 events
  recorded from loopMIDI alongside Chrome. The port reported 1,941 bytes.
  The input monitor reported zero drops and the receiver reported no errors.

| Control | Forwarded | Range | Last Chrome reading |
| --- | ---: | ---: | ---: |
| X · CC12 | 214 | 0–123 | 58 |
| Y · CC13 | 251 | 3–120 | 41 |
| FX DEPTH · CC14 | 170 | 0–127 | 0 |
| Touch · CC102 | 12 | 127 and 0 | Up |

The first two swipes produced two touch pairs. The first strip sweep
increased the mapped count from 463 to 516 with five pairs throughout.
After further input, Chrome retained six pairs, 647 mapped messages and
zero other CCs when we stopped listening.

**Stop forwarding.** The MIDI data has no timestamp for the button click.
The [router test](../../src/router/tests.rs) models it in the quiet interval
between 160,039 and 165,558 ms on the input clock. It compares every
forwarded message from the first 1,638 input rows with the independent
recording, in order. The remaining 48 CC14 and 47 CC46 reports reached the
monitor after forwarding stopped. The app's depth ended at 1 while the
virtual receiver stayed at 0. The separate clocks cannot establish latency.

**Browser replay.** From the repository root, run
`python3 -m http.server 8123 --bind 127.0.0.1` and open
[the browser tests](http://127.0.0.1:8123/tests/pad-checks.html) in Chrome.
The [test page](../pad-checks.html) uses simulated Web MIDI inputs and
does not request hardware access. It checks the loopback readings above,
then replays the full kit input separately. That input yields 695 mapped
messages and 1,038 other CCs. A successful run shows **All four checks passed**.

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
