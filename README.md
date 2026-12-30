# NTS-3 Mouse

Use the KORG NTS-3 KAOSS PAD kit as a trackpad when you want it. Switch back
to music by turning desktop control off. The planned adapter runs on Windows,
macOS and Linux and listens to USB MIDI. No firmware change is needed.

| Surface | Mouse action |
| --- | --- |
| XY pad | Move the pointer. Lift and reposition in relative mode, or map the pad to the screen in absolute mode. |
| Upper FX DEPTH | Right click |
| Middle FX DEPTH | Neutral zone |
| Lower FX DEPTH | Left click |

The adapter starts in preview. It translates messages into local pointer
events. The NTS-3 remains a USB MIDI device and its effects stay active.

**Status** • Initial prototype. The [KORG MIDI implementation chart](https://cdn.korg.com/us/support/download/files/00818d47aa65c6121fda6ff1af1a5bf1.pdf?response-content-disposition=inline%3Bfilename%3DNTS-3_kaoss_om_E2.pdf&response-content-type=application%2Fpdf%3B#page=34)
documents the pad, touch and depth messages. The strip's behaviour on lift
and repeated taps needs verification on a physical unit.

See [work in progress](https://github.com/fantuznet/KORG-NTS3-mouse/pulls).
This is an independent project, distributed under the [MIT license](LICENSE).
