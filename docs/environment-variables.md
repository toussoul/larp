# CLI Commands & Environment Variables Reference

---

## 1. CLI Subcommands (`larp.exe`)

| Command | Description |
|---|---|
| `larp.exe run "<game_exe>" --execute [--console series-x\|series-s] [--stream-budget <MB>]` | Runs the title (normally invoked via `series-s.cmd` / `series-x.cmd`). |
| `larp.exe zip-logs` | Bundles `logs/*.log`, `options.ini`, `controls.ini`, `crashes.log`, and `settings.ini` into `Larp\logs\larp-logs-<timestamp>.zip` with your Windows username stripped out. |
| `larp.exe config` | Displays active `LARP_GAME_DIR`, `LARP_CACHE_DIR`, and `LARP_DATA_DIR` paths. |

---

## 2. Environment Variables (`LARP_*`)

Set these in `Larp\bin\launch.ps1` (or in your shell before running `larp.exe run`):

### Input, Mouse & DualSense
| Variable | Values | Default | Description |
|---|---|---|---|
| `LARP_INPUT_LOG` | `0`, `1` | `0` | A log line each time the keys held or the focus change: whether the game window has the focus and which keys Windows says are down (to find where keys are lost, e.g. over a remote desktop). |
| `LARP_CONTROLS` | `auto`, `mnk`, `pad` | `auto` | `mnk` forces PC Mouse & Keyboard mode; `pad` disables Raw Input mouse capture; `auto` uses KB+M until a gamepad is used. |
| `LARP_MOUSE_SENS` | float (e.g. `1.0`, `1.5`) | `1.0` | Mouse look sensitivity multiplier (can also be set in `controls.ini`). |
| `LARP_MOUSE_INVERT_Y` | `0`, `1` | `0` | Inverts vertical mouse look when `1`. |
| `LARP_WHEEL_SCROLL_INVERT` | `0`, `1` | `0` | Inverts scroll-wheel weapon/radio cycling direction. |
| `LARP_VEHICLE_AUTO_CENTER` | `0`, `1` | `1` | Set `0` to keep the vehicle camera where you left it (no auto-center; build 1.0.2.1). Also `vehicle_auto_center` in `controls.ini`. |
| `LARP_KEYBOARD_DRIVING` | `0`, `1` | `0` | Set `1` for keyboard driving: at the wheel W / S are gas / brake, Shift / Ctrl lean, right / left mouse buttons are LB / RB (build 1.0.2.1). Also `keyboard_driving` in `controls.ini`. |
| `LARP_PROMPTS` | `auto`, `playstation`, `keys`, `xbox` | `auto` | In-game button icon style, chosen once at start. `auto` = key caps with `LARP_CONTROLS=mnk` or when no controller is connected, PlayStation symbols if a DualSense/DS4 is connected, otherwise Xbox; `keys` = PC keyboard key caps. |
| `LARP_DS_TRIGGERS` | `0`, `1` | `0` (`1` in `launch.ps1`) | Enables DualSense adaptive triggers over USB & Bluetooth. |
| `LARP_DS_TRIGGER_RUMBLE` | `0`, `1` | `0` | Mirrors controller rumble onto DualSense triggers. |
| `LARP_DS_LIGHTBAR` | `RRGGBB` hex or `off` | blue | Custom DualSense LED lightbar color (e.g. `FF0080`) or `off`. |

### Display, HDR, Upscaling & Frame Generation
| Variable | Values | Default | Description |
|---|---|---|---|
| `LARP_RESOLUTION` | `<WxH>` | title default | Selects the output at startup. On retail build 1.0.2.1, `3440x1440` enables native ultrawide output. `LARP_NATIVE_OUTPUT` and `LARP_NATIVE_SIZE` take precedence, in that order. |
| `LARP_DISPLAY_MODE` | `windowed`, `borderless`, `fullscreen` | `windowed` | Automatically enters Borderless or Exclusive Fullscreen at startup. |
| `LARP_DISPLAY_REFRESH` | `<Hz>` (`24..500`) | desktop | Target refresh rate when `LARP_DISPLAY_MODE=fullscreen`. |
| `LARP_DARK_TITLE` | `auto`, `1`, `0` | `auto` | Applies Windows 10/11 dark title bar (`auto` follows system theme). |
| `LARP_SKIP_INTRO` | `0`, `1` | `0` | Skips the intro movie at start (the 3840x2160, 450-frame first movie), straight to the menu. No later movie is skipped. |
| `LARP_SKIP_BINK` | `0`, `1`, `all` | `0` | Skips Bink movies: `1` those that play once (logos, intros), `all` the looping ones too (menu backgrounds, which then stay dark). Movies looked up by `GetProcAddress` are not wrapped. |
| `LARP_EXPOSURE` | `-2.0` .. `+2.0` | `0.0` | Live brightness offset in EV (also adjustable live in the `F10` menu). |
| `LARP_HDR` | `0`, `1` | `0` | Enables native HDR10 (`DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020`) when Windows HDR is on. |
| `LARP_HDR_MAX_NITS` | `200..10000` | EDID | Overrides display peak luminance reported to the title in HDR10 mode. |
| `LARP_HDR_PAPER_WHITE` | `80..500` | `150` | SDR HUD / UI brightness in nits when `LARP_HDR=1`. |
| `LARP_FG_HUDLESS` | `0`, `off`, `false`, `no` to disable | on | Frame generation excludes the title's interface (FSR `HUDLessColor`) by capturing the frame before the UI composite. Set to `0` only if that capture misbehaves; frame generation then works as before it existed. |
| `LARP_FG_PACE_MADE` | `0` to disable | on | Frame generation paces the shown frames from when the GPU has made the first generated one, not from the title's present. Before, the generated frame reached the screen a generation's GPU time late while the title's own frame kept its slot, so the gaps alternated short and long (judder at an even frame count). `0` restores the old timing. |
| `LARP_SWAP_BUFFERS` | `2..4` | `3` on Wine UMA with frame generation, else `2` | Back buffers of the swap chain. `3` avoids backbuffer acquisition stalls on Wine + UMA when frame generation is active or configured. |
| `LARP_DITTOSR_PATH` | `<folder>` | `dittosr\` beside `larp.exe` | Folder holding DittoSR's `amd_fidelityfx_dx12.dll` (and its `dittosr.ini`): the upscaler `dittosr` and the frame generator `ditto` in the `F10` menu. DittoSR's frame generation is given the frame without the interface and the interface is put back over its frames unmoved (off with `LARP_FG_HUDLESS=0`). |
| `LARP_MOUSE_CAMERA` | `direct`, `1`, `native` | unset (right stick) | Opt-in direct 1:1 mouse camera (no stick deadzone/smoothing) ported from Darner; `LARP_MOUSE_CAMERA_SENS` sets radians per mouse count (default `0.0015`). |
| `LARP_MAP_MOUSE` | `0` to disable | on (mouse & keyboard) | Mouse on the world map: click = waypoint, drag = pan, wheel = zoom, right click = back. |
| `LARP_FIRST_PERSON` | `0`, `1` | `0` | The title's own first-person view (also the `F10` `first_person` row and `F7` in game). Game build 1.0.2.1 only. |

### Mods, AMD Workarounds, Performance & Diagnostics
| Variable | Values | Default | Description |
|---|---|---|---|
| `LARP_NO_MODS` | `0`, `1` | `0` | Skips loading `.dll`/`.asi` files from `mods\` when `1`. |
| `LARP_DENORMALS` | `keep` | flushed | The game's threads (and the XMA decoder) run with denormal floats flushed to zero (MXCSR FTZ/DAZ), as on the console. Without it the game's audio decays into denormals that are 10–100× slower to compute: CPU time climbs over a session and after 20–30 minutes the sound crackles. `keep` turns it off (for comparison only). |
| `LARP_HOST_NAME` | `<file name>` (e.g. `host.exe`) | unset | From the start of `run --execute` until the mods are loaded (a `winmm.dll` proxy beside `larp.exe`, `mods\`; a library loaded early can pull the proxy in on its own), the process' main module goes by this file name, in the same folder, for mods that only start in a host program they know (`GetModuleFileNameW(NULL)` in their `DllMain`). Put back right after, so larp's own path is unchanged. `winmm.dll` is delay-loaded, so a proxy beside `larp.exe` is loaded by full path at that point instead of at process start; the log and the run summary name the `winmm.dll` in use. |
| `LARP_AGILITY` | `0` | unset (Agility SDK 1.620 from `bin\D3D12\`) | `0` runs on Windows' own D3D12 runtime instead of the bundled Agility SDK; buffer views then fall back to by-element. Without a `bin\D3D12\D3D12Core.dll`, or with one of another version, larp also asks Windows for that runtime or version. For bisecting `0x887A0005`. |
| `LARP_TRAINER` | `0`, `1` | `0` | Maps Z-ROX shared controller-hold page at `0x5A52_4F58_0000`. |
| `LARP_AMD_GLASS_PREPASS` | `0`, `1` | `0` on native Windows AMD, `1` under Wine/RADV and non-AMD | Keeps breakable-glass shader `cad3ecfdcdcf2a7d` when `1`; auto-skipped only on native Windows AMD (`amdxc64` crash workaround). |
| `LARP_LEAVE_OUT` | `<hash1>,<hash2>` | unset | Comma-separated 16-hex-char shader hashes whose pipelines should be skipped. |
| `LARP_PRELOAD_THREADS` | `low`, `medium`, `high`, `max`, `<1..32>` | `(logical / 4).clamp(2, 4)` on UMA steady-state; by processors and memory elsewhere | Worker thread count for background shader/pipeline compilation. Unset: 75% of the logical processors (2 to 24, capped at `(logical / 4).clamp(2, 4)` on UMA during gameplay), and one per logical processor while the game is held at its menu for the first compilation; both capped by installed memory (4 workers up to 16 GB, 6 up to 24 GB, 12 up to 32 GB, 16 up to 64 GB, 24 above). A value here sets one count for both. Each worker adds about 0.5 GB to `larp.exe` while compiling. |
| `LARP_PIPELINE_HOLD_PRIORITY` | `below`, `normal` | `below` | Priority of the compilation workers while the game is held at its menu. `normal` competes with everything else running on the PC for the whole first compilation, for a gain of about 3% in the one measured pair of runs; after the hold the workers are always below normal. |
| `LARP_PRELOAD` | `0`, `1` | `0` | Pipeline preload run: makes the pipelines earlier runs listed, saves the list and blobs, then exits before any input, so the next start's menu hold is short. `LARP_PRELOAD_FLUSH_S` (default `120`) is the longest wait for the blob writer before exiting; the run leaves as soon as every blob is written. |
| `LARP_WORKER_STACK_MB` | `0`, `<1..1024>` | `64` under Wine, Rust default elsewhere | Stack size of the pipeline worker threads. Under Wine, vkd3d-proton's DXIL to SPIR-V translation can recurse past the 2 MiB default. Reserved, not committed. `0` = Rust default (2 MiB). |
| `LARP_GUARD_HOT` | `<ms>`, `0` | adaptive `(frame_ms * 1.75).clamp(20, 200)` under Wine; `0` elsewhere | A guarded memory block the title writes again within this time of its guarding stays unguarded that long and is re-copied at each refresh instead. Fewer write faults and protection changes, which are far more costly under Wine. Explicit `<ms>` sets a fixed window; `0` = off. |
| `LARP_WINE_NO_SPARSE` | `0`, `1` | `1` on non-AMD Wine; `0` on AMD Wine/RADV and native Windows | No reserved (tiled) buffers: ray tracing structure memory, the positions pool and streamed geometry buffers are made whole. Works around an NVIDIA driver GPU VA mapping failure under Proton + vkd3d-proton (`intermapRegisterDmaMapping: Failed to insert new mapping node`) while keeping Tier 4 sparse mapping enabled on AMD RADV. `0` = keep reserved buffers. |
| `LARP_PIPELINE_CACHE_DIR` | `<folder>` | unset (`pipelines\` under `LARP_CACHE_DIR`) | Folder for the compiled pipeline cache only (`blobs-windows-v1-*`, `created-pipelines.bin`, `created-shaders.bin`, `quad-pipelines.txt`), e.g. on another drive; everything else stays under `LARP_CACHE_DIR`. Created if missing. Also `pipeline_cache_dir = <folder>` in `data\<title id>\settings.ini`; the variable wins over the file. A folder that cannot be created (or is inside the larp source tree) is reported with one warning and the default is used. Moving the folder does not move existing files: copy them, or the pipelines are compiled again. |
| `LARP_PIPELINE_BLOBS` | `0`, `1` | `1` | `0` keeps no compiled pipelines on disk (`pipelines\blobs-*`) and loads none from there: every pipeline is compiled anew each run, while the lists of earlier runs' pipelines are kept. A workaround for corruption from cached blobs under Wine with Mesa RADV (#732). |
| `LARP_ALIAS_SHARE` | `0`, `1` | `1` on UMA or low-VRAM budget, `0` otherwise | Shares host memory allocations across alias-pool resources on UMA systems and low-VRAM cards. |
| `LARP_UMA` | `0`, `1` | auto (D3D12 `UMA` or Wine DXGI APU heuristic) | Overrides Unified Memory Architecture detection (`1` forces UMA optimizations on APUs/iGPUs, `0` treats as discrete GPU). |
| `LARP_UMA_SINGLE_COPY` | `0`, `1` | `0` | Experimental opt-in for UMA hosts: skips creating separate mirrored GPU shadow buffers and keeps CPU-written upload/shared buffers directly mapped. |
| `LARP_INLINE_SMALL_COPIES` | `0`, `1` | `1` on UMA, `0` on discrete GPUs | Inlines small (`<= 512 KiB`) graphics-queue buffer copies directly on the graphics list when the copy queue is idle, avoiding cross-queue SDMA/fence synchronization. |
| `LARP_SWEEP_SETTLE` | `0`, `1` | `0` | `1` restores the legacy periodic full-GPU `settle()` drain before upload-page `sweep()` (every 5 s). By default (`0`), `sweep()` runs every 1 s using per-flight fence completion without draining active GPU work. |
| `LARP_PIPELINE_WAIT_MS` | `<ms>` (e.g. `8`) | `0` (off) | Opt-in per-frame wait budget (ms) for non-lasting graphics pipelines to eliminate shader-compilation hitches while driving. |
| `LARP_PIPELINE_DROP_GRACE_MS` | `<ms>` | `2500` | With `LARP_PIPELINE_WAIT_MS`: for this long after a pipeline's first dropped draw, its draws keep being dropped (the object appears a moment later) instead of the frame freezing until the driver has compiled it; after that they wait for it, so one-time draws are not lost (#335). `0` restores v1.1.6, where the second draw already waited the whole compile (0.2–2 s hitches while driving). |
| `LARP_KEEP_DRAWN_PIPELINES` | `0`, `off`, `false`, `no` to disable | `1` (on) | Keeps only the graphics pipelines that actual draws asked for in earlier runs (`drawn-pipelines.txt`) resident in RAM at startup to eliminate first-use hitches without requiring 64 GB RAM. Automatically pauses retention if Windows commit headroom falls below 4 GiB, and is disabled during `LARP_PRELOAD=1` runs. |
| `LARP_KEEP_GRAPHICS_PIPELINES` | `0`, `1` | `0` (off) | Keeps warmed graphics pipelines in system RAM to reduce first-use hitches. Enable only with **64 GB or more of installed system RAM** and sufficient Windows commit headroom. The page file and memory committed by other processes affect that headroom. The log reports current commit and the limit at startup, warns below 64 GiB of startup headroom, and checks every 30 seconds for headroom below 8 GiB during play. Set `keep_graphics_pipelines = on` under `[layer]` in `data\<title id>\settings.ini` for a persistent setting. The environment variable takes precedence when set. Restart to apply. |
| `LARP_LANGUAGE` | `auto`, `en`, `de`, `fr`, `es`, `pl`, `pt-BR`, `tr`, `zh-CN`, `zh-TW` | `auto` (OS UI) | UI/overlay/CLI language (also switchable live in the `F10` menu or via `--lang`). |
| `LARP_DSTORAGE_WORKERS` | `<1..64>` | `logical.min(4)` on UMA; logical cores elsewhere | Worker thread count for DirectStorage decompression. |
| `LARP_DSTORAGE_STAGING_MB` | `<16..512>` | `32` | DirectStorage staging buffer size in MiB for fast NVMe drives. |
| `LARP_STACKS_AT_KILL` | `0`, `1` | `0` | `1` prints every thread's stack when the title's 30 s watchdog kills the run (write to address 0, `+0x23cf683`), to name what the frame loop was stuck in. |
| `LARP_TITLE_WATCHDOG` | `0` | unset (left alone) | `0` tells the title's 30 s watchdog to quit (1.0.2.1 only), so a long stall is not ended as a crash at `+0x23cf683`. A real hang then stays a hang. |
| `LARP_MEMORY_ORPHANS` | `0`, `1` | `0` | Experimental (#468): releases the host copies of buffers the game has freed that only the address table of memory-reading shaders still holds, once idle for 8 frames, instead of keeping them until all 1,023 numbers are in use. Not yet checked in play; the `memory:` lines in the log (once a minute) show what it lets go. |
| `LARP_NO_ADVISOR` | `0`, `1` | `0` | Silences the startup XMP/EXPO RAM speed warning. |
| `LARP_HOST_RAM_FLOOR_MB` | `<MiB>`, `0` | `768` | Least free physical RAM (MiB) for making a new card-side shadow copy; below it copies stay on the host instead. `0` = off. Uploads that return host memory are never gated. |
| `LARP_NO_ADVISOR` | `0`, `1` | `0` | Silences startup NVIDIA shader heap and XMP/EXPO RAM speed warnings. |
| `LARP_D3D12_DEBUG` | `0`, `1` | `0` | Enables the Windows D3D12 debug layer (requires Graphics Tools optional feature). |
| `LARP_D3D12_DRED` | set / unset | unset | Device-removed data: on a device removal the log names the command each list stopped at and the faulting GPU address. Small CPU cost. |
| `LARP_BYTE_VIEWS` | `0` | unset (on where supported) | `0` makes every buffer view by element instead of `ID3D12Device15::TryCreateShaderResourceView` byte-offset views. For bisecting `0x887A0005`. |
| `LARP_SHADER_REPLACE` | `<folder>`, `0` | `bin\shader-replace` | Folder of replacement shaders; `0` runs every shader as translated (no folder needed). For bisecting `0x887A0005`. |
| `LARP_OWNERLESS_VIEWS` | `<n>`, `0` | `1048576` | How many view-table entries with no resource to free them are kept. A placed view that no longer fits a shape record becomes one, and nothing else frees it: about 15,000 a second once the shapes are full, 16.7 GB after 70 minutes, and the frame time doubles. `0` keeps them all, as before. The oldest past the cap are dropped. A slot still naming a dropped entry reads as no view until the title writes that slot again. |
| `LARP_KEPT_MIPS_MB` | `<MiB>` | one twenty-fourth of the card's target, bounded between 128 and 512 MiB | Overrides the ceiling for unused mip textures. `0` disables the cache. The card's budget can still cause earlier eviction. A smaller cache may reread textures when an area is revisited. |
| `LARP_YOUNG_WAIT` | `0`, `1`, `2` | `1` | After host memory was made (a heap, a committed texture; with `2` a committed buffer too), the submissions already running are waited for before a descriptor slot is written again: a running submission has no mapping of memory made after it was sent. Against device removals under RADV. `0` leaves it out. |
| `LARP_HEAP_FIRST_LANE` | `0`, `1` | `1` on AMD cards, `0` elsewhere | Pixel shaders read a descriptor heap index that is not marked non-uniform as one value for the whole wave before making the handle. Against page faults at addresses no resource has, on AMD cards (from larp-amd). Changes the translation: every shader is translated again once. |
| `LARP_NO_LIVE_QUADS` | `0`, `all`, `<hash1>,<hash2>` | three programs on AMD cards, `0` elsewhere | Pixel shaders whose discarded pixels stay with their 2x2 quad are translated with those pixels leaving at the discard instead. On AMD cards that form removed the device with a page fault (larp #353, #430; larp-amd #119). Default on AMD: `43fc2af1f70920f1,59b1ba494f18c894,c10e7d95d8266d2a`, the programs device-removed reports name. The programs taken are translated at every start, outside the translation cache, so `all` is slow. |
| `LARP_FAST_HEAP_TABLES` | `0`/`off` to disable (takes effect on restart) | on | Fast-path `(list.id(), heaps)` cache check in `draw::State::heap_buffers` and `view_shifts`. |
| `LARP_OPT_COPY_BATCH` | `0`/`off` to disable (takes effect on restart) | on | Unifies disjoint `pieces_send` + `small_send` + `heapfeed` copies into one `copy_send`, sorts/coalesces contiguous copies, and orders overlapping runs on one `ID3D12GraphicsCommandList7` with a `COPY_DEST` global enhanced barrier. |
| `LARP_OPT_VIEW_MIRROR` | `0`/`off` to disable (takes effect on restart) | on | Skips redundant `null_for` D3D12 calls via per-slot `null_kind`, shadows `strides` to avoid no-op WC GPU memory flushes, and uses a lock-free `is_buffer` bitset in `HostHeap::note_buffer` (on top of 64-stripe `HostHeap::made`). |
| `LARP_OPT_LIST_REUSE` | `0`/`off` to disable (takes effect on restart) | on | Skips redundant `HostList::clear()` in `HostList::reset()` on already-released lists, guards empty `own_back()`, and batches `SPARE_STATES`/`IDLE` locks in `list::recycle()`. |
| `LARP_OPT_RELEASE_HELD` | `0`/`off` to disable (takes effect on restart) | on | Skips contending on `RELEASING` during speculative `queue::release_held` calls (`try_lock` + `RECHECK` handoff), and drops completed release-only COM uploads/shadows on a bounded low-priority `larp-reaper` thread. |
| `LARP_AUDIO_LOCK` | `1` to enable, `0`/`off` to disable | off | Locks APU heap pages (XMA input and rings) in the process's working set, up to 1 GiB, so a long session that has paged most of larp's committed memory out does not make a burst of new voices wait on those pages and miss the mixer's deadline. |
| `LARP_KEEP_GAME_TAA` | `1` / `true` / `on` / `yes` | off | Keeps the title's built-in TAA pass enabled when FSR or DittoSR is active instead of bypassing it (`taa=0`) to prevent double temporal filtering. |
| `LARP_EVEN_PACING` | `0`, `1` | `0` | Frame pacing: a frame begins at least one frame interval after the last one began, and is never begun early to catch up after a late one (otherwise a 45 ms frame at a 33 ms cap is followed by one 14 ms later, which frame generation shows as judder). From Zelbrad/VIda-LARP; not yet measured here. |
| `LARP_FSR_AUTO_EXPOSURE` | `0`, `off`, `false`, `no` to disable | title / FSR default | Experimental AMD FSR-only override: clears `FFX_UPSCALE_ENABLE_AUTO_EXPOSURE` when creating the FSR context. Unset preserves the title's flags. Ignored by DittoSR. |
| `LARP_FSR_PRE_EXPOSURE` | positive finite float (e.g. `0.25`) | title default | Experimental AMD FSR-only override for `DispatchUpscale::pre_exposure`. Invalid, zero, negative, NaN and infinite values are ignored. Ignored by DittoSR. |
| `LARP_KEEP_GAME_TAA` | `1` / `true` / `on` / `yes` | off | Keeps the title's built-in TAA pass enabled when DLSS, FSR, or DittoSR is active instead of bypassing it (`taa=0`) to prevent double temporal filtering. |
| `LARP_DXC_JOBS` | `<1..16>` | `min(cores, 4)` | Build-time worker cap for parallel `dxc` replacement shader compilation in `apps/larp/build.rs`; large shaders (`>150 KiB`, e.g. `191ecaed66eea3b1`) remain serialized to bound peak compiler memory. |
| `LARP_FSR_AUTO_EXPOSURE` | `0`, `off`, `false`, `no` to disable | title / FSR default | Experimental AMD FSR-only override: clears `FFX_UPSCALE_ENABLE_AUTO_EXPOSURE` when creating the FSR context. Unset preserves the title's flags. Ignored by DLSS and DittoSR. |
| `LARP_FSR_PRE_EXPOSURE` | positive finite float (e.g. `0.25`) | title default | Experimental AMD FSR-only override for `DispatchUpscale::pre_exposure`. Invalid, zero, negative, NaN and infinite values are ignored. Ignored by DLSS and DittoSR. |
| `LARP_TEXTURE_AT_CACHE` | `1`, `on`, `true`, `yes` to enable | `0` (off) | Opt-in bounded per-thread cache (up to 16,384 entries/thread) for canonicalized `(address, desc)` lookups in `resource::texture_at`, avoiding `PLACED_TEXTURES` mutex contention on repeated draws (`PLACED_TEXTURES` is append-only for process lifetime). Trades small per-thread RAM (~1 MiB worst case per recording thread) for lower lock contention; tested only on Linux (Proton / vkd3d-proton) with NVIDIA GeForce RTX 5090 (not yet measured in isolation on native Windows D3D12, AMD, or Intel). |
