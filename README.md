# bloody-a70

Control the lighting of an A4Tech Bloody A70 mouse on Linux (tested against
`09da:35dd`, configuration usage `ff32:04ec`, firmware family `04ec`).

No kernel driver or vendor daemon is needed: the stock `usbhid` driver binds
the mouse, and this tool talks to the vendor HID feature report (ID `0x07`,
64 bytes) on interface 2 through `/dev/hidraw*`.

## Build and install

```sh
cargo build --release
install -Dm755 target/release/bloody-a70 ~/.local/bin/bloody-a70
```

To let the active local session open the mouse's hidraw node without root,
install the udev rule and replug the mouse (or re-trigger the rule):

```sh
sudo install -Dm644 70-bloody-a70.rules /etc/udev/rules.d/70-bloody-a70.rules
sudo udevadm control --reload
sudo udevadm trigger --action=change --subsystem-match=hidraw --sysname-match=hidraw4
```

## Usage

```sh
bloody-a70 status          # device identity and active brightness
bloody-a70 off             # brightness 0/3, saved to flash (body and wheel dark)
bloody-a70 on              # brightness 3/3, saved to flash
bloody-a70 brightness 2    # brightness 0-3, saved to flash
bloody-a70 color ff8000    # live constant color (RRGGBB)
bloody-a70 color-reset     # restore the saved lighting effect
```

`brightness` is also available as `level`.

### Color

`color RRGGBB` sends the live host-color reports (`07 04` color source,
`07 18` constant effect + RGB). It is not written to the mouse's flash, so it
lasts until the mouse reconnects or `color-reset` is sent. This matches
OpenBlood's `lighting-color-set`.

On the A70 only the rear-center LED shows the exact color; the other body LEDs
mix the same red, green and blue channels differently. Stock firmware does not
save custom palette colors; persistent custom colors need OpenBlood's
`profile-palette` or `smooth-palette` firmware patch.

`color` and `color-reset` require A70 firmware `0x13` on configuration
`04ec`/`04ef`.

## Protocol reference

- Brightness: write `07 11 00 00 80 00 00 00 <level>`, read back with `07 11`,
  save with `07 0a`.
- Live color: `07 04 00 00 00 00 00 00 00 02` (host source), then
  `07 18 00 00 00 00 00 00 02 RR GG BB` (effect byte `02` = Constant Light).
- Restore saved effect: `07 04 ... 01` (saved source), then `07 17`.
- Identity: `07 1f` bytes 10-11 = configuration usage (LE), byte 12 =
  firmware version; `07 02` bytes 20-21 = firmware family (LE).

Protocol details come from the OpenBlood and `bloody-a70-macos` projects.
