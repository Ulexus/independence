# a pocket device that runs Independence

*Idea, not an approved design. Written down 2026-12-02. Specs are from memory
and a few web searches; check them before buying anything.*

## the hardware worth knowing

- **MNT Reform.** An open-hardware Linux laptop with swappable processor
  boards. With the RK3588 board (up to 32 GB) it could run Independence, but
  slower than the current laptop.
- **MNT Pocket Reform.** A 7-inch handheld version of the Reform that takes the
  same processor boards. The closest existing product to "an open device you
  carry that boots into Independence".
- **bunnie's Precursor.** A secure, open-hardware pocket device (an FPGA running
  a small RISC-V processor, with an OS written in Rust) built so you can verify
  what's inside. Far too small for AI models, but a possible companion that
  holds Independence's keys and secrets.
- **AMD Strix.** AMD's laptop chips that combine a strong graphics chip and an
  AI accelerator (NPU) in one. Strix Point is the handheld/laptop version;
  Strix Halo is the much faster, power-hungry version for desktops and big
  laptops.
- **Strix Point (Ryzen AI 9 HX 370).** 12 cores, Radeon 890M graphics and a 50
  TOPS NPU at 15–54 W. Gaming handhelds already use it, and it's a modest step
  up from the laptop's 7940HS.
- **GMKtec EVO-X1.** An HX 370 mini PC about 11 cm square with 32 GB of fast
  soldered LPDDR5X-7500 and a 19 V / 120 W power brick. Take the board out,
  keep the cooler, and power it from a power bank.
  [Liliputing article](https://liliputing.com/gmktec-evo-x1-hx370-is-an-amd-strix-point-mini-pc-with-oculink-support/).
  Sold by GMKtec's store and Amazon. Get the original HX 370 model, not the
  EVO-X1 Pro (slower LPDDR5-6400 memory); 32 GB is enough for today's models,
  64 GB leaves room for bigger ones. Test it as a closed box on Linux before
  opening it (opening it likely voids the warranty).
- **Smallest standalone board.** The Framework 13 Ryzen AI 300 mainboard is
  made to run on its own, takes USB-C power and works with Framework's
  battery. SolidRun's Bedrock RAI300 is an industrial HX 370 module with slots
  for Hailo-10 cards.

## the plan

1. **Prototype.** Pull the board out of a Strix Point mini PC or laptop, like
   a Raspberry Pi is a bare board. Add a battery, microphone, speaker, camera,
   and button. Prove that Independence on this chip, in a pocket form factor,
   is fast enough and lasts long enough on battery.
2. **Design.** Industrial design and a custom circuit board in the shape we
   want.
3. **Manufacture.** Factories usually want 1,000 units minimum, so fund the
   first run through Kickstarter or Crowd Supply (where Precursor and the MNT
   Reform were funded).
4. **Cost per unit:** TBD.

Free experiment first: get Ollama using the current laptop's Radeon 780M
(Strix Point's smaller predecessor) and read the waterfall's model row.

## the hard part: step 2

A custom board around a bare Strix Point chip is hard. AMD usually sells these
chips only to large manufacturers under NDA, and routing fast memory takes
specialist board design.

The realistic path is **module + carrier board**, like the Raspberry Pi Compute
Module: buy a ready-made module with the chip and memory on it, and design only
the simpler carrier board it plugs into (power, battery charging, microphone,
speaker, camera, button). Candidates:

- **SolidRun Bedrock RAI300**: HX 370 module; sold through an inquiry form or
  sales email, price on request.
- **congatec conga-TCRP1** (COM Express) and **Advantech SOM-6874**: built on
  AMD's Ryzen AI Embedded P100 chips.
- **congatec conga-HPC/cRX1** (COM-HPC): built on Ryzen AI Embedded X100
  chips (Zen 5, RDNA 3.5, 50 TOPS NPU).

Embedded modules also promise years of availability, which consumer mini-PC
boards don't, and that matters for a product people back on crowdfunding.

## open questions

- Which module is smallest, and does it fit a pocket shape with its cooler?
- What does a module cost at 1 and at 1,000 units?
- Battery life while answering vs idle, measured, not estimated.
- Does the GPU or the NPU do the model work on Linux, and how fast?
