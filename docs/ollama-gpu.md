# how i configured my gpu on my system76 meerkat device

## identify the gpu and its driver 

```bash
lspci -nnk | grep -A3 -Ei 'vga|3d|display'
lspci | grep -i 'vga\|3d\|2d'
```

### what this does

`lspci` lists the pci devices attached to the comptuer, including graphics controllers, network adapters, and storage controllers

### why i used this 
i wanted to identify the gpu on the device and determine if linux loaded its driver.

the server reported:

```bash
Intel Corporation Raptor Lake-P [Iris Xe Graphics]
Kernel driver in use: i915
```

which means that linux recognized the gpu and loaded intels' i915 graphics driver (a lot of this i don't understand... need to dig in more)

## check ollama is running

```bash
ollama run --help
ollama run qwen3:8b
ollama ps
```

### why i did this 

`ollama ps` shows me if ollama is using cpu or gpu for inference. i got:

```bash
NAME        SIZE      PROCESSOR    CONTEXT
qwen3:8b    5.9 GB    100% CPU     4096
```

## inspect logs 

```bash
sudo journalctl -u ollama -b --no-pager -n 100

sudo journalctl -u ollama -b --no-pager \
  | grep -Ei 'vulkan|gpu|library|inference' \
  | tail -n 40
```

`journalctl` reads logs from `systemd`'s journal


### why i did this
ollama's installer reportered no nvidia or amd gpu (because i have an intel gpu)

in the logs:

```bash
OLLAMA_VULKAN:true
OLLAMA_IGPU_ENABLE:
```

`vulkan` support was enabled, but ollama wasn't detecting an eligible gpu. the `OLLAMA_IGPU_ENABLE` flag was unset 


## install vulkan support 

```bash
sudo apt install -y mesa-vulkan-drivers libvulkan1 vulkan-tools
```

## enable integrated gpu support in ollama

```bash
sudo systemctl edit ollama

cat /etc/systemd/system/ollama.service.d/override.conf
```

### why i did this

`systemctl edit ollama` opens an idtor to create or modify a systemd configuation. i added:

```bash
[Service]
Environment="OLLAMA_IGPU_ENABLE=1"
```


## applying the changes

```bash
sudo systemctl daemon-reload
sudo systemctl restart ollama
```

## verify gpu acceleration

```bash
ollama run qwen3:8b
ollama ps
```

and the output!

```bash
NAME        SIZE       PROCESSOR    CONTEXT
qwen3:8b    10.0 GB    100% GPU     32768
```

# how i configured the gpu on my framework laptop (radeon 780m)

*2026-12-04. framework laptop 16, amd ryzen 9 7940HS with radeon 780M
integrated graphics, linux mint 22, ollama 0.40.14.*

same problem as the meerkat: ollama found the gpu but skipped it because it's
integrated.

## what the logs said

```bash
journalctl -u ollama -b --no-pager | grep -iE "gpu|vulkan|rocm|gfx" | tail
```

two lines mattered:

```text
dropping ROCm device — no rocblas support for gfx target ... gfx_target=gfx1103
dropping integrated GPU; to enable, set OLLAMA_IGPU_ENABLE=1 ... description="AMD Radeon 780M (RADV GFX1103_R1)"
```

- **rocm** (amd's compute stack) doesn't support the 780M's chip (`gfx1103`),
  so ollama dropped it. there's a workaround (`HSA_OVERRIDE_GFX_VERSION`), but
  i didn't need it.
- **vulkan** (the graphics api, through mesa's `radv` driver) found the 780M
  fine, but ollama skips integrated gpus unless `OLLAMA_IGPU_ENABLE=1` is set.

the vulkan drivers were already installed (`mesa-vulkan-drivers`,
`libvulkan1`), and `OLLAMA_VULKAN` was already on by default.

## the file i changed

**`/etc/systemd/system/ollama.service`**, the service file the ollama
installer created. i added one line under `[Service]`, after `RestartSec=3`:

```ini
[Service]
ExecStart=/usr/local/bin/ollama serve
User=ollama
Group=ollama
Restart=always
RestartSec=3
Environment="OLLAMA_IGPU_ENABLE=1"
Environment="PATH=..."
```

```bash
sudo nano /etc/systemd/system/ollama.service   # add the line, ctrl+o, enter, ctrl+x
sudo systemctl daemon-reload
sudo systemctl restart ollama
```

### why the main file and not `systemctl edit`

on the meerkat i used `sudo systemctl edit ollama`, which puts the line in a
separate drop-in file (`/etc/systemd/system/ollama.service.d/override.conf`).
that's the cleaner way: re-running ollama's install script can replace
`ollama.service`, but not the drop-in. here i edited the main file directly
because it was simpler. **if `ollama ps` shows `100% CPU` again after an ollama
update, add the line back** (or move it to a drop-in).

to undo: delete the line, then `daemon-reload` and `restart` again.

## verify

```bash
ollama run qwen3-vl:4b-instruct "hi"
ollama ps
```

```text
NAME                    ID              SIZE      PROCESSOR    CONTEXT
qwen3-vl:4b-instruct    ef33995bb2ac    8.0 GB    100% GPU     32768
```

the bios only reserves 2 GB of memory for the 780M, but vulkan can also use
shared system memory: ollama's log reported `total="32.3 GiB"` for the gpu,
so the whole model fit and no bios change was needed. on the gpu ollama also
raised the context to 32,768 tokens, which is why the model takes 8 GB instead
of 3.6 GB.

## how much faster

same prompt, `qwen3-vl:4b-instruct`, temperature 0, three runs each:

| | cpu | 780M gpu |
| --- | --- | --- |
| writing the answer | 15.5 tokens/s | **28.3 tokens/s** (1.8×) |

(reading speed was too noisy to compare with a 45-token prompt.)

writing speed is mostly limited by memory bandwidth, and 28 tokens/s is close
to what this laptop's memory (about 90 GB/s) allows. so more speed needs
faster memory, not a bigger gpu: strix point (about 120 GB/s) or strix halo
(about 256 GB/s). see `ideas/2026-12-02-pocket-device.md`.

to see it in independence, run `cargo run -- --voice` and read the
waterfall's `model` row.
