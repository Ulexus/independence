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
