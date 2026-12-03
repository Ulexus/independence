# choose your pipeline

*Idea, not an approved design. Written down 2026-11-24 while making the Pi's
`--check` explain itself.*

## the idea

Independence is turning into a set of pipelines: a chain of local models and
devices that together do one thing well. Hearing → thinking → speaking is one
chain. Spanish tutoring is the same chain with a different Whisper model, a
different voice, and (eventually) a different prompt. Photo questions add the
camera and a vision model.

So what if the interface were literally "choose your pipeline"?

- **Your current installation.** A screen (a TUI first) that shows what this
  machine has: which models are downloaded, which devices are attached, what
  each one is for, and whether it works right now. `--check` is the seed of
  this: green for working, red for what's missing, and a sentence on what each
  piece does.
- **Pipelines as goals.** "Tutor Spanish", "explain what I'm looking at",
  "dictate a note". Each goal is a chain of models and devices. Pick one and
  Independence runs it.
- **Know the hardware.** Every model has system requirements (memory, CPU/GPU/
  NPU, speed on a given board). Independence knows them, so it can say "this
  Pi + Hailo can run Spanish tutoring" or "this needs the laptop".
- **Everything on the image, not everything at once.** A bootable image could
  carry all the models and code. Only some fit in memory or run fast enough at
  the same time, and that's fine: the screen shows which pipelines this
  hardware can run *now* and which it could run on a better device.
- **Many devices.** One device is great at speech, another has the
  accelerator for vision. Pipelines could span devices.
- **The map.** Eventually a matrix: open models on one side, goals on the
  other, coloured lines between them for "good at this", "works", "too slow
  here". Interactive. A picture of what open models can do for you, offline,
  on hardware you own.

## what exists today that points this way

- Pipelines: `transcribe-and-speak` and `audio-to-audio` (`--pipeline`).
- Backends: `ollama`, `hailo-vlm`, `fixture` (`--backend`).
- Hardware profiles: `raspberry-pi`, `raspberry-pi-hailo` (`--profile`).
- Swappable parts: `--tts-model`, `--whisper-model`, `--whisper-language`.
- `scripts/run-raspberry-pi-hailo.sh --check`: an installation report for one
  hardware profile.

## open questions

- What is a pipeline, exactly: a named file listing its parts and
  requirements? How small can that be before it becomes a framework?
- Where do requirements and measured speeds come from? Measured on real
  devices (like Milestone 8's tokens/s), not copied from model cards.
- Privacy: pipelines that span devices send audio, photos, or text between
  them. That needs the same care as any other network path.
- The one-boot setup: the same report could drive downloads ("Spanish
  tutoring needs ggml-base.bin and a Spanish voice; get them?").

## follow-up: a device you configure, then flash

*Added 2026-11-24, still an idea.*

The `--check` screen grew into a bigger picture: a TUI where you choose
everything a device should run, see whether it fits, and send it to the
device. Ultimately this is what gets flashed to an SD card, or sent over
USB-C, to a handheld.

### is this just a Raspberry Pi?

No. The Pi is the first hardware it runs on. Raspberry Pi Imager flashes a
general-purpose OS that you then log into, set up, and run programs on.

This is an OS that **boots straight into Independence**. Put the SD card in,
or turn on a device that was flashed at the factory, and the running program
is the first and only thing you see. There's no desktop, no login, and no
setup on the device itself. All of the choosing happens beforehand, on the
laptop, in the TUI, and the result is baked into what gets flashed.

The closest things are appliances and handhelds:

- **Game consoles and retro handhelds** (and images like Batocera): power on
  and you're in the program.
- **ESPHome**: write a config on your laptop, it builds firmware, flash it
  over USB, and the device just runs it.
- **Embedded Linux builders** (Buildroot, Yocto): build a minimal OS that
  contains exactly one product. This is the likely way to build it.

None of these is about AI pipelines, memory budgets, or a promise that the
device stays offline. Those three things are what make this different.

### one file describes the device

Everything here (the TUI, the arrows, the memory fit, flashing, `--check`)
can share one thing: a **manifest**. It is a file saying which device this
is, which pipelines it runs, and which parts those pipelines need.

```
device:    raspberry-pi-5 + hailo-10h   (8 GB RAM, 8 GB on the Hailo)
pipelines: english-assistant, spanish-tutor, photo-questions
parts:     whisper-base, piper-hal, piper-es-claude, qwen3-vl-2b, camera
```

Each tool then has one narrow job:

- the TUI edits the manifest;
- `--check` checks the device against the manifest (it already does this,
  but hard-coded);
- the flasher copies whatever the manifest says onto the SD card or over
  USB-C;
- Independence runs whatever the manifest says.

So the first real step isn't the TUI. It's turning today's Pi setup into
data.

### a TUI sketch

```
┌ Device: Pi 5 + Hailo-10H ─────────────────────────────────────────┐
│ RAM    ██████████░░░░░░  5.1 / 8 GB    Hailo ███████░░░  2.4 / 8 GB │
├ Pipelines ────────────────────────────────────────────────────────┤
│ [x] English assistant                                              │
│     🎤 mic → Whisper base.en → Qwen3-VL 2B (Hailo) → Piper HAL → 🔊 │
│ [x] Spanish tutor                                    shares Qwen ↑ │
│     🎤 mic → Whisper base → Qwen3-VL 2B (Hailo) → Piper es_MX → 🔊  │
│ [ ] Mandarin tutor            ⚠ needs g2pW (not downloaded)        │
│ [ ] Big-model chat            ✗ 14 GB, doesn't fit this device     │
├───────────────────────────────────────────────────────────────────┤
│ space: toggle   enter: details   d: download missing   f: flash    │
└───────────────────────────────────────────────────────────────────┘
```

(Numbers are illustrative, not measured.)

What the sketch makes clear:

- **Shared parts count once.** The Spanish tutor and the English assistant
  both use Qwen, so adding Spanish costs only a Whisper model and a voice.
  The memory bar should show that.
- **There are two separate memory budgets:** the Pi's RAM and the Hailo's
  own memory. Something can fit in one and not the other.
- **Loaded together vs switchable.** "Everything on the card, not everything
  in memory at once" means some pipelines stay loaded and others swap in
  when you switch. That is a real design choice, and it changes the maths.
- **Numbers come from measurement, not model cards.** Each part records how
  much memory it uses and how fast it runs on a given device, the way
  Milestone 8 measured tokens/s on the Pi.

### what could make it more than an installer

- **Offline as something you can see.** The device has no network path, and
  updates come only over the USB cable. The TUI shows exactly what's on the
  device and that nothing leaves it.
- **Goals first, models second.** Ask "what do you want to do?" (learn
  Spanish, ask about photos), then show which hardware can do it. This is
  the matrix idea above.
- **Devices are just profiles.** Pi + Hailo today, the handheld later, and a
  laptop as a "studio" that builds images. You choose pipelines on the
  laptop and send them to the device; the device itself only ever boots
  into Independence.
- **Nothing to set up on the device.** Because the OS contains only
  Independence and its models, there's less to go wrong and less that could
  leak: no other programs, no accounts, no background services.

### the main risk

This could turn into a general package manager or Linux distribution, which
is a huge project. Keeping it opinionated avoids that: a small set of
pipelines, measured on real devices, with a clear yes or no on whether each
fits.

### a small-steps path

1. **Manifest:** describe today's Pi setup as data. `--check` reads it
   instead of hard-coding the list. No TUI yet.
2. **Measurements:** record the memory use and speed of each part on the Pi.
3. **Read-only TUI:** show the installation, the pipeline arrows, and the
   memory bars (ratatui, Rust, fits the codebase).
4. **Editing TUI:** pick pipelines, see whether they fit, save the manifest.
5. **Bundle:** the laptop downloads and verifies everything the manifest
   needs and copies it to the device over USB.
6. **Image:** bake the bundle into a flashable SD card image.

Steps 1 and 2 are useful even if the TUI never happens.

### questions that shape it

- Several pipelines loaded at once, or one at a time with fast switching?
- What is the handheld? Is it Pi-based, and does it have the Hailo? That
  decides whether "flash over USB-C" is realistic.
- Just for Sam, or for other people too? If others, the TUI and the flashing
  need to work for someone who has never used a terminal.
- How does an offline device get updates: only by reflashing, or also over
  USB?
- Privacy review: the USB transfer and any multi-device pipeline are the
  only paths data can travel, so they need the same care as networking.
