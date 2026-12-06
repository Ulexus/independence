# Headsets

Plug in a known headset before starting voice mode and Independence uses it:
its microphone, its earphones, and its buttons. Nothing to type.

| Headset | Middle button | + and − | Detected by |
| --- | --- | --- | --- |
| Apple EarPods (USB-C) | click to talk, click to send, click to stop an answer | the earphones' volume | USB IDs `05ac:110b` |

The keyboard keeps working alongside: ENTER to talk, P for a photo, ESC to
cancel. The EarPods have no photo or cancel button.

## Using it

```bash
cargo run -- --voice
```

Startup shows, for example:

```text
Headset: Apple EarPods (USB-C), using its microphone, earphones and buttons
Headset: click the middle button to talk, click again to send; click while it answers to stop it; + and - change the volume.
```

- **Click** the middle button (press and let go) and start talking.
- **Click again** when you're done; the answer plays in the earphones.
- **Click while it's answering** (thinking or speaking) to stop it, like ESC.
  You hear a short falling "bloop" that means it cancelled. Click once more
  to ask something new.

Press + or − to change the volume; the screen shows `Headset volume: 67%`.

- **Why click, not hold?** These EarPods mute their own microphone while a
  button is held. Apple's wired remotes signal a press through the
  microphone wire, so a recording made while holding the button is silent.
  ENTER on the keyboard is still hold to talk.

- **Volume** is the earphones' own volume, the same one a music app on the
  headset changes. Each press is about 3 dB (about 20 presses from silent to
  full). When Independence exits, the volume goes back to where it was.
- **While Independence runs, the buttons belong to it.** The middle button
  won't also pause your music. They go back to normal when it exits.
- **An explicit choice wins.** `--audio-output` or `--audio-input` (or
  `INDEPENDENCE_AUDIO_OUTPUT` / `INDEPENDENCE_MICROPHONE`) still choose that
  direction; the headset's buttons are still used.
- **Turn it off for one run:** `cargo run -- --voice --headset off`.

## One-time setup: let Independence read the buttons

Linux lets only the `root` user and the `input` group read button devices.
Without permission, Independence still uses the headset's microphone and
earphones, and shows: "The headset's buttons can't be read, so use the
keyboard".

Install the rule in this repository once. It gives the person logged in at
the computer access to **only** the EarPods' buttons:

```bash
sudo cp scripts/udev/70-independence-headset.rules /etc/udev/rules.d/
sudo udevadm control --reload
```

Then unplug the EarPods and plug them back in. Check it worked (your user
name should appear with `rw`):

```bash
getfacl /dev/input/by-id/usb-Apple*EarPods*-event-if03
```

To remove it: `sudo rm /etc/udev/rules.d/70-independence-headset.rules`, then
unplug and replug.

Why not add yourself to the `input` group? That is simpler, but then every
program you run could read every keyboard, including what you type.

## What it does not do (yet)

- **Plugging in or out while voice mode runs.** The headset is chosen at
  startup. Unplugging the buttons cancels anything in progress (like a lost
  button keyboard) and they work again if plugged back into the same USB
  port; the audio does not switch back to the laptop. Restart Independence
  after plugging in or out.
- **Other headsets.** Only the USB-C EarPods are known. Bluetooth and 3.5 mm
  headsets are not supported yet; use `--audio-input`/`--audio-output` with
  the IDs from `--audio-input-devices` and `--audio-devices` for their audio.
- **A sound when the volume changes.** The level is shown on screen; you hear
  it in the next answer. (The only sound is the cancel sound.)

## How it works

- Detection reads two lists Linux keeps about plugged-in devices:
  `/proc/asound/card*/usbid` (sound cards) and
  `/sys/class/input/event*/device/id/` (button devices). It opens nothing.
- The sound card is used as `alsa:plughw:CARD=EarPods,DEV=0` for both the
  microphone and the earphones, the same kind of ID `--audio-devices` lists.
- The buttons are read with the same evdev adapter as the Pi's button
  keyboard, with their own key map: play/pause is talk (in click mode),
  volume up and down are volume. Each click becomes the same input as
  pressing ENTER, releasing it, or pressing ESC, depending on whether
  Independence is idle, recording, or answering. They are opened by their `/dev/input/by-path/` name, which
  depends on the USB port, not by their `by-id` name, which contains the
  headset's serial number.
- The volume is the sound card's `Headset` playback control (what
  `amixer -c EarPods` shows).

Code: [`src/headset.rs`](../src/headset.rs). Design and review:
[Milestone 12](milestones/MILESTONE_12_HEADSET_PROFILE.md).
