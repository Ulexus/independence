# how a computer runs a language model: a worksheet

*Written 2026-12-04 for my Framework Laptop 16 (Ryzen 9 7940HS, Radeon 780M).
Every "try it" runs on that laptop; the "you should see" numbers were
measured on it.*

## how to use this

Work through the stations in order; each takes 5–15 minutes. Every station
has:

- **the idea**, with an analogy;
- **words to know**, the vocabulary;
- **try it**, commands to run in a terminal (copy them as they are);
- **questions**: write your answer before opening the answers.

Run commands from the repository folder (`cd ~/code/independence`). Some
experiments stop or reload the model; **quit Independence first** so you don't
interrupt a voice session.

> **The analogy used all the way through:** the model is a giant **cookbook**
> printed in numbers. Memory (RAM) is the **kitchen counter** the cookbook sits
> on. The CPU and GPU are the **cooks**. And there's one strange rule: to
> write each word of an answer, a cook has to read the *entire* cookbook,
> every page, once.

---

## station 1: a model is a file of numbers

**The idea.** A language model is mostly one huge list of numbers called
**weights**. Training set those numbers; running the model is multiplying your
words through them. The more weights, the more the model "knows", and the
bigger the file.

To save space, weights are **quantized**: stored with fewer bits each.
Originally each weight is 16 bits (2 bytes); `Q4_K_M` squeezes most of them
to about 4.5–5 bits. A little less accurate, about a quarter of the size.

**Words to know**

| Word | Meaning |
| --- | --- |
| weight / parameter | one number in the model. "4B" means about 4 billion of them. |
| quantization | storing each weight with fewer bits to shrink the model |
| `Q4_K_M` | a common quantization: about 4.5–5 bits per weight on average |
| bit / byte | a byte is 8 bits. GB = a billion bytes. |

**Try it**

```bash
ollama show qwen3-vl:4b-instruct
ollama list
```

You should see `parameters 4.4B`, `quantization Q4_K_M`, a "Projector" section
(the part that turns photos into something the model can read), and in
`ollama list`, `qwen3-vl:4b-instruct ... 3.3 GB` and `qwen3:8b ... 5.2 GB`.

**Questions**

1. Size ≈ parameters × bits per weight ÷ 8. Using 4.4 billion and about
   5 bits, how many GB is the model? Is that close to what `ollama list`
   says?
2. `qwen3:8b` has about 8.2 billion parameters. Predict its size, then check
   it against `ollama list`.
3. Without quantization (16 bits each), how big would the 4B model be?

<details><summary>answers</summary>

1. 4.4 × 5 ÷ 8 ≈ **2.75 GB**. `ollama list` says 3.3 GB; the difference is
   that some parts (like the photo projector) are kept at higher precision.
   Close enough: the formula gets you in the right range.
2. 8.2 × 5 ÷ 8 ≈ **5.1 GB**, and `ollama list` says 5.2 GB.
3. 4.4 × 16 ÷ 8 ≈ **8.8 GB**, almost three times bigger. Quantization is why
   these models fit on a laptop (or a Pi) at all.

</details>

---

## station 2: memory (RAM), the kitchen counter

**The idea.** The model file lives on the **SSD** (storage: big, permanent,
slow). To use it, Ollama **loads** it into **RAM** (memory: smaller,
temporary, very fast). Only what's on the counter can be cooked with.
Loading takes seconds, which is why Independence loads the model at startup and
keeps it loaded.

**Words to know**

| Word | Meaning |
| --- | --- |
| storage (SSD) | where files live permanently. The pantry. |
| memory (RAM) | where running programs and loaded models live. Erased at power-off. The counter. |
| load / unload | copying the model from SSD into RAM / removing it |
| keep alive | how long Ollama keeps a model loaded after its last use |

**Try it**

```bash
free -h
ollama ps
```

You should see about 60 GB "total" in `free` (64 GB installed; the rest is
reserved by the firmware and the GPU), and in `ollama ps`, the model with
`SIZE 8.0 GB` and `UNTIL Forever` (Independence asked Ollama to keep it loaded).

**Questions**

1. `ollama list` said 3.3 GB, but `ollama ps` says 8.0 GB. Write down a guess
   why. (Station 9 answers it.)
2. Why does Independence load the model before saying "Voice mode is ready",
   instead of on your first question?

<details><summary>answers</summary>

1. Hold that thought until station 9 (context and the KV cache).
2. Loading copies gigabytes from SSD to RAM and prepares the GPU, which takes
   seconds. Doing it at startup means your first question doesn't pay for it.

</details>

---

## station 3: CPU and GPU, two kinds of cook

**The idea.** The **CPU** is a few very smart, very fast cooks who can make
anything: yours has 8 **cores** (16 **threads**). The **GPU** is hundreds of
simpler cooks who all do the same step at the same moment: the 780M has
12 **compute units** of 64 cooks each, 768 in total. A language model is
almost entirely "multiply these millions of numbers", the same simple step
done over and over, which is exactly what the GPU's crowd is good at.

Your 780M is **integrated**: built into the same chip as the CPU (AMD calls
the combination an **APU**). A gaming PC's graphics card is **discrete**: a
separate card with its own memory.

Software needs a way to send work to the GPU:

| Word | Meaning |
| --- | --- |
| driver | the part of Linux that runs the GPU. Yours is `amdgpu`. |
| Vulkan | a standard way for programs to use any GPU (AMD, Intel, NVIDIA). Ollama uses it for your 780M. |
| ROCm | AMD's own compute toolkit. Faster when it works, but it doesn't support the 780M's chip (`gfx1103`). |
| backend | which of these Ollama uses (cpu, Vulkan, ROCm, CUDA for NVIDIA) |

**Try it**

```bash
lspci -nnk | grep -A3 -i vga
nproc
watch -n 0.5 cat /sys/class/drm/card1/device/gpu_busy_percent
```

The last command shows how busy the GPU is, twice a second. Leave it running,
then in a second terminal ask the model something long:

```bash
ollama run qwen3-vl:4b-instruct "Explain photosynthesis in ten sentences."
```

Watch the number while it writes. Press `Ctrl+C` to stop `watch`.

**Questions**

1. What does `gpu_busy_percent` show while idle, and while the model writes?
2. Name your GPU's driver and the backend Ollama uses for it.
3. In the cookbook analogy, why is a crowd of 768 simple cooks better at this
   job than 8 brilliant ones?

<details><summary>answers</summary>

1. About 0 while idle, then high (often 90–100%) while writing.
2. Driver `amdgpu`; backend Vulkan (ROCm was dropped because it doesn't
   support `gfx1103`).
3. The work is millions of identical small multiplications that don't depend
   on each other, so 768 cooks can each take a slice at the same time. The CPU's
   cooks are faster one by one, but there are far fewer of them.

</details>

---

## station 4: shared memory, one counter for everyone

**The idea.** A discrete graphics card has its own counter (**VRAM**). Your
integrated 780M has **no memory of its own**; it shares the laptop's RAM with
the CPU. That's **shared** or **unified memory**. It's the same physical
memory chips either way; the question is only who may use which part.

Linux gives the 780M memory in two ways:

| Word | Meaning | On your laptop |
| --- | --- | --- |
| VRAM / "UMA frame buffer" | a slice of RAM the firmware (BIOS) reserves for the GPU at boot, GPU-only | 2 GB |
| GTT | ordinary RAM the GPU may borrow when it needs more | up to about 31 GB (Linux allows half your RAM) |

Ollama added the two together (`total="32.3 GiB"` in its log), which is how
an 8 GB model ran "on a GPU with 2 GB".

**Try it**

Print both numbers, plus how much is in use now:

```bash
for f in vram_total vram_used gtt_total gtt_used; do
  echo "$f $(( $(cat /sys/class/drm/card1/device/mem_info_$f) / 1024 / 1024 )) MiB"
done
```

With the model loaded you should see about `vram_total 2048`,
`vram_used ~1900`, `gtt_total ~31000`, `gtt_used ~7800`.

Now unload the model, run the loop again, then load it and run it once more:

```bash
ollama stop qwen3-vl:4b-instruct
# run the loop again
ollama run qwen3-vl:4b-instruct "hi"
# run the loop again
```

**Questions**

1. Which number dropped when you unloaded the model, and by about how much?
2. Where does most of the model live: reserved VRAM or borrowed GTT?
3. If the CPU and GPU share one counter, what might happen to the GPU's speed
   when the CPU is also busy reading lots of memory?

<details><summary>answers</summary>

1. `gtt_used`, by roughly the model's 8 GB (it should drop to a few hundred
   MiB). `vram_used` barely changes: that 2 GB also holds your screen.
2. Borrowed GTT. The 2 GB reservation is mostly for the display.
3. It can slow down: they take turns on the same memory. This is the price of
   shared memory (and the reason it's cheap and flexible).

</details>

---

## station 5: bandwidth, how fast pages reach the cooks

**The idea.** **Bandwidth** is how many gigabytes per second can move between
memory and the chip: the width of the doorway between the counter and the
cooks. It's the most important number for how fast a model *writes*.

Bandwidth = **transfers per second × bytes per transfer**:

- **memory speed** in MT/s (millions of transfers per second). DDR means
  "double data rate": two transfers per clock tick, so a 2,800 MHz clock is
  5,600 MT/s (**DDR5-5600**);
- **bus width**: how many bits move per transfer. Your laptop has two
  64-bit channels, 128 bits = 16 bytes.

| Word | Meaning |
| --- | --- |
| bandwidth | GB per second between memory and chip. The doorway's width. |
| MT/s | million transfers per second (memory speed) |
| channel / bus width | how many bits travel per transfer. More lanes = wider doorway. |
| DDR5 SO-DIMM | removable memory sticks (your laptop). Convenient, slower. |
| LPDDR5X | memory soldered right next to the chip. Faster, not upgradeable. |

**Try it**

```bash
cat /sys/class/drm/card1/device/pp_dpm_mclk
sudo dmidecode -t memory | grep -E "^\s+(Size|Type|Speed|Configured Memory Speed):"
```

You should see memory clocks `1000Mhz` and `2800Mhz` (the `*` marks the
current one; more on that in station 10), and from `dmidecode`, DDR5 sticks at
5600 MT/s.

**Questions**

1. Your laptop: 5,600 MT/s × 16 bytes = ? GB/s
2. Strix Point (EVO-X1): LPDDR5X-7500, 128-bit bus. Bandwidth?
3. Strix Halo: LPDDR5X-8000, 256-bit bus. Bandwidth?
4. Raspberry Pi 5: LPDDR4X-4267, 32-bit bus. Bandwidth?
5. Why do Strix Point boxes with soldered LPDDR5X beat ones with DDR5 sticks?

<details><summary>answers</summary>

1. 5,600 × 16 = 89,600 MB/s ≈ **90 GB/s**
2. 7,500 × 16 ≈ **120 GB/s**
3. 8,000 × 32 = **256 GB/s**
4. 4,267 × 4 ≈ **17 GB/s**
5. Soldered memory can run faster (7,500 vs 5,600 MT/s) because the wires are
   short; same bus width, so about a third more bandwidth.

</details>

---

## station 6: writing speed = bandwidth ÷ model size

**The idea.** Here's the strange rule from the start: to write **each
token**, the model reads **all its weights** once. So the cooks spend most of
their time waiting for pages to arrive through the doorway, not cooking. A
job limited like this is **memory-bound**, and its ceiling is simple:

```
most tokens per second ≈ bandwidth ÷ bytes read per token
```

| Word | Meaning |
| --- | --- |
| token | a piece of a word, about ¾ of an English word on average |
| writing (decode, generation) | producing the answer, one token at a time |
| eval rate | Ollama's name for writing speed, in tokens/s |
| memory-bound | limited by bandwidth, not by how fast the cooks work |

**Try it**

```bash
ollama run qwen3-vl:4b-instruct --verbose "Write three sentences about why the sky is blue."
```

`--verbose` prints timings after the answer. Find `eval rate`. You should see
about 26–29 tokens/s (once warmed up; see station 10).

**Questions**

1. The text part of the model is about 2.5 GB. With your ~90 GB/s, what's the
   most tokens/s it could write?
2. You measured about 28. What fraction of the ceiling is that?
3. Predict `qwen3:8b`'s writing speed (about 5 GB of weights). Then measure:
   `ollama run qwen3:8b --verbose "Write three sentences about why the sky is blue."`
   (It may think out loud first; that's fine.)
4. Predict the 4B model's speed on Strix Point and on Strix Halo.

<details><summary>answers</summary>

1. 90 ÷ 2.5 ≈ **36 tokens/s**.
2. 28 ÷ 36 ≈ **75–80%**. Real systems never reach 100% (other work, overhead),
   so this is near the limit, and a bigger GPU on the same memory wouldn't help
   much.
3. Ceiling 90 ÷ 5 ≈ 18; expect roughly **13–15 tokens/s**. Twice the weights,
   about half the speed.
4. Same ~75–80% efficiency: Strix Point 120 ÷ 2.5 × 0.78 ≈ **37 tokens/s**;
   Strix Halo 256 ÷ 2.5 × 0.78 ≈ **80 tokens/s**. Or Halo could run the 8B
   model at about 40, faster than the 4B runs now. (Estimates; only measuring
   on the real machine settles it.)

</details>

---

## station 7: the same job on CPU and GPU

**The idea.** CPU and GPU share the same memory and the same doorway, so why
did the GPU write almost twice as fast? The CPU's 8 cooks can't keep the
doorway full: they can't ask for pages fast enough, and they spend too long on
the arithmetic. The GPU's 768 cooks can.

**Try it.** In an interactive session you can tell Ollama to use zero GPU
layers (the model reloads, so quit Independence first):

```bash
ollama run qwen3-vl:4b-instruct --verbose
```

Then type these lines one at a time:

```text
/set parameter num_gpu 0
Write three sentences about why the sky is blue.
/bye
```

Then run the same question again normally (on the GPU) and compare.

**Questions**

1. CPU `eval rate`: ____ GPU `eval rate`: ____ (earlier measurements: 15.5
   and 28.3)
2. Compare `prompt eval rate` too. Which gap is bigger, reading or writing?
   Why might that be? (Station 8 explains.)

<details><summary>answers</summary>

1. About 15 vs 28: the GPU writes about 1.8× faster.
2. Expect reading to show the bigger gap (not yet measured here), because
   reading is limited by arithmetic (where 768 cooks crush 8), while writing is
   limited by the shared doorway. If your numbers disagree, that's a finding
   worth writing down.

</details>

---

## station 8: reading vs. writing

**The idea.** Answering has two phases:

1. **Reading** your question (**prefill**, or prompt processing). All the
   question's tokens are processed **together, in one batch**: the cookbook
   is read once and every token's page-work is done at the same time. Now the
   limit is the **cooks' arithmetic** (**compute-bound**), and the GPU shines.
2. **Writing** the answer (**decode**), one token at a time, each needing the
   whole cookbook. **Memory-bound** (station 6).

In Independence's waterfall, █ "processing" is reading and ▒ "writing" is
writing.

| Word | Meaning |
| --- | --- |
| prefill / prompt processing | reading the prompt, many tokens at once |
| prompt eval rate | Ollama's name for reading speed |
| batch | many tokens handled in one pass over the weights |
| compute-bound | limited by how fast the cooks calculate |

**Measured on this laptop (GPU, same model):**

| Prompt length | Reading speed |
| --- | --- |
| 18 tokens | 88 tokens/s |
| 215 tokens | 382 tokens/s |
| 806 tokens | 559 tokens/s |
| 1,594 tokens | 758 tokens/s |

**Try it.** Feed it Independence's teacher prompt (about 200 tokens):

```bash
ollama run qwen3-vl:4b-instruct --verbose "$(cat src/think/teacher.txt) Summarize the text above in one sentence."
```

Look at `prompt eval count` and `prompt eval rate`.

> **Watch out for the prompt cache.** If you send the *exact* same prompt
> twice, Ollama remembers the tokens it already read and skips them
> (`prompt eval cached` in the output), so the reading time looks impossibly
> fast. Change a word to get a fresh read. (The Pi's Hailo bridge had a cache
> like this too; restoring it turned out slower than re-reading, so
> Milestone 10 removed it.)

**Questions**

1. Why does reading get faster *per token* as the prompt gets longer?
2. Why is writing never anywhere near that fast?
3. Which phase would a stronger GPU speed up most? Which phase does more
   bandwidth speed up?

<details><summary>answers</summary>

1. The weights are read once per batch, whatever its size, so a long prompt
   shares that cost across more tokens and keeps more of the 768 cooks busy.
2. Writing can't be batched: each token depends on the one before it, so it's
   one full read of the weights per token.
3. A stronger GPU (more cooks) speeds up **reading**; more bandwidth (a wider
   doorway) speeds up **writing**. Strix Halo has both: a bigger GPU
   (40 compute units vs 12) and about three times the bandwidth.

</details>

---

## station 9: photos are tokens too, and so is the memory of the conversation

**The idea, part 1: photos.** The model can't see pixels. The **projector**
(vision encoder) cuts a photo into small patches and turns each into tokens,
which are then read like text. A big photo becomes **a lot** of tokens.

**Try it**

```bash
ollama run qwen3-vl:4b-instruct --verbose "Describe this picture in one sentence. ./images/radiant-figures.png"
```

The image is 1,254 × 1,254 pixels. You should see `Added image` and a
`prompt eval count` of about 1,538 tokens. Fresh (not cached) it took about
8 s to read.

**The idea, part 2: context and the KV cache.** **Context** is everything the
model holds in mind at once: system prompt, conversation, photos. For every
token in the context, the model keeps notes so it doesn't recompute them: the
**KV cache** (short for "keys and values"). Ollama reserves room for the whole
context window up front. On the GPU it chose a window of **32,768** tokens,
and those notes are why `ollama ps` says 8.0 GB, not 3.3.

| Word | Meaning |
| --- | --- |
| projector / vision encoder | turns a photo into tokens |
| image tokens | the tokens a photo becomes. More pixels, more tokens. |
| context window | the most tokens the model can hold in mind at once |
| KV cache | the model's per-token notes about the context, kept in memory |
| `num_ctx` | Ollama's setting for the context window size |

**Try it.** Shrink the window and watch the size change (quit Independence
first; the model reloads):

```bash
ollama run qwen3-vl:4b-instruct --verbose
```

```text
/set parameter num_ctx 4096
hi
```

While it's still open, in a second terminal:

```bash
ollama ps
```

**Questions**

1. The photo was about 1,538 tokens. How many seconds of reading is that at
   about 200 tokens/s? How does that explain why photo questions felt slow on
   the Pi?
2. `ollama ps` SIZE at 4,096 context: ____ GB. At 32,768: 8.0 GB. The
   difference ÷ 28,672 extra tokens = about how many KB per token?
3. Back to station 2: why does `ollama ps` (8.0 GB) differ from `ollama list`
   (3.3 GB)?
4. Independence keeps the last six exchanges. Why does that keep the context
   (and the reading time) from growing forever?

<details><summary>answers</summary>

1. 1,538 ÷ 200 ≈ **8 s**. The Pi's Hailo reads far more slowly, which is why
   Independence shrinks photos to 512 × 288 on the Pi: fewer pixels, fewer
   tokens.
2. Expect about **3.5–4 GB** at 4,096. (8.0 − 3.7) GB ÷ 28,672 ≈ **150 KB
   per token**. That's what each token's notes cost.
3. `ollama list` is the file (weights only). `ollama ps` is the loaded model:
   weights **plus** the KV cache reserved for a 32,768-token window.
4. Old exchanges are dropped, so the context, and the tokens re-read each
   turn, stay bounded.

</details>

---

## station 10: warm-up, why the first answer is slower

**The idea.** To save battery, the GPU and memory slow down when idle. The
memory clock drops from 2,800 MHz to 1,000 MHz (the `*` in `pp_dpm_mclk`),
and that's a narrower doorway. In one measurement here, the first answer
after idling wrote at 16.8 tokens/s and the next at 28.7. The likely reason
(not proven) is that the first request runs partly at the slow speeds until
the clocks ramp up; this station lets you check it.

| Word | Meaning |
| --- | --- |
| clock | how many ticks per second a part runs at (MHz) |
| power states (DPM) | the speeds a part switches between to save power |

**Try it**

```bash
watch -n 0.5 cat /sys/class/drm/card1/device/pp_dpm_mclk
```

In a second terminal, ask a question and watch the `*` move from `1000Mhz` to
`2800Mhz`, then back down a little after it finishes.

**Questions**

1. Why would the first question in a voice session be slower to write?
2. On a battery-powered pocket device, is this a bug or a trade-off?

<details><summary>answers</summary>

1. The memory and GPU clocks start low (narrow doorway) and take a moment to
   speed up.
2. A trade-off: low clocks when idle save battery, at the cost of a slower
   start. A device could raise clocks the moment you press the talk button,
   before the question even arrives.

</details>

---

## cheat sheet

| If you want... | it depends on... | your laptop | Strix Point | Strix Halo |
| --- | --- | --- | --- | --- |
| bigger, smarter models | **memory size** (GB) | 64 GB (about 31 GB usable by the GPU) | 32–64 GB | up to 128 GB |
| faster writing | **bandwidth** (GB/s) | ~90 | ~120 | ~256 |
| faster reading (and photos) | **GPU compute** (compute units) | 12 | 16 | 40 |

**Your numbers (qwen3-vl:4b-instruct):**

| | Value |
| --- | --- |
| model file | 3.3 GB (4.4B parameters, Q4_K_M) |
| loaded size | 8.0 GB with a 32,768-token context |
| writing, CPU | ~15.5 tokens/s |
| writing, 780M GPU | ~28 tokens/s (near the ~36 ceiling) |
| reading, GPU | ~90 to ~760 tokens/s depending on prompt length |
| one 1,254 × 1,254 photo | ~1,538 tokens, ~8 s to read |

**Final question:** using everything above, explain in two or three sentences
why the next device for Independence is about memory bandwidth more than
"a faster GPU". Then compare your answer to
[the pocket-device notes](../ideas/2026-12-02-pocket-device.md).

See also: [how the GPU was set up](ollama-gpu.md).

---

## station 11: read real spec sheets

**The idea.** Everything above, applied to machines you could actually buy.
For each one, the four numbers that matter for Independence: **memory size**
(which models fit), **memory type and bus width** (bandwidth, so writing
speed), **GPU compute units** (reading speed, especially photos), and
**power** (battery life and heat in a pocket device).

Prices were checked in late 2026, during a memory shortage that roughly
doubled them; check the links for current ones. Specs come from the
manufacturers' pages and reviews; confirm the exact configuration in any
listing before buying.

| # | Product | Chip | GPU (compute units) | Memory | Power | Price seen |
| --- | --- | --- | --- | --- | --- | --- |
| A | **Your Framework Laptop 16** (reference) | Ryzen 9 7940HS | Radeon 780M (12) | 64 GB DDR5-5600, 2 sticks, 128-bit | 35–54 W | (owned) |
| B | [Beelink SER8](https://www.notebookcheck.net/Beelink-SER8-PC-review-with-an-AMD-Ryzen-7-8845HS.857066.0.html) | Ryzen 7 8845HS | Radeon 780M (12) | 32 GB DDR5-5600, 2 sticks, 128-bit | 35–54 W | $500–650 in 2024–25; likely higher now |
| C | [Framework 13 mainboard (Ryzen 7040)](https://frame.work/marketplace/mainboards) | Ryzen 7 7840U | Radeon 780M (12) | your own DDR5-5600 sticks, 128-bit | 15–30 W | used/refurbished; varies |
| D | [Minisforum AI X1 Pro](https://www.bestbuy.com/product/minisforum-ai-x1-pro-370-mini-desktop-pc-copilot-support-ai-pc-amd-ryzen-ai-9-hx-370-32gb-memory-1tb-ssd-silver/CGCLRV3LQH) | Ryzen AI 9 HX 370 (Strix Point) | Radeon 890M (16) | 32 GB DDR5-5600, 2 sticks, 128-bit | 15–54 W | ~$1,060–1,360 |
| E | [GMKtec EVO-X1](https://www.notebookcheck.net/GMKtec-EVO-X1-mini-PC-review-New-boxy-design-with-Oculink-and-Ryzen-AI-9.961452.0.html) | Ryzen AI 9 HX 370 (Strix Point) | Radeon 890M (16) | 32 GB LPDDR5X-7500, soldered, 128-bit | 15–54 W | ~$1,150 |
| F | [GMKtec EVO-X2](https://www.gmktec.com/products/amd-ryzen%e2%84%a2-ai-max-395-evo-x2-ai-mini-pc) | Ryzen AI Max+ 395 (Strix Halo) | Radeon 8060S (40) | 64 or 128 GB LPDDR5X-8000, soldered, 256-bit | 45–120 W | $2,200 (64 GB), $3,500 (128 GB) |
| G | [Framework Desktop mainboard](https://frame.work/products/desktop-mainboard-amd-ai-max300) | Ryzen AI Max+ 395 (Strix Halo) | Radeon 8060S (40) | 64 or 128 GB LPDDR5X-8000, soldered, 256-bit | 45–120 W | $1,959 (64 GB system), $3,449 (128 GB); pre-order |
| H | [Advantech SOM-6873](https://www.advantech.com/en-us/resources/news/advantech%E2%80%99s-new-lineup-driving-native-ai-intelligence-with-the-latest-amd-ryzen%E2%84%A2-embedded-8000-series-processors) (module) | Ryzen Embedded 8000 | Radeon 780M-class (on top models) | up to 96 GB DDR5-5600, 128-bit | 15–54 W | by quote |

Useful facts for the questions:

- Your current model (`qwen3-vl:4b-instruct`) reads about **2.5 GB** of weights
  per token; on your laptop it writes at about **78%** of the bandwidth
  ceiling.
- `qwen3-vl:30b-a3b-instruct` is about **20 GB**, plus about **3 GB** for a
  32,768-token context, but reads only about **2 GB** per token (station 6's
  mixture-of-experts idea: only about 3 of its 30 billion weights are used per
  token).
- On Linux, an integrated GPU may borrow **about half of the RAM** by default
  (your 64 GB laptop: about 31 GB). Strix Halo machines can be set to give the
  GPU much more.
- Your laptop reads a 1,538-token photo in about **8 s**.

**Questions**

1. Work out the bandwidth (GB/s) of each product A–H. (Station 5: MT/s ×
   bytes per transfer. 128-bit = 16 bytes, 256-bit = 32 bytes.)
2. Predict how fast each would *write* with your current 4B model
   (bandwidth ÷ 2.5 GB × 0.78). Which ones would feel about the same as your
   laptop?
3. D and E have the **same chip**. Which is faster for Independence, by about
   how much, and why?
4. B costs far less than your laptop did. Why would Independence run about as
   fast on it?
5. Which products could run `qwen3-vl:30b-a3b-instruct` entirely on the GPU
   (about 23 GB) with default Linux settings?
6. Rank the products by how fast they'd **read a photo**. Roughly how long
   would F take for the photo your laptop reads in 8 s?
7. You're building **Independence Lite**: a battery-powered, pocket-sized
   device that works like your laptop does today. Which product is the best
   starting point, and which is the best path to a real product?
8. Is the 128 GB EVO-X2 (F) worth $1,300 more than the 64 GB one for
   Independence? What would you have to want to run to need it?
9. You have **$1,200** and want to learn whether a smarter model fixes
   Independence's answer quality. Which would you buy, and what would you
   test first?
10. A listing says "Ryzen 7 8845HS, 16 GB DDR5-5600 (1 × 16 GB)". What two
    problems does that single stick of memory cause for Independence?

<details><summary>answers</summary>

1. **Bandwidth:**
   - A, B, C, D, H (DDR5-5600, 128-bit): 5,600 × 16 ≈ **90 GB/s**
   - E (LPDDR5X-7500, 128-bit): 7,500 × 16 = **120 GB/s**
   - F, G (LPDDR5X-8000, 256-bit): 8,000 × 32 = **256 GB/s**

2. **Writing speed with the 4B model:** 90 ÷ 2.5 × 0.78 ≈ **28 tokens/s**
   (A, B, C, D, H, all the same as your laptop); E ≈ **37**; F and G ≈ **80**.
   (C may be a little lower at 15–30 W; see question 7.)

3. **E**, by about a third (120 vs 90 GB/s). Same chip, but E's soldered
   LPDDR5X-7500 is faster than D's removable DDR5-5600 sticks. For
   Independence the memory matters more than the chip's name.

4. Same GPU (780M) and the same memory (DDR5-5600, two sticks), so the same
   bandwidth, and writing speed is set by bandwidth. Your laptop's extra cost
   paid for the screen, keyboard and battery, not for model speed.

5. You need roughly 23–24 GB the GPU can borrow, so about **48 GB or more of
   RAM** with default settings: **A** (64 GB, about 31 GB borrowable), **F and
   G** (64 or 128 GB, and they can be set to give the GPU even more), and
   **H** if fitted with 64 GB or more. B, D and E come with 32 GB (about 16 GB
   borrowable): not by default. (Linux's limit can be raised, but on a 32 GB
   machine the model would leave little room for everything else.)

6. Reading depends mostly on compute units: **F = G (40) > D = E (16) >
   A = B = C = H (12)**, with C slowest because of its lower power limit.
   F has about 3.3× the compute units of your 780M, so roughly 8 ÷ 3.3 ≈
   **2.5–3 s** for the same photo. (A rough estimate: clock speeds and drivers
   matter too. Measure before trusting it.)

7. **Starting point: C**, the Framework 13 mainboard. It's a bare board made
   to run on its own from USB-C power, it's designed for a battery, it uses
   15–30 W, and it has the same GPU and bandwidth as your laptop. Expect
   writing close to today's and somewhat slower photo reading at low power;
   measure it. **Path to a product: H**, the Advantech module, because it's
   built for carrier boards and has long-term supply, which a consumer laptop
   board doesn't promise.

8. For Independence, **probably not**. 64 GB already fits the 30B-A3B model
   with room to spare. 128 GB only matters for models over about 50 GB, such
   as a dense 70-billion-weight model (about 40 GB, but it would write at only
   256 ÷ 40 × 0.78 ≈ **5 tokens/s**, too slow to talk to) or a very large
   mixture-of-experts model. Spend the money only once a bigger model is shown
   to be worth it.

9. **Cheapest test first: your own laptop.** Download
   `qwen3-vl:30b-a3b-instruct` (free) and see whether it fixes the answers
   that were wrong. Your laptop can already run it. Then, if it's clearly
   smarter, the $1,200 is better saved toward F (the EVO-X2, about 3× the
   bandwidth) than spent on E (only about a third faster than what you
   have).

10. (1) **Single channel:** one stick uses only one 64-bit channel, so
    bandwidth halves to about 45 GB/s, and writing drops to about 14 tokens/s.
    (2) **16 GB total:** the GPU can borrow only about 8 GB, enough for the 4B
    model but nothing bigger. Buy two matching sticks (2 × 16 GB or more).

</details>

---

## station 12: who makes what

**The idea.** No single company makes a computer. A laptop is a stack of
companies, the way a restaurant meal is a chain from farm to plate:

```
designs the chip ──► manufactures it ──► puts it on a board ──► sells the device
     AMD               TSMC (Taiwan)      Framework, GMKtec,      Framework, Amazon
                                          Advantech (modules)     sellers, ...
  + memory chips from Samsung, SK hynix or Micron
  + Wi-Fi, SSD, camera, ... from many more
  + software and models from yet others
```

**Words to know**

| Word | Meaning |
| --- | --- |
| chip designer | the company that designs the chip (AMD, Intel, NVIDIA, Apple, Qualcomm, Broadcom) |
| fab / foundry | a factory that manufactures chips. TSMC makes most of the world's advanced ones. |
| fabless | a designer without its own factory. AMD has been fabless since 2009. |
| Arm (the company) | designs processor cores and licenses them to other companies (the Pi's cores are Arm designs) |
| SoC / APU | "system on a chip": CPU, GPU and more on one chip. AMD calls its version an APU. |
| codename | a chip family's internal name (Phoenix, Strix Point, Strix Halo). Product names change; codenames tell you what's really inside. |
| OEM / ODM | the brand that sells the device / the factory that designs and builds it for them. Many Shenzhen mini PC brands use the same ODM boards. |
| module maker | turns a chip into a computer-on-module (congatec, Advantech, ARBOR, SolidRun) |
| vendor ID | a 4-digit code every PCI and USB device reports, saying who made it |

### the companies in Independence

| Company | Where | Makes | In Independence |
| --- | --- | --- | --- |
| **AMD** | USA | Ryzen CPUs, Radeon GPUs, XDNA NPUs, ROCm | your laptop's chip; Strix Point and Halo |
| **TSMC** | Taiwan | manufactures chips for AMD, Apple, NVIDIA, Qualcomm, ... | builds the chips AMD designs |
| **Samsung, SK hynix, Micron** | Korea, Korea, USA | memory (DRAM) chips | inside every memory stick and soldered memory; the 2026 shortage |
| **Intel** | USA | Core CPUs, Arc GPUs | your Meerkat (Iris Xe graphics) |
| **NVIDIA** | USA | GeForce GPUs, CUDA, Jetson boards | not used (most AI hardware is NVIDIA) |
| **Apple, Qualcomm** | USA | M-series, Snapdragon chips | not used (Apple's M chips also use unified memory) |
| **Arm** | UK | processor core designs | the Pi 5's Cortex-A76 cores |
| **Broadcom** | USA | the Pi 5's chip (BCM2712) | the Pi |
| **Raspberry Pi Ltd** | UK | Pi boards, Camera Module 3 | the Pi and its camera |
| **Hailo** | Israel | AI accelerators (Hailo-10H) | the Pi's model runs on it |
| **Framework** | USA | repairable laptops and mainboards | your laptop |
| **GMKtec, Beelink, Minisforum** | China (Shenzhen) | mini PCs | the EVO-X1/X2, SER8, AI X1 Pro |
| **congatec, Advantech, ARBOR, SolidRun** | Germany, Taiwan, Taiwan, Israel | computer-on-modules | the product path |
| **Alibaba (Qwen team)** | China | Qwen models | the language model |
| **OpenAI** | USA | Whisper (open weights) | speech to text |
| **Open Home Foundation** | international | Piper (originally from the Rhasspy project) | text to speech |
| **Ollama; ggml-org (llama.cpp)** | USA; open source | the model runner | runs the model on your GPU |
| **Khronos Group** | industry group | the Vulkan standard | how Ollama talks to the 780M |
| **Mesa** (open source) | community | RADV, the Vulkan driver for AMD | the "RADV" in Ollama's log |

### decoding AMD's names

The old style, used by your laptop:

```
Ryzen 9 7940HS
      │ ││││└┴─ HS = high-performance thin laptop (U = low power, HX = maximum power)
      │ │││└─── feature digit
      │ ││└──── 4 = Zen 4 cores
      │ │└───── 9 = market segment (9 = the high end)
      │ └────── 7 = 2023 model year
      └──────── 9 = tier (3, 5, 7, 9: higher is faster)
```

The new style (2024 on) is simpler: **Ryzen AI 9 HX 370** = "AI" brand, tier
9, HX = maximum power, 3xx = 2024–25 generation, 70 = position in it.
**Ryzen AI Max+ 395** is the Strix Halo family.

| Codename | Products | GPU | Cores |
| --- | --- | --- | --- |
| Phoenix | Ryzen 7040 (your 7940HS, 7840U) | Radeon 780M | Zen 4 |
| Hawk Point | Ryzen 8040 (8845HS), Ryzen Embedded 8000 | Radeon 780M | Zen 4 (a Phoenix refresh) |
| Strix Point | Ryzen AI 300 (HX 370), Ryzen AI Embedded P100 | Radeon 890M | Zen 5 |
| Strix Halo | Ryzen AI Max 300 (Max+ 395), Ryzen AI Embedded X100 | Radeon 8060S | Zen 5 |
| Gorgon Halo | Ryzen AI Max 400 | (newer; not covered here) | |

**Try it**

```bash
lscpu | grep -E "Vendor ID|Model name"
lspci -nn | grep -E "VGA|Network|Non-Volatile|Signal processing"
lsusb
cat /sys/class/dmi/id/sys_vendor /sys/class/dmi/id/bios_vendor
sudo dmidecode -t memory | grep -E "^\s+(Manufacturer|Part Number):"
```

What it showed on this laptop:

- `AuthenticAMD`, `AMD Ryzen 9 7940HS w/ Radeon 780M Graphics`
- `VGA ... [AMD/ATI] Phoenix1 [1002:15bf]`: the GPU, with its codename
- `Network controller: MEDIATEK Corp. MT7922 ... [14c3:0616]`: the Wi-Fi
- `Non-Volatile memory controller: Sandisk Corp WD Black SN850X ... [15b7:5030]`: the SSD
- `Signal processing controller: ... AMD IPU Device [1022:1502]`: the **NPU**,
  the AI accelerator Independence doesn't use (yet)
- `lsusb`: `Realtek Semiconductor Corp. Laptop Camera`, `Goodix Fingerprint`,
  `Framework Laptop 16 Keyboard Module`, `Genesys Logic` hubs
- `Framework`, `INSYDE Corp.` (Insyde wrote the BIOS)
- `dmidecode`: the maker of your memory sticks (you'll see it; it wasn't
  checked here because it needs your password)

The `[1002:15bf]` part is the vendor ID and device ID. **1002** and **1022**
are both AMD (1002 was ATI's, the graphics company AMD bought in 2006),
**8086** is Intel, **10de** is NVIDIA.

**Questions**

1. Which company designed your CPU, GPU and NPU? Which company manufactured
   the physical chip?
2. Who made your Wi-Fi, your SSD and your camera? Which command told you each?
3. Which company made your memory sticks?
4. Decode **Ryzen 7 8845HS**: year, tier, core generation, power class. Which
   codename is it?
5. In station 11, group products A–H by codename. Which groups would run
   Independence at the same speed?
6. On the Pi: who designed the CPU cores, who made the chip, who made the
   board, who made the AI accelerator?
7. Why did the 2026 memory shortage raise the price of *every* product in
   station 11, from every brand?
8. Which parts of Independence's software come from which companies? Which
   could be swapped for another company's without changing the hardware?
9. If you built a product on the Advantech module (H), list the companies you
   would depend on. Which one would be hardest to replace?
10. Your laptop has an NPU (`AMD IPU Device`). Why might Independence use it
    someday, and why doesn't it now?

<details><summary>answers</summary>

1. **AMD** designed all three (they're one chip). **TSMC** manufactured it;
   AMD has no factories of its own.
2. Wi-Fi: **MediaTek** (`lspci`). SSD: a **WD Black** drive, listed under
   **SanDisk** (Western Digital's flash-storage business, which became its
   own company, SanDisk, in 2025; `lspci`). Camera: **Realtek** (`lsusb`).
3. Whatever `dmidecode` printed under "Manufacturer": most likely Samsung,
   SK hynix or Micron (or a brand like Crucial, which is Micron).
4. Ryzen **7** = tier; first **8** = 2024 model year; second **8** = market
   segment (the upper end of Ryzen 7); **4** = Zen 4; **5** = feature digit
   (the higher version); **HS** = high-performance thin laptop. Codename
   **Hawk Point**, a refresh of your Phoenix chip, with the same 780M GPU.
5. **Phoenix/Hawk Point (780M):** A, B, C, H. **Strix Point (890M):** D, E.
   **Strix Halo (8060S):** F, G. Same codename doesn't guarantee the same
   speed, though: memory decides writing speed, which is why D and E differ
   (station 11, question 3).
6. Cores: **Arm** (Cortex-A76). Chip: **Broadcom** (BCM2712). Board:
   **Raspberry Pi Ltd**. Accelerator: **Hailo**.
7. Almost all DRAM comes from three companies (Samsung, SK hynix, Micron).
   Every brand buys from the same few suppliers, so when memory gets scarce,
   everyone's price goes up.
8. Model: **Alibaba** (Qwen). Speech to text: **OpenAI** (Whisper, run by
   ggml-org's whisper.cpp). Speech: **Open Home Foundation** (Piper). Runner:
   **Ollama** and **ggml-org** (llama.cpp). GPU access: **Khronos** (Vulkan)
   and **Mesa** (RADV), on **AMD**'s `amdgpu` kernel driver. All of it is
   swappable software: another model, another speech engine, another runner.
   The hardware stays the same; Independence's Ollama backend already accepts
   any model Ollama can run.
9. **AMD** (chip design), **TSMC** (manufacturing), a **memory maker**,
   **Advantech** (module), whoever makes and assembles **your carrier board**,
   and the makers of the microphone, speaker, camera, battery and case. The
   hardest to replace is **AMD's chip** (and TSMC behind it): switching
   would mean a different module and different carrier board. Advantech is
   easier, since COM Express is a standard and congatec makes compatible
   modules.
10. An NPU runs AI models using far less power than the GPU, which is ideal
    for a battery device. Independence doesn't use it yet because Ollama and
    llama.cpp don't run models on AMD's NPU on Linux; that needs AMD's own
    tools (Ryzen AI software) and specially converted models. A good future
    experiment, not a quick switch. (True as of late 2026; check again,
    since NPU support is changing quickly.)

</details>
