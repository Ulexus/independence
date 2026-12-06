# Milestone 12: headset profiles (Apple EarPods, USB-C)

> Status: awaiting owner approval (manual hardware steps pending)
>
> Date / owner: 2026-12-06, Sam. Decisions below were approved in conversation
> ("go with the recommended"), with the volume buttons asked to behave "like
> they would for Spotify".

## 1. Objective

When a known headset is plugged in at startup, voice mode uses it: its
microphone, its earphones, its middle button as a click-to-talk button (click
to start, click to send, click during an answer to stop it), and its + and −
buttons as volume. The keyboard keeps working
for everything (ENTER, P for a photo, ESC to cancel). The first known headset
is Apple's USB-C EarPods.

## 2. Why the capability is needed

Independence is meant to be used with your head up, not at a keyboard. A
headset with a button is the simplest hands-free setup on the laptop today,
and it is a step toward a pocket device whose controls are a few buttons.
Today the EarPods need two hand-typed audio IDs, and their buttons do nothing
for Independence.

## 3. Scope

- A small built-in list of **headset profiles** (data, not a plugin system):
  how to recognise the headset (USB vendor and product IDs), what each
  button does, and whether its talk button is **hold** or **click**. One entry: Apple EarPods (USB-C), `05ac:110b`.
- **Detection at voice startup**, from files Linux already exposes without
  opening any device: `/proc/asound/card*/usbid` (the sound card) and
  `/sys/class/input/event*/device/id/{vendor,product}` (the buttons).
- **Audio:** the headset's sound card becomes the microphone and speaker,
  unless `--audio-input`/`--audio-output` or their environment variables
  choose otherwise (explicit choices keep winning).
- **Buttons:** the existing Linux evdev button adapter, generalised from fixed
  keys (ENTER, P, ESC) to a per-device key map. The keyboard map is unchanged.
  The headset's buttons run **alongside** the existing input (terminal or
  button keyboard), not instead of it.
- **Volume:** + and − change the headset's own volume (its ALSA "Headset"
  playback control), the volume a music app on the headset would change.
  Steps are about 3 dB. The level is shown on screen. The starting level is
  restored when Independence exits.
- **Click to talk (owner decision, after testing):** for the EarPods, a click
  starts recording, the next click sends, and a click while a question is
  being transcribed, answered or spoken stops it like ESC; the following
  click starts a new question. Holding was tried first and recorded silence
  (see the completion report).
- **Cancel sound (owner decision, added after testing):** whenever the
  screen shows "Cancelled." (a headset click while listening, transcribing,
  thinking or speaking, or ESC), a short sound plays: two falling notes,
  about 0.2 s, quiet. It is the only status with a sound. Rodio generates it
  in memory (its `wav_output` feature, which adds the small `hound` WAV
  library); the speech worker plays it like an answer sentence but skips
  Piper. It plays on whatever device speaks answers (headset or not).
- `--headset off` turns detection off for one launch.
- Docs: `docs/headsets.md` (new), the permission rule
  (`scripts/udev/70-independence-headset.rules`), `LEARNING.md`,
  `docs/logging.md`, `README.md`, `docs/voice-and-language.md`, milestone
  history.

Preserved: every existing launch without a known headset behaves exactly as
before; the Pi keyboard path and its required ENTER/P/ESC check are unchanged.

## 4. Explicitly excluded work

- Plugging a headset in or out **while voice mode runs**. Unplugging the
  buttons uses the existing "button input lost" path (the turn is cancelled,
  recovery is reported if the same port returns); audio is not re-routed.
- Bluetooth headsets, 3.5 mm headsets, other brands (add entries later).
- Changing the computer's overall (PipeWire) volume or default devices.
- A beep or spoken cue on volume change (the level is shown on screen), or
  any sound for other statuses ("Listening...", "Thinking...").
- A cancel sound in audio-to-audio mode (it uses a different player).
- Remembering the volume between runs.
- Any setting file for user-defined headset profiles.

## 5. Expected behavior

- **EarPods plugged in, permission rule installed:** startup shows
  `Headset: Apple EarPods (USB-C)` and that its mic, earphones and buttons are
  in use, then how the middle button works. Clicking the middle button
  records; clicking again sends the question; clicking during the answer
  stops it, and the next click starts a new question.
  + and − show `Headset volume: 67%` (for example).
- **EarPods plugged in, no permission to read the buttons:** audio still uses
  the EarPods; a warning says the headset buttons can't be read and points to
  the docs; the keyboard works as usual.
- **No known headset, or `--headset off`:** exactly as before.
- **An explicit `--audio-output` or `--audio-input`:** that choice is used for
  that direction; the headset's buttons are still used.
- **Volume at the top or bottom:** further presses keep it there.
- **The volume control can't be changed:** a warning; talking still works.
- **Exit (Ctrl+C, error, or normal):** the headset's starting volume is
  restored and the buttons are released back to the desktop.

## 6. Implementation boundaries

- `src/headset.rs` (new): profile table, pure detection over a sysfs/procfs
  root (testable with temporary directories), and `HeadsetVolume`, which owns
  only the starting level and steps the ALSA mixer through the `alsa` crate
  (already in the build through `cpal`; added as a direct dependency at the
  same version).
- `src/listen/evdev.rs`: a `ButtonMap` (talk and its `TalkMode`, optional
  photo, cancel, volume up/down). In click mode the talk key's press is a
  `TalkClicked` fact and its release is ignored. `classify_button_key` takes the map. The keyboard map keeps the
  ENTER/P/ESC requirement. Raw values, autorepeat rule and the exclusive grab
  are unchanged.
- `src/listen/controls.rs`: three new facts, `TalkClicked`, `VolumeUp` and
  `VolumeDown`, and
  a small source that owns several sources so shutdown releases all of them.
- The voice runtime owns the `HeadsetVolume` and handles the volume facts.
  It turns `TalkClicked` into an existing input (press, release or Escape)
  from its own state: recording → release; a draft being transcribed, a
  model turn running, or answer speech pending → Escape; otherwise → press.
  The controller and dictation state machines are not changed. The
  audio-to-audio path handles clicks the same way and ignores the volume
  facts (it has no headset volume).
- Detection runs in `app.rs` before audio starts; `profile.rs` gets a pure
  function that applies a detected headset to the resolved profile.
- The button device is opened through its `/dev/input/by-path/...` name (USB
  port based) rather than `by-id`, whose name includes the headset's serial
  number.

## 7. Security and privacy threat review

- **Assets:** microphone audio (unchanged handling: in memory, discarded),
  button presses, the headset's volume setting.
- **Trust boundaries:** Linux input devices and the ALSA mixer. The headset is
  identified by USB IDs that any USB device can claim; a device pretending to
  be EarPods could at most act as a microphone and three buttons, the same as
  any USB headset the owner chooses to plug in.
- **Permission (owner decision: approved).** Reading the buttons needs access
  to one `/dev/input/event*` node. Chosen: a udev rule that gives the logged-in
  person access to **only** input devices with Apple's EarPods IDs
  (`TAG+="uaccess"`). Rejected: adding the account to the `input` group, which
  would let every program the person runs read every keyboard.
- **Exclusive grab:** while voice mode runs, the EarPods buttons go only to
  Independence (so the middle button doesn't also pause music). They return to
  the desktop on exit, including on errors.
- **Logging:** only event names are logged (existing rule). The headset's name
  appears on screen only; no serial numbers or device paths are logged.
- **Cancel sound:** fixed audio built in code; no file is read and no
  microphone or answer content is involved. It is queued after the
  cancellation and dropped by the next press, so it cannot be recorded into
  a new question by Independence (another app recording at the same time
  could hear it, like any sound). New dependency `hound` 3.5.1 (no
  dependencies of its own), via Rodio's own feature.
- **Volume:** the headset volume is restored on exit. A crash that skips
  cleanup could leave the changed level; it is the same setting the desktop
  volume keys change, so the owner can always reset it.
- Review: complete for this scope; no unresolved owner approvals.
  [Checklist](../security/REVIEW_CHECKLIST.md).

## 8. Automated tests

- Detection: finds the EarPods card and button node in a fake `/proc/asound`
  and `/sys/class/input` tree; ignores other devices; no headset → none.
- Profile application: fills mic and speaker only when not chosen explicitly;
  `--headset off` disables it; parsing of `--headset`.
- Button maps: a hold map turns play/pause into talk press/release, a click
  map turns each press into one click and ignores releases; volume keys
  become volume facts; autorepeat and other keys ignored; keyboard
  map unchanged (existing tests).
- Volume stepping: pure step arithmetic (clamped at the ends).
- Cancel sound: the cue renders once to a short WAV Rodio can decode; the
  worker plays it in queue order without calling Piper; it does not count as
  speech; start and send clicks make no sound; stopping plays exactly one.
- Runtime: volume facts never start a recording or reach the controller.
  Clicks: first starts recording, second sends, a click during transcription
  stops without asking the model, a click while the model answers stops it
  without opening the microphone, and the next click starts again.
- No test opens real hardware.

## 9. Manual verification procedure

Needs the EarPods, a one-time `sudo` for the udev rule, Ollama and the voice
files. See the completion report for what was actually run.

0. Read-only hardware check (no permission needed):
   `cargo test real_headset -- --ignored --nocapture` prints the detected
   headset, its audio device ID, whether its buttons were found, and its
   current volume.
1. Install the rule (once, [docs/headsets.md](../headsets.md)), then unplug
   and replug the EarPods.
2. `cargo run -- --voice`: startup lists the headset.
3. Click the middle button, ask a question, click again: it answers in the
   EarPods. Ask a long question and click while it answers: it stops and
   the cancel sound plays; click again to ask another (the sound stops if
   it is still playing). Press ESC on the keyboard: the same sound.
4. Press + and −: the level changes on screen and in the voice.
5. Press P and ESC on the keyboard: photo and cancel still work.
6. Quit, play music: the middle button controls the music again, and the
   volume is back where it was.
7. `cargo run -- --voice --headset off`: laptop speakers and keyboard only.

## 10. Acceptance criteria

- With the EarPods plugged in, no audio flags are needed.
- Middle button click to start, click to send, click during an answer to
  stop; + and − change the headset
  volume; the keyboard keeps working.
- Without a known headset, behavior is unchanged (existing tests pass).
- Missing button permission is a warning, not a failure.
- The starting volume is restored on exit; the buttons are released.

## 11. Documentation updates

`docs/headsets.md` (new: use, permission rule, limits),
`docs/voice-and-language.md` (pointer), `README.md` (one line), `LEARNING.md`,
`docs/logging.md` (new events), `docs/milestones/README.md`.

## 12. Completion report

**Files changed:** `src/headset.rs` (new), `src/listen/evdev.rs` (`ButtonMap`,
`TalkMode`), `src/listen/controls.rs` (`TalkClicked`, `VolumeUp`/`VolumeDown`,
`CombinedInputSource`), `src/launch.rs` (`--headset`), `src/profile.rs`
(`apply_headset`), `src/app.rs` and `src/audio_to_audio.rs` (startup wiring,
clicks, volume handling, cancel sound), `src/speak/cue.rs` (new, the cancel
sound), `src/speak/worker.rs` (cue requests skip Piper), `src/speak/mod.rs`,
`src/interface.rs` (messages), `src/lib.rs`, `Cargo.toml` (`alsa`, already in
the build through `cpal`; Rodio's `wav_output` feature, which adds `hound`),
`Cargo.lock`, `scripts/udev/70-independence-headset.rules`, and the docs
above.

**Run (2026-12-06, Framework Laptop 16, EarPods plugged in):**

- `sudo evtest` on the EarPods buttons (owner): play/pause, volume up and
  volume down report press (`1`) and release (`0`); holding the middle button
  for 2.4 s gave one press and one release, no voice-command key.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test`: pass (new tests: detection over a fake `/proc` and `/sys`
  tree, unsafe card names, volume stepping and percent, headset button map,
  combined source shutdown, `--headset` parsing, `apply_headset` precedence,
  volume presses never recording/cancelling/asking).
- `cargo test real_headset -- --ignored --nocapture`: found
  `Apple EarPods (USB-C)`, audio `alsa:plughw:CARD=EarPods,DEV=0`, buttons
  found, volume 61% (range 0–120), matching `amixer -c EarPods`.

- Owner installed the udev rule; `cargo run -- --voice` showed the headset
  and the middle button started "Listening...", but **holding it recorded
  silence**: every recording failed the silence check (`invalid_audio`
  in telemetry, 173,038 and 209,188 samples at 48 kHz). With no button
  held, the same microphone opened the same way (cpal, default config) had a
  normal peak level (about 0.14). The EarPods appear to mute the microphone
  while a button is held, like Apple's wired remotes. Owner chose click to
  start/stop, and that a click during an answer stops it.
- After the change: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test` pass (283 passed, 8 ignored), including new click tests.
- Owner tried click to talk on the EarPods: "seems to be working pretty
  well", and asked for a sound on cancel.
- After adding the cancel sound: `cargo fmt`, `cargo clippy --all-targets --
  -D warnings`, `cargo test` pass (287 passed, 8 ignored). The sound itself has
  not been heard yet; tests check the WAV and the queue, not a speaker.

**Pending (owner, needs the headset):** manual steps 3–7 with click to talk
(start, send, stop an answer with the cancel sound; + and −; keyboard photo and cancel; volume
restored and buttons released on exit; `--headset off`).

**Known limits:** a click right after stopping an answer may stop again
instead of starting, if the speech worker hasn't yet confirmed the stop (a
few milliseconds); startup detection only; one known headset; no sound on
volume change; a crash that skips cleanup could leave a changed volume.

**Owner approvals:** none outstanding (permission approach, volume scope, not
remembering the volume, click to talk with click-to-stop, and a short tone
on cancel added to this milestone were approved).
