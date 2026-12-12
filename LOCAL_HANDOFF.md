# Local Bring-Up & Clock-Tuning Handoff (`bazzite`, RTX 4060 Laptop `AD107M`)

**Updated:** 2026-12-11 10:06 CST  
**Repo:** `/var/home/slettela/nvdriver` (`QuixiAI/nvdriver` @ `8dd2d276`, `master`)  
**Host / Kernel:** `7.3.5-ogc3.1.fc45.x86_64` (Fedora/Bazzite ostree, `CONFIG_X86_KERNEL_IBT=y`, `CONFIG_MODULE_SIG=y`, `CONFIG_MODULE_SIG_HASH="sha512"`, `CONFIG_MODVERSIONS` unset)  
**Installed Userspace:** NVIDIA `620.73.04` (`nvidia-smi`, `libcuda.so.620.73.04`, `libnvidia-ml.so.1`, `/usr/share/vulkan/icd.d/nvidia_icd.x86_64.json`)

---

## 1. Hardware & Observed Stock Baseline (`0000:01:00.0`)

- **GPU:** `NVIDIA Corporation AD107M [GeForce RTX 4060 Max-Q / Mobile]` (`10de:28a0`, HP subsystem `103c:8bc2`, VBIOS `95.07.28.00.59`, 8188 MiB GDDR6).
- **Power & Clock Limits (`620.73.04`):**
  - Power limits: `5.00 W` min, `80.00 W` default, `110.00–112.49 W` current, `120.00 W` max. *(Note: observed one idle `nvidia-smi` telemetry spike of `588.21 W`.)*
  - CUDA `cuDeviceGetAttribute(CLOCK_RATE_KHZ)`: **`2250000` (2250 MHz)**; `MEMORY_CLOCK_RATE_KHZ`: **`8001000` (8001 MHz / 16 Gbps)**.
  - Under sustained load (`sm_89` PTX kernel and `llama-bench`), `nvidia-smi` observed **`P0`, `2415–2445 MHz` graphics/SM, `8001 MHz` memory**, capped by `Clocks Event Reasons -> Reliability: Active` (`0x400`), with VF table max `3105 MHz`.
  - NVML programmable VF offset bounds (`620.73.04`): GPCCLK `[-1000, +1000]` MHz, MCLK `[-2000, +6000]` MHz effective.

### Saved Stock `620.73.04` Vulkan `llama-bench` Baselines (`-ngl 99 -fa 1 -p 512 -n 128 -r 3`)
Saved persistently to:
- `/var/home/slettela/nvdriver/target/nv620-bench-m0.jsonl` (`out/m0`, `KHR_coopmat`)
- `/var/home/slettela/nvdriver/target/nv620-bench-vnkmv.jsonl` (`out/vnkmv`, `NV_coopmat2`, commit `29af1e9a6`)

| Model | Size | `out/m0` `pp512` | `out/m0` `tg128` | `out/vnkmv` `pp512` | `out/vnkmv` `tg128` |
|---|---:|---:|---:|---:|---:|
| `tinyllama-1.1b-chat-v1.0.Q4_0` | `606.5 MiB` | `12465.46 ± 5.38` | `319.33 ± 0.77` | `12453.65 ± 66.80` | `319.80 ± 2.92` |
| `Llama-3.2-3B-Instruct-Q4_K_M` | `1918.4 MiB` | `4366.30 ± 2.03` | `108.12 ± 0.56` | `5402.42 ± 2.73` | `106.50 ± 2.54` |
| `qwen2.5-3b-instruct-q4_k_m` | `2001.7 MiB` | `4180.83 ± 13.97` | `108.48 ± 1.48` | `4491.83 ± 34.94` | `107.81 ± 1.28` |
| `Qwen_Qwen3-4B-Q4_K_M` | `2375.9 MiB` | `2827.84 ± 95.09` | `84.71 ± 1.63` | `3570.97 ± 14.37` | `84.80 ± 1.28` |
| `google_gemma-3-4b-it-Q4_K_M` | `2368.2 MiB` | `3426.63 ± 39.95` | `82.55 ± 1.24` | `3996.42 ± 131.88` | `81.89 ± 0.45` |
| `qwen2.5-coder-7b-instruct-q4_k_m` | `4460.4 MiB` | `1930.52 ± 10.34` | `52.74 ± 0.32` | `2313.75 ± 1.73` | `53.16 ± 0.02` |
| `Meta-Llama-3.1-8B-Instruct-Q4_K_M` | `4685.3 MiB` | `1798.16 ± 2.18` | `50.24 ± 0.03` | `2300.04 ± 1.57` | `50.24 ± 0.01` |
| `Qwen_Qwen3-14B-IQ3_XXS` | `5661.7 MiB` | `1009.37 ± 2.13` | `33.27 ± 0.31` | `972.14 ± 0.25` | `33.41 ± 0.24` |

*(No CUDA `llama-bench` / `libggml-cuda` builds or `nvcc` are installed on the machine.)*

---

## 2. What Is Built & Staged

- **Rust toolchain:** `rustup` + `rustc 1.100.0 (0ef1bc386 2026-11-09)` with `x86_64-unknown-none` in `~/.cargo` / `~/.rustup`.
- **Built kernel modules** (`CCACHE_DISABLE=1 make modules uvm-bridge modeset-bridge`):
  - `/var/home/slettela/nvdriver/kernel-open/nvidia_rs.ko`
  - `/var/home/slettela/nvdriver/kernel-open/nvidia_rs_modeset.ko`
  - `/var/home/slettela/nvdriver/kernel-open/nvidia_rs_drm.ko`
  - `/var/home/slettela/nvdriver/kernel-open/nvidia_rs_peermem.ko`
  - `/var/home/slettela/nvdriver/kernel-open/uvm_bridge/nvidia_rs_uvm_bridge.ko`
  - `/var/home/slettela/nvdriver/kernel-open/modeset_bridge/nvidia_rs_modeset_bridge.ko`
- **Verification passed:**
  - `tools/check_kernel_module.py`: passed all 19 checks (`largest_stack: 1016`, `ibt_gate_enforced: true`, `no_Rust_object_calls_to_memcpy_memset_memmove: true`).
  - `tools/check_uvm_symbol_conformance.py` and `tools/check_modeset_symbol_conformance.py`: passed internal `nvidia_rs.ko` wiring checks (exact stock CRC gate skipped against host `620.73.04`).
  - `cargo test --workspace --lib`: `2 passed` (`nv-rs-abi`), `2316 passed; 0 failed; 158 ignored` (`nv-rs-core`).
- **Staged GSP-RM `620.85.02` firmware** (from `NVIDIA-Linux-x86_64-620.85.02.run`, SHA-256 verified against `analysis/driver-profiles/620.85.02/sources.json`):
  - `/var/home/slettela/nvdriver/target/nvdriver-fw/nvidia/620.85.02/gsp_ga10x.bin` (`2da65872affcb63ff5e72277e56aef1ccb879112c94c9dbade924690caf8e422`)
  - `/var/home/slettela/nvdriver/target/nvdriver-fw/nvidia/620.85.02/ucodes_ga10x.bin` (`2104976ffcb0104362fd0c2b7738bb1a5c5ad17e3903adcf05f1609906a92b64`)
  - *(Why `620.85.02`: host only has `620.73.04` firmware/userspace, `nvdriver` has no `620.73.04` profile yet, and `620.85.02` is compiled in with `open_items: 0`, audited against `ogkm-620.73.04`. `580` GSP-RM fails against `620.73.04` userspace.)*
- **Driver swap scripts** (`sudo -l` grants `NOPASSWD` for all three):
  - `/var/home/slettela/xval/gpu-to-nouveau.sh`
  - `/var/home/slettela/xval/gpu-to-nvidia.sh`
  - `/var/home/slettela/xval/gpu-to-nvidia-rs.sh` (`-rwxr-xr-x`, loads `nvidia_rs.ko` with `ga10x_gsp_rm=620.85.02 compat_chardev_major=1 uvm_sysfs_compat=1 runtime_engines=1 pci_target=* disable_cuda_p2=1`, `nvidia_rs_modeset.ko`, `nvidia_rs_drm.ko modeset=1`, and runs `tools/bind_dev_nodes.sh --bind`).

---

## 3. Current Blocker Before Reboot

- `sudo /var/home/slettela/xval/gpu-to-nvidia-rs.sh` failed at `insmod` with:
  `Key was rejected by service` (`-EKEYREJECTED`) because UEFI Secure Boot is enabled (`mokutil --sb-state` -> `SecureBoot enabled`), `/etc/pki/akmods/certs/akmods-ublue.der` has no local private key, and `nvidia_rs*.ko` are unsigned.
- Right before reboot, `nouveau` was unloaded and `/sys/module/firmware_class/parameters/path` was set to `/var/home/slettela/nvdriver/target/nvdriver-fw` (a reboot resets both cleanly).

---

## 4. Exact Post-Reboot Resume Steps

### Step 1: Secure Boot / MOK Signing
- **If you disabled Secure Boot in BIOS:** skip to Step 2.
- **If you enrolled a MOK key (e.g., `/root/mok/MOK.priv` + `/etc/nvdriver/MOK.der`) during reboot:**
  Verify enrollment and sign the modules (`sha512` required by `CONFIG_MODULE_SIG_HASH="sha512"`):
  ```sh
  mokutil --test-key /etc/nvdriver/MOK.der
  for ko in /var/home/slettela/nvdriver/kernel-open/nvidia_rs*.ko; do
    sudo /lib/modules/"$(uname -r)"/build/scripts/sign-file sha512 \
      /root/mok/MOK.priv /etc/nvdriver/MOK.der "$ko"
  done
  ```

### Step 2: Drop to Runlevel 3 Cleanly (No Frozen Desktop, No `kwin_wayland`/`Xwayland` Hold)
On this kernel there is **no `fbcon`** (`/dev/fb*` absent; `vtcon0` is `(S) dummy device`), and VTs use `kmscon --vt=%I --no-switchvt`. Your Plasma desktop runs inside `systemd --user` (`plasma-kwin_wayland.service` -> `/usr/bin/kwin_wayland_wrapper --xwayland`).

1. Switch to `tty3` (`Ctrl+Alt+F3`) and log in (or SSH in).
2. Isolate runlevel 3 and stop the user graphical session:
   ```sh
   sudo systemctl isolate multi-user.target
   systemctl --user stop plasma-kwin_wayland.service graphical-session.target
   loginctl list-sessions
   # If a wayland/greeter session remains:
   sudo loginctl terminate-session <GRAPHICAL_SESSION_ID>
   ```
3. Confirm nothing holds `/dev/nvidia*` or `/dev/dri/card0`:
   ```sh
   ps -eo pid,user,cmd | grep -E 'kwin_wayland|Xwayland|plasmalogin'
   sudo fuser -v /dev/nvidia* /dev/dri/card0 /dev/dri/renderD129
   ```

### Step 3: Load `nvidia_rs.ko` & Verify Baseline
```sh
sudo /var/home/slettela/xval/gpu-to-nvidia-rs.sh
nvidia-smi -q -d CLOCK,POWER,PERFORMANCE
python3 -c "import ctypes; c=ctypes.CDLL('libcuda.so.1'); print('cuInit:', c.cuInit(0))"
```

### Step 4: Clock Speed Tuning (`>= 2370 MHz` Laptop Boost / `>= 2460 MHz` & `>= 8500 MHz` Desktop AD107)
**Important code note:**
- In `/var/home/slettela/nvdriver/src/nvidia/kernel/ga10x.rs` (`apply_boot_clock_offsets_locked`, lines 398–408), `gpc_clk_offset_mhz` / `mem_clk_offset_mhz` module params currently return early when `self.gmc()` is true (`ga10x_gsp_rm=620.85.02`).
- However, `pass_through_gmc` in `/var/home/slettela/nvdriver/src/nvidia/kernel/gsp_route.rs` (`line 784`) forwards GSS-legacy controls `0x2080_9029`, `0x2080_9030`, `0x2080_d031` directly to GSP-RM when `CAP_SYS_ADMIN` is present, so **NVML offsets work at runtime as root**:
  ```sh
  sudo python3 -c "
  import ctypes
  n = ctypes.CDLL('libnvidia-ml.so.1'); n.nvmlInit_v2()
  d = ctypes.c_void_p(); n.nvmlDeviceGetHandleByIndex_v2(0, ctypes.byref(d))
  print('set gpc +180:', n.nvmlDeviceSetGpcClkVfOffset(d, 180))
  print('set mem +1000:', n.nvmlDeviceSetMemClkVfOffset(d, 1000))
  n.nvmlShutdown()
  "
  ```
  *(Or patch `apply_boot_clock_offsets_locked` in `src/nvidia/kernel/ga10x.rs` for `self.gmc()`, rebuild, re-sign, and pass `gpc_clk_offset_mhz=180 mem_clk_offset_mhz=1000`.)*

### Step 5: Re-Benchmark `llama.cpp` Against Saved `nv620-bench-*.jsonl`
```sh
VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/nvidia_icd.x86_64.json \
LD_LIBRARY_PATH=/home/slettela/xval/out/vnkmv \
/home/slettela/xval/out/vnkmv/llama-bench \
  -m /home/slettela/llm-dl/models/Meta-Llama-3.1-8B-Instruct-Q4_K_M.gguf \
  -ngl 99 -fa 0,1 -p 512 -n 128 -r 3
```
Compare against `target/nv620-bench-vnkmv.jsonl` (`2300.04 ± 1.57` `pp512`, `50.24 ± 0.01` `tg128`), and monitor P0 clocks/power (`nvidia-smi -q -d CLOCK,POWER`).

### Rollback to Stock Driver
```sh
# Unload nvidia_rs modules first if loaded, then restore stock nvidia:
sudo /var/home/slettela/xval/gpu-to-nvidia.sh
```
