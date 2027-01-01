# NTS-3 Mouse

Use the KORG NTS-3 KAOSS PAD kit as a trackpad, drawing surface or MIDI
controller on Windows, macOS or Linux. The computer still
identifies the NTS-3 as a MIDI device. No firmware change is needed.

![Windows simulator showing the FX DEPTH click zones to the left of the XY pad](docs/preview.png)

**Prototype** · The [KORG MIDI implementation chart](https://cdn.korg.com/us/support/download/files/00818d47aa65c6121fda6ff1af1a5bf1.pdf?response-content-disposition=inline%3Bfilename%3DNTS-3_kaoss_om_E2.pdf&response-content-type=application%2Fpdf%3B#page=34)
documents these controls. [Windows 11 hardware tests](#windows-11-hardware-results)
confirmed all four Pad + FX shortcuts, relative and absolute pointing,
drawing and MIDI forwarding. Test the strip in preview before enabling clicks.

**[Open the interactive pad checks](https://fantuznet.github.io/KORG-NTS3-mouse/)**
· [Download the offline ZIP](https://fantuznet.github.io/KORG-NTS3-mouse/nts3-pad-checks.zip)

## Try it

1. Launch the app. Drag on the simulated pad or tap the strip to watch the
   pointer and click counts. The simulator has no desktop output.
2. Connect the NTS-3 via a USB data cable, press **Refresh**, select its MIDI
   input and press **Connect**. Windows MIDI Services can expose two inputs
   with one interface ID. On the tested kit, **MIDIIN2 (NTS-3 kaoss pad kit)**
   carried the gestures. The app suggests that port for the known pair and
   checks both the ID and name when connecting. This opens a preview.
   If another program has the port open exclusively, close its input first.
3. Match **Channel** to the NTS-3 global `CHn` setting. Start with **Total FX**.
   Slide diagonally across the XY pad and lift. If **XY PREVIEW** appears,
   go from one corner to the opposite corner in a single stroke and pause
   for a quarter second. Check that the dot stays where you left it.
   If the detected pad group or channel differs, choose **Use this input**.
   Repeat the stroke to verify the new input.
4. Verify direction with **Flip Y** and **Swap clicks**. Each change resets
   the preview. Check both counters, then slide and lift on the real pad to
   unlock **Enable mouse**. Choose it only when you want desktop control.
5. Use **Stop mouse** or press **Esc** while the app has focus. **Disconnect**
   frees the MIDI input. Close the window to quit.

Mouse and Draw listen without sending MIDI. Only **Start forwarding** in
MIDI mode opens an output. Touching the instrument can still change audio.
Avoid routing recorded or automated MIDI into a live mouse or drawing session.

## Switch layouts with Pad + FX

**Optional, off by default.** Manual Mouse, Draw and MIDI work without a
gesture check. The NTS-3 sends effect states when you combine a pad touch
with a button. These gestures change the sound. Mute audio for setup.
The app never changes effects on the kit to enable shortcuts.

| While touching the square pad | Layout | Signal |
| --- | --- | --- |
| Tap FX1 | Relative mouse | CC105 |
| Tap FX2 | Absolute mouse | CC109 |
| Tap FX3 | Draw, absolute positioning | CC113 |
| Tap FX4 | MIDI monitor, optional forwarding | CC117 |
| Tap PERFORM | Total · Neutral, stops output | CC103 |

### Check the shortcuts you want

1. Connect the kit, confirm the channel, stop live output and choose
   **Pad + FX**. The check uses Total FX. Start in Perform mode with
   HOLD clear. A module must be on for its freeze gesture to work.
   An unlit FX key may be off. With the pad clear, tap the key to
   check for **OFF**. Pressing the knob without turning toggles the
   selected module. Leave it alone if you want to keep your sound.
2. Touch the square, **keep touching** and briefly tap one steadily lit
   FX key within ten seconds. Lift. Its light should blink. With the pad
   clear, long-press the blinking key and release it to unfreeze.
   Wait for the wizard to report a complete pass.
3. Repeat from a fresh touch. Each shortcut needs two complete passes.
   Only verify keys you intend to use. After at least one FX shortcut
   is verified, choose **Use verified gestures** to start in Neutral.
   A new gesture selects a layout. Verification never starts output.
4. For PERFORM, use the same sequence. HOLD always stops output in
   gesture mode, even if you skip its optional check. **Neutral** can
   appear while HOLD is still active. With the pad clear, long-press
   PERFORM and release it to clear blinking HOLD. If the app still
   waits for lift, swipe once and lift. This reset swipe is ignored.
   Wait for **Ready** before choosing another layout.

The wizard shows module changes, freeze and release separately. It learns
no new shortcuts after you enable it. **Exit FX layouts**, Esc in the app,
disconnect or a program change clears the checks. Recheck to add a key.

### Switch without drawing or clicking

From preview, use a verified gesture anywhere on the pad. **While live,
choose Switch layout before touching, or start in the physical top-left
corner** (the first eighth of the width and height). Keep your finger
there and tap the key. The corner pauses output before sending the initial
position or touch. Flip Y does not move it. Crossing it during a stroke
continues the stroke. Starting elsewhere can already draw or forward MIDI
before the button message arrives.

Every switch stops the old output and opens the new layout in preview.
Lift and clear the freeze before starting again. Mouse and Draw require a
fresh preview stroke with a real touch and lift. MIDI requires a separate
**Start forwarding**. An unverified or conflicting switch parks output in
Neutral. Clear all blinking effects on the kit before trying again.

## Check standalone FX buttons

**The tested NTS-3 did not send separate FX button messages.** On Windows,
two pad touches marked the start and end of a test with two passes over
FX1–4 and one press of PERFORM. Both USB inputs were monitored. Only MIDI
clock arrived between the first lift and the next touch. Use **Pad + FX**
or the ordinary Mouse, Draw and MIDI controls. Changing the CC group only
changes which pad messages the app listens for.

To check a different setup, connect an NTS-3 input, confirm the channel,
stop any live output and choose **Standalone FX**. Mute the audio and
keep the pad, FX DEPTH and knob clear. Wait one second, then tap and release
the requested key once per prompt. Follow FX1 through FX4 twice. Allow a
quarter second between taps and half a second after the last tap. If a
prompt gets no distinct signal within eight seconds, the layouts stay locked.
Choose **Try again** or **Use normal modes**.

If the check stops, leave the panel open to see what the kit actually
sends. The panel distinguishes clock alone, another channel, pad activity
and FX state changes. It cannot move the mouse or forward MIDI.

**Try Pad + FX** opens the separate gesture check. Freeze reports in the
standalone diagnostics never select a layout.
See the [KORG manual, pages 16–17](https://cdn.korg.com/us/support/download/files/00818d47aa65c6121fda6ff1af1a5bf1.pdf?response-content-disposition=inline%3Bfilename%3DNTS-3_kaoss_om_E2.pdf&response-content-type=application%2Fpdf%3B#page=16).

Two matching passes leave the app in **Total · Neutral** with output off.
Only a fresh physical key press can choose a layout. The pad continues to
use **Total FX** on the selected channel for all four layouts.

| Physical key | Layout |
| --- | --- |
| FX1 | Relative mouse |
| FX2 | Absolute mouse |
| FX3 | Draw with absolute positioning |
| FX4 | MIDI monitor with optional forwarding |

Each change stops the previous output and starts in preview. Enable the
mouse or start forwarding separately. If a key reports releases, tap the
selected key again to return to neutral. For press-only keys, use another
key before repeating one, including after the last FX4 in the check.
**Exit FX layouts**, **Esc** with the app focused, or disconnecting
forgets the mapping. There are no keyboard shortcuts for selecting layouts.

The standalone check accepts four distinct CC numbers from 3, 9, 35, 41, 70–79 and
85–89 with value 127 on press and an optional matching 0 on release. This
is a conservative filter tested with simulated button messages. It makes
no assumption that a stock kit sends them. Pad, strip, effect on/off,
freeze, NRPN, notes and clock cannot select layouts. A program change on
the monitored channel ends the check.

## Draw

Select **Draw**, choose **Absolute** and try a stroke in preview. Touching
the pad positions the pointer at the corresponding point on the display
before pressing left. Move to draw and lift to release. Each new contact
starts a separate stroke. **Relative** instead starts each stroke at the
current cursor, so you can reposition your finger without crossing the page.
The preview shows the latest stroke (up to 512 points) and pen state.

### Fit the pad to a smaller drawing area

In **Draw → Absolute**, start with **25%**. The entire pad now covers
one quarter of the main display's width and height. On a 1920 × 1080
display that is about 480 × 270 pixels. The same finger movement travels
one quarter as far. **50%** gives you more room and **Full** restores the
default.

1. Click or drag on the **Main display** map to position the rectangle.
   Use **Centre** to bring it back to the middle.
2. Drag or type **Width** and **Height** independently from 10% to 100%.
   For a nearly square area on a 16:9 screen, try 28% wide and 50% high.
3. Make a preview stroke and lift. The large grid shows your movement on
   the pad. The small map shows where the pointer will land on the display.
   Check that your drawing area fits inside the canvas before enabling.

The map is a diagram. The app does not capture the desktop or track
canvas windows. Stop drawing before changing the area. Each adjustment
requires a fresh preview stroke. The area lasts until you close the app
and applies only to absolute drawing. Mouse mode, relative drawing and
MIDI use their usual ranges.

### Move without drawing

| In Draw mode | What happens |
| --- | --- |
| Hold **Shift** | Release the left button and move the pointer freely. Release Shift with your finger still touching to draw from the new position. |
| Tap or hold **Ctrl** during a touch | Keep moving with the pen up for the rest of that touch. Release Ctrl and lift, then touch again to draw. |
| Hold both | Ctrl takes priority. Lifting your finger always ends a stroke. |

Try holding Shift before the first touch to position the pen. A hollow
pointer and **MOVE ONLY** indicate that the button is up. The same keys
work in relative and absolute Draw mode. Use Ctrl when crossing toolbars.
On a Mac, use the Control key.

In preview, keep the adapter focused. During live drawing the adapter
checks just the Shift and Control flags even when the canvas is in front.
It does not record or suppress keystrokes. Your drawing app may also react
to these keys. Mouse mode and MIDI forwarding ignore these shortcuts.

To draw on the desktop, connect and complete a stroke with a real touch and
lift. Open a blank canvas, choose **Enable drawing** and bring the canvas
to the front with your normal mouse. The default full display includes
toolbars. FX DEPTH clicks and coordinate-only activation are disabled in Draw.
Stop with **Stop mouse** or **Esc** while the adapter has focus.

The adapter releases its button on lift, stop, mode change, disconnect or
normal exit. A 900 ms pause without movement or a 30 second continuous
stroke ends the hold as a precaution. If the contact has gone stale when
you release Shift, the pen stays up. Lift before starting again.

**Smooth** is optional and off by default. It reduces small movements within
a touch, resets on lift and may introduce slight lag. Relative movement
retains the native Windows mouse speed and acceleration settings.

## MIDI

Selecting **MIDI** manually stops desktop control and closes the input.
You can select the NTS-3 directly in a DAW and leave this app disconnected.
**Pad + FX4** keeps the verified input open in monitoring mode. In that
case, start at step 2 below. Forwarding always needs a separate start.
To remap controls instead, use an existing MIDI output (for example a
virtual MIDI cable connected to the DAW). Use a dedicated port on Windows.
Closing the output can reset the port and interrupt other playing notes.
Microsoft GS Wavetable Synth receives controls itself. To reach a DAW,
choose a port that the DAW can listen to. CC messages alone do not play notes.

1. Choose the NTS-3 input and **Monitor**. Select the source FX group and
   channel. The four meters show the last received coarse values.
2. Pick an output and channel (1–16). Use **Rescan** if you just created
   a virtual port. Drag or edit the output CC numbers
   for X, Y, depth and touch. Disable any rows you do not want to send.
   Each enabled row needs a distinct CC between 0 and 119.
3. Choose **Start forwarding**. Only new mapped 7-bit control changes go
   to the selected port, with values unchanged. Fine controls, clock, notes,
   program changes and SysEx are excluded. Mouse settings have no effect.
4. **Stop forwarding** keeps the monitor open. **Close input** releases
   the input for another program. Switching modes or pressing **Esc** with
   the adapter focused stops forwarding. No output starts automatically.

Avoid enabling both the direct and forwarded paths in the receiving app.
Never route the destination back to the input. The adapter rejects known
NTS-3 and same-port destinations and stops on excessive traffic. External
routing and custom port aliases can still form loops. If touch is active,
the adapter attempts to send its mapped zero value on stop.

## Layout

| Surface | Action |
| --- | --- |
| XY, relative (default) | Slide to move. Lift and reposition without jumping. Speed scales each stroke. |
| XY, absolute | Map the pad to the display reported by the desktop backend. |
| Upper FX DEPTH, 71–127 | Right click |
| Centre, 57–70 | Neutral |
| Lower FX DEPTH, 0–56 | Left click |

The coloured dot represents motion in a virtual display, independent of the
actual cursor. A white ring shows the finger position. Counts and the monitor
are local to the current session.

### If the dot springs to one side after lift

Stop mouse control. A physical kit sent a centre touch around X 92 instead
of 64, then drifted back to X 127 after every lift. Both axes had about
half their normal travel and the MIDI monitor showed no touch or release.
That return can undo a relative swipe or pull an absolute pointer to the edge.

**A lift message can still arrive after a bad position.** In a separate
[FX1 check](#fx1-after-a-power-cycle), the kit reported a sharp increase
in X just before CC102 went to zero. In preview, hold a finger still on
the left side and lift straight up. If the dot pulls right, check the last
CC12 values before the lift. Leave output off while troubleshooting.

1. Check for a blinking **Hold** on the instrument. If present, release it
   with a long press of **PERFORM**.
2. If tracking stays wrong, save any edits and mute audio. Use the rear
   power button to turn the instrument off and back on normally, leaving
   the pad and strip untouched. This restored touch and lift on the tested
   unit. No factory reset or firmware change was needed.
3. **Refresh** and **Connect** again, set **FX DEPTH** to **Off** and try
   a centre touch followed by two separate swipes. In **Total FX**, look
   for CC102 values 127 on touch and 0 on lift. The white ring shows the
   contact. It should disappear on lift and the dot should stay put.

See the [KORG owner's manual](https://cdn.korg.com/us/support/download/files/00818d47aa65c6121fda6ff1af1a5bf1.pdf#page=16)
for Hold (p. 16) and touch sensor calibration (p. 28) if the problem persists.

### If the kit sends positions without touch messages

Some sessions send CC12 and CC13 but no CC102. **XY PREVIEW** shows the
reported position directly. Swipe corner to opposite corner, then pause
for 250 ms. Verification needs at least three distinct coarse values on each
axis, with at least 96 steps between start and finish on both axes in one
stroke. A short swipe or a return to the starting point cannot qualify.
This travel check cannot prove a physical lift. Clock, fine-value jitter and
the depth strip cannot verify a gesture. Only pressing **Enable mouse**
starts control.

In this mode the app uses coarse coordinates and treats a pause as a lift.
It needs a fresh pair of coordinates to start each stroke. If touch messages
return, the normal touch and release checks take priority.

**Tap** uses the first coarse depth value after at least 200 ms of quiet.
Moving through both zones in one continuous burst will not click twice.
Ordinary depth messages have no separate release. Zero is a valid low value.
A held strip that goes silent and sends a new value later can look like
another tap. Repeating the exact same value may produce no MIDI message.

**Centre reset** is the conservative option. First touch the middle, then
move to a click zone. Each subsequent click requires a return to the middle.
These two strip modes send individual clicks. Use **Draw** for a held left button.

**Off** leaves the pad in movement-only mode. Use it to check tracking on
the desktop while keeping FX DEPTH clicks disabled. Stop the mouse before
changing this setting or switching between relative and absolute movement.

## Platforms and builds

| Platform | Desktop control | Test build |
| --- | --- | --- |
| Windows x64 | Native pointer events | Portable EXE in a ZIP |
| macOS 12+ | Allow the app in Privacy & Security → Accessibility when enabling | Universal Intel and Apple Silicon app, ad-hoc development signature only |
| Linux x64 | ALSA MIDI and X11 with XTEST. Wayland sessions are preview only. | tar.gz built on Ubuntu 24.04 |

For published builds use the [release downloads](https://github.com/fantuznet/KORG-NTS3-mouse/releases/latest).
On Mac, choose the universal DMG when listed, open it, drag **NTS-3 Mouse**
to **Applications**, eject the image and start the installed app. The ZIP
is an alternative. No Homebrew installation is required. Grant Accessibility
to the installed copy for desktop control. Try Draw on a blank canvas first.

The [desktop checks](https://github.com/fantuznet/KORG-NTS3-mouse/actions)
produce development archives and simulator screenshots. These builds and
the original v0.1.0 Mac ZIP use an ad-hoc signature. Only use the release
marked as notarized when you need Developer ID signing. The separate
[release process](https://github.com/fantuznet/KORG-NTS3-mouse/blob/main/RELEASING.md)
checks the ZIP and DMG on both Intel and Apple Silicon. Simulator tests
exercise the windows with desktop and MIDI output off.

Use stable Rust with Cargo. On Debian or Ubuntu install `libasound2-dev`,
`libudev-dev`, `pkg-config`, `libxkbcommon-dev`, `libwayland-dev` and the
X11 development packages listed in the [workflow](.github/workflows/ci.yml).

```sh
cargo test --locked
cargo run --locked --release
```

For an isolated window test run `cargo run --locked --release -- --smoke-window`
to check the pad and click zones. Use `--smoke-draw` for the Draw preview
with the 25% area selected or `--smoke-gestures` for the Pad + FX guide.
All three tests leave MIDI and desktop control
closed. Add `--snapshot` to save the app window to a new `nts3-preview.png`
in the current directory.

## MIDI reference

**CC group** filters controller numbers within a MIDI channel. It does
not change the instrument's bank or the outgoing signal. The Windows test
kit carried **Total FX** pad data on channel 1 across all four layouts.
Use FX 1–4 only when the incoming CC numbers match those rows. The monitor
shows all groups and channels on the port. The app suggests a different
input if the recent pad traffic misses the selected filter. It never changes
the filter on its own or copies Total FX into the other four groups.

| Group | X / Y / Depth | Fine X / Y / Depth | Touch |
| --- | --- | --- | --- |
| Total FX | 12 / 13 / 14 | 44 / 45 / 46 | 102 |
| FX 1 | 16 / 17 / 18 | 48 / 49 / 50 | 104 |
| FX 2 | 20 / 21 / 22 | 52 / 53 / 54 | 108 |
| FX 3 | 24 / 25 / 26 | 56 / 57 / 58 | 112 |
| FX 4 | 28 / 29 / 30 | 60 / 61 / 62 | 116 |

The [KORG MIDI Implementation](https://www.korg.com/us/support/download/manual/0/934/5270/)
specifies 127 for touch-on and 0 for touch-off in **transmitted** data.
Intermediate values cannot start a stroke. The mapper allows up to 4 ms
after the first complete XY position for fine values to arrive. This keeps
a stationary touch from looking like a swipe when a redraw splits the pair.
Touch-off and clicks flush pending position data immediately. Coarse depth
chooses the zone. Fine depth alone never clicks. Mute, freeze, notes, MIDI
clock and other FX groups cannot move the pointer or click.

Input loss, a program change on the selected channel, a full queue, stale
events, an absolute display size change during use, a desktop error or
five minutes without pointer activity stops live control. Reconnection
never enables the mouse automatically. Bursts can share one redraw request
while keeping the MIDI controls in order. The optional
monitor holds the last 32 control changes in memory, with elapsed time in
milliseconds. The app does not record audio or write MIDI logs.

When a driver delivers [MIDI Active Sensing](https://midi.org/summary-of-midi-1-0-messages),
the adapter starts monitoring the link. It treats more than 900 ms without
any received MIDI traffic as a lost connection. This is an application
grace period of three nominal intervals, checked on the next poll or packet.
Drivers that filter the heartbeat can still use the adapter.

### Reproduce a gesture

While connected in preview, expand **MIDI monitor** and choose **Copy trace**
right after the gesture. This copies up to 32 control changes from the
selected port, in time order, to the clipboard. Check the channel numbers
before sharing. The trace contains no device name, note data or wall-clock
timestamps. See the [fixture guide](https://github.com/fantuznet/KORG-NTS3-mouse/tree/main/tests/fixtures) for replay
tests. No recorded messages are ever sent to your desktop.

## Automated hardware check

Run `cargo run --locked --release -- --check-midi 45` with one NTS-3 connected.
For the Windows build, run `Check MIDI.cmd` or use
`./nts3-mouse.exe --check-midi 45 2>&1 | Out-Host` in PowerShell.
On macOS or Linux pass `--check-midi 45` to the executable in a terminal.
The duration can be 2–300 seconds and defaults to 45. Disconnect the GUI's
MIDI input first. Keep audio at a safe level as the kit still controls effects.

1. Use channel 1 and Total FX. Swipe across most of the pad from left to
   right and lift, then from bottom to top and lift.
2. Touch the lower, upper, lower and upper FX DEPTH regions. Lift completely
   and wait at least half a second each time. Vary the point of contact a little.
3. The check counts the two directed swipes and separate low and high bursts.
   A slide across the boundary may increment a virtual Tap counter but cannot
   qualify as an isolated tap. Clock alone confirms traffic only.

The checker reports coordinate-only verification separately. The full
hardware test requires explicit touch and release events.
It runs the relative and absolute mappers in memory, releases and
reopens the input and exits successfully only after both swipes and four
consecutive isolated bursts in the requested order. A sweep resets the tap
sequence. An incomplete check returns a nonzero status.
It opens no desktop controller or MIDI output and writes no trace file.

On one Windows 11 system, CC102 bracketed both XY swipes and CC14/46
reported depth. Some taps produced no distinct burst. The
[MIDI implementation](https://www.korg.com/us/support/download/manual/0/934/5270/)
also documents a separate FX DEPTH touch signal via NRPN 0:1. NRPN is off
by default and the mapper currently uses ordinary CC messages. If the
check cannot confirm individual taps, use **Off** for movement only.

## Interactive checks

Open a page on the primary display before enabling desktop control. Use
full screen at 100% zoom for the position targets and the 25% drawing
guide. Try the pages with an ordinary mouse first. When testing the kit,
leave that mouse still after starting. Stop output in the adapter before
changing pages. Esc in the browser may only exit full screen.

| Layout | What to try |
| --- | --- |
| [FX1 · Relative](https://fantuznet.github.io/KORG-NTS3-mouse/relative-check.html) | [Try the three directions](#live-fx1-check). Lift and start elsewhere on the pad. The pointer should continue from its last position. A dashed gap marks a pause. |
| [FX2 · Absolute](https://fantuznet.github.io/KORG-NTS3-mouse/position-check.html) | [Try the five targets](#live-fx2-check). Lift between touches. Look for five hits and zero clicks. |
| [FX3 · Drawing](https://fantuznet.github.io/KORG-NTS3-mouse/draw-check.html) | [Draw two lines, then try Shift](#live-fx3-check). Look for separate colours and a blank gap when you move with the pen up. |
| [FX4 · MIDI](https://fantuznet.github.io/KORG-NTS3-mouse/midi-check.html) | Try **Demo** without hardware or [check live forwarding](#live-fx4-check). Watch the dot follow the pad, the bar follow FX DEPTH and **Touch** return to **Up** on lift. |

Pointer checks observe events in the test area. A browser cannot tell
which mouse moved, prove a physical lift, or see clicks outside the page.
Relative distances are in CSS pixels and depend on OS settings and browser
event delivery. Only **Choose MIDI input** requests Web MIDI access.
Use a compatible browser over HTTPS for live input. Choosing the kit
directly measures the source, not the forwarded output.

Results stay in the tab. To run offline, extract the ZIP and open
`index.html`, or open it in [tools/pad-checks](https://github.com/fantuznet/KORG-NTS3-mouse/tree/main/tools/pad-checks)
in a local checkout. The pointer checks and MIDI demo work without a server.

### Live FX1 check

1. Mute audio and clear HOLD. Select **Mouse → Relative**, **Total FX**,
   channel 1, speed **0.50×**, **Smooth** unchecked and **FX DEPTH → Off**.
   You can select this layout in the app without pressing a physical FX key.
2. In preview, sweep left to right and back, then lift. Check that the
   dot follows both ways and stays put on lift. If it springs to one
   side, [check tracking](#if-the-dot-springs-to-one-side-after-lift) first.
3. Open the [FX1 page](https://fantuznet.github.io/KORG-NTS3-mouse/relative-check.html).
   Choose **Enable mouse** in the adapter, then click **Start here** with
   your regular mouse. Leave that mouse still.
4. Swipe from the left quarter to the centre. Lift for two seconds.
   From the right quarter swipe up a little, lift for two seconds, then
   swipe from the right quarter back to the centre and lift.
5. Look for a right, up, left trail with no jump between strokes and
   **Clicks 0**. Switch away from the page with the keyboard before moving
   your regular mouse, then choose **Stop mouse** in the adapter.

### Live FX2 check

1. Mute audio and clear HOLD. Select **Mouse → Absolute**, **Total FX**,
   channel 1, **Smooth** unchecked and **FX DEPTH → Off**. You can leave
   the physical FX2 module off when selecting Absolute in the app.
2. In preview, swipe diagonally and lift. Hold the left quarter of the
   pad for two seconds and lift straight up. If the dot pulls right,
   [check tracking](#if-the-dot-springs-to-one-side-after-lift) before enabling output.
3. Open the [FX2 page](https://fantuznet.github.io/KORG-NTS3-mouse/position-check.html)
   full screen on the primary display at 100% zoom. Choose **Enable mouse**
   in the adapter, return to the page and click **Start check** with your
   regular mouse. Leave that mouse still.
4. Aim for **centre → right → upper → left → lower**, lifting fully
   between targets. Each circle keeps its closest hit. **Pointer** shows
   the current position, which can differ if you moved past the centre.
5. Look for **Targets 5 / 5**, **Clicks 0** and a pointer that stays put
   after each lift. Switch back with the keyboard and choose **Stop mouse**.

### Live FX3 check

1. Mute audio and clear HOLD. Select **Draw → Absolute**, **Total FX**,
   channel 1 and **Smooth** unchecked. Choose **25%**, then **Centre**
   if needed. In preview, draw a diagonal and lift. Check for **Pen up**.
2. Open the [FX3 canvas](https://fantuznet.github.io/KORG-NTS3-mouse/draw-check.html)
   full screen on your main display. Check that all counters are zero.
   With the pad clear, choose **Enable drawing** in the adapter and bring
   the canvas back to the front. Each touch now presses the left button.
3. Draw a line just above the middle of the pad, lift fully, then draw
   another below it and lift. Look for two colours with no connecting
   line, **2 strokes, 2 releases and 0 interrupted**.
4. Start a new line. Keep your finger moving and hold **Shift**. The
   pointer should move without drawing. Release Shift while still moving
   and lift at the end. Look for a blank gap and **two more strokes and
   releases** from that one touch.
5. Check for **Pen up** and **0 interrupted**. Keep the pad clear,
   switch back to the adapter and choose **Stop mouse**.

The canvas keeps strokes in memory for this page. Switch tabs, resize the
window or leave full screen to inspect the same drawing. Lift first, since
switching away or resizing during a stroke counts as an interruption.
**Reset** (R) or reloading the page clears the drawing and counters.

### Live FX4 check

1. Mute the audio and clear HOLD. Create a dedicated virtual cable
   (we used loopMIDI on Windows). Keep it separate from the kit's outputs.
2. In the app, select **MIDI**, choose the kit input and click **Monitor**.
   If Pad + FX4 already opened the monitor, keep that connection. Use
   **Total FX**, channel 1 and the default mapping. Choose the virtual
   cable as the output.
3. In the [FX4 receiver](https://fantuznet.github.io/KORG-NTS3-mouse/midi-check.html),
   click **Choose MIDI input**, allow MIDI access and select the same
   virtual cable. Check for **Live** and zero counters, then click
   **Start forwarding** in the app.
4. Swipe across the pad, lift, swipe up and lift again. Look for two
   touch pairs. Sweep FX DEPTH and return it to its starting value.
   The depth bar should move while the pair count stays fixed.
5. Compare **Mapped CCs** with the app's sent count while the pad is
   clear. Click **Stop forwarding** and move the strip once more. Only the
   app's meter should change. **Stop listening** keeps the last readings
   in the browser.

## Windows 11 hardware results

We tested the [v0.1.2 Windows x64 release](https://github.com/fantuznet/KORG-NTS3-mouse/releases/tag/v0.1.2)
with one NTS-3 KAOSS PAD kit on **MIDIIN2**, channel 1, **Total FX**.
All four shortcuts passed the two-pass check. Each needed a pad touch
and an active effect. FX2 and FX3 were off initially and were restored
to off after testing. Standalone button taps produced no separate signal.

| Gesture | What we observed |
| --- | --- |
| Pad + FX1 | Selected Relative mouse. A later PERFORM gesture returned it to Neutral. |
| Pad + FX2 | With smoothing and strip clicks off, five touches reached all five targets on a 1920 × 1080 display. The pointer stayed put on lift. Both click counters stayed at zero. |
| Pad + FX3 | In a centred 25% × 25% area, the canvas recorded two strokes, two releases and zero interruptions. In preview, holding Shift allowed movement and releasing it resumed drawing. |
| Pad + FX4 | An independent loopMIDI receiver matched all 452 forwarded messages in order, including four touch and release pairs. |
| Pad + PERFORM | From Relative, Draw and MIDI preview, the app returned to Neutral. HOLD could clear before the kit reported lift. A short swipe and lift completed the reset. |

The app finished in **Total · Neutral**, **Ready**, with output off and
the four shortcuts still verified for that connection. These checks cover
one Windows setup with the default MIDI mapping. Physical testing on
macOS and Linux is still open. The
[recordings and replay tests](https://github.com/fantuznet/KORG-NTS3-mouse/tree/main/tests/fixtures#windows-v012)
run in memory on all three platforms.

### FX1 after a power cycle

On 1 January 2027 (UTC) we tested Relative mode in Chrome at 0.50× with
smoothing and strip clicks off. Before restarting the kit, three stationary
left-side touches showed X jumps of **+59, +58 and +68** in the final
100 ms before lift. The jumps were already in the incoming MIDI.

After a normal power cycle, the preview sweep covered X 0–127. Both
browser passes recorded **zero clicks**. The final trail went right, up
and left without the previous pull. Across the whole session, including
preview, the listener recorded **13 touches, 13 releases and zero drops**.
The largest net X change in the last 100 ms of a contact was two MIDI
units. The cause of the earlier behaviour remains unknown.
See the [recordings and replay results](https://github.com/fantuznet/KORG-NTS3-mouse/tree/main/tests/fixtures#fx1-before-and-after-restart).

### FX2 absolute positioning in Chrome

On 1 January 2027 we selected Absolute in the Windows v0.1.2 app for a
separate [five-target check](#live-fx2-check). Chrome recorded **5/5 targets
and zero clicks** at 1920 × 1080. Replaying the 961 MIDI messages from
those five touches reproduced every closest hit and the final pointer
position. For example, the closest pass to the lower target was (960, 799)
and the pointer finished at (960, 751).

All five touches had a release. The large rightward pull seen earlier
in FX1 did not recur in this run. See the
[coordinates and MIDI recording](https://github.com/fantuznet/KORG-NTS3-mouse/tree/main/tests/fixtures#live-fx2-positioning).

### FX3 drawing and Shift in Chrome

On 1 January 2027 we ran the [live drawing check](#live-fx3-check) in
Absolute Draw with a centred 25% × 25% area. The first two touches
produced separate coloured lines. Three more brought the total to five.
During the last touch, we held and released Shift three times while
moving. The kit reported a single **12.725-second contact**. Drawing
resumed after each gap, adding four strokes without another pad touch.

The adapter and Chrome both finished at **9 strokes** with the pen up.
Chrome counted **9 releases and 0 interruptions**. The
[MIDI capture and replay tests](https://github.com/fantuznet/KORG-NTS3-mouse/tree/main/tests/fixtures#live-fx3-drawing)
cover all six live contacts. The tests simulate the Shift timing because
the kit reports only the pad movement and touch state in this recording.

### Live FX4 receiver in Chrome

On 1 January 2027 (UTC), in a separate run
we selected MIDI in the app and sent the default mapping through loopMIDI.
Chrome counted **647 mapped messages, six touch pairs and zero other CCs**.
The independent receiver matched all 647 messages in order. FX DEPTH
covered 0–127. After forwarding stopped the kit sent 48 more depth changes.
The app's meter moved and Chrome stayed at 647. The
[message counts](https://github.com/fantuznet/KORG-NTS3-mouse/tree/main/tests/fixtures#live-fx4-receiver)
vary with the length and speed of each gesture.

## Additional hardware checks before release

- With mouse control off, move a finger horizontally, then vertically. Check
  for touch-on and touch-off, both coarse axes and any fine values.
- Tap low twice, tap high twice, hold for a second and slide the full strip.
  Check for distinct tap bursts and note whether lift sends an extra value.
  Try **Centre reset** if taps are ambiguous.
- Confirm both pointer modes in an empty workspace. Stop, disconnect and
  reconnect. Confirm that no desktop event occurs until explicitly enabled.
- In Draw, use a blank canvas. Check separated strokes, release on lift and
  disconnect during a stroke. In MIDI, check the mapped values in a receiver
  without a return path and confirm stopping ends the stream.
- Record the OS, firmware, FX group and observed CC sequence when reporting
  results. The simulated checks alone cannot confirm hardware behaviour.

## Credits

Adapted from [OpenTheremin Bridge](https://github.com/fantuz/OpenTheremin-Bridge/tree/424f46ec893c50a8facfa0806773bc98d118a896)
under the [MIT license](LICENSE). Shared pieces include MIDI port discovery
and name cleanup, the desktop launcher and smoke test, static Windows runtime
and CI conventions. This project reads MIDI directly and implements its own
pad and pointer mapping. It has no serial or Arduino dependency.

Independent project. KORG and KAOSS PAD are used for device identification.
