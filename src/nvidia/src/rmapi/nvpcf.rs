//! NVPCF (`NV0000_CTRL_CMD_SYSTEM_NVPCF_GET_POWER_MODE_INFO`, `0x0000_013b`) handler
//! matching `cliresCtrlCmdSystemNVPCFGetPowerModeInfo_IMPL` in 620.85.02 (`nvidia.ko`).

use crate::le;
use crate::rmapi::memory::OsMemory;
use crate::rmapi::status;
use nv_rs_abi::NvStatus;

pub const CMD_SYSTEM_NVPCF_GET_POWER_MODE_INFO: u32 = 0x0000_013b;
pub const PARAMS_580: usize = 876;
pub const PARAMS_620: usize = 896;

const ACPI_METHOD_2X: u32 = 0x09;
const ACPI_METHOD_1X: u32 = 0x0b;
const ACPI_METHOD_3X: u32 = 0x0c;
const NVPCF_3X_MAX_BUF: usize = 4096;

const OFF_GPU_ID: usize = 0x04;
const OFF_SUB1_LO: usize = 0x08;
const OFF_SUB1_HI: usize = 0x0c;
const OFF_ACPI_METHOD: usize = 0x10;
const OFF_SUB_FUNC: usize = 0x14;
const OFF_MODE: usize = 0x46;
const OFF_THRESH_U16: usize = 0x48;
const OFF_TBL_FLAGS_U32: usize = 0x4a;
const OFF_TBL_BYTES: usize = 0x4c;
const OFF_TBL_VAL16: usize = 0x4e;
const OFF_TBL_VALID: usize = 0x50;
const OFF_TBL_DATA_U32: usize = 0x52;
const OFF_TBL_BIT0: usize = 0x56;
const OFF_B57: usize = 0x57;
const OFF_B58: usize = 0x58;
const OFF_SUB5_COUNT: usize = 0x5c;
const OFF_SUB5_SLOTS: usize = 0x60;
const OFF_SUB5_FLAG_GT1F: usize = 0x360;
const OFF_SUB5_VER: usize = 0x361;
const OFF_SUB5_ONE: usize = 0x364;
const OFF_SUB6_ARG: usize = 0x368;
const OFF_FLAG_36C: usize = 0x36c;
const OFF_3X_PTR: usize = 0x370;
const OFF_3X_LEN: usize = 0x378;

/// `Node::nested_plan` slice descriptor for `0x0000_013b` (`acpi_method == 0x0c`, `sub_func != 0`).
pub fn nested_plan(params: &[u8]) -> Option<(u64, u64, usize)> {
    if params.len() < PARAMS_620 {
        return None;
    }
    if le::u32(params, OFF_ACPI_METHOD) != ACPI_METHOD_3X {
        return None;
    }
    let sub_func = le::u32(params, OFF_SUB_FUNC);
    if sub_func == 0 {
        return None;
    }
    let ptr = le::u64(params, OFF_3X_PTR);
    let len = usize::from(le::u16(params, OFF_3X_LEN));
    if ptr == 0 || len == 0 || len > NVPCF_3X_MAX_BUF {
        return None;
    }
    if sub_func == 4 || sub_func == 5 {
        Some((ptr, 0, len))
    } else if sub_func <= 3 {
        Some((0, ptr, len))
    } else {
        Some((0, 0, len))
    }
}

/// Returns the `gpuId` field of a `0x0000_013b` parameter block.
pub fn gpu_id(params: &[u8]) -> Option<u32> {
    (params.len() >= OFF_GPU_ID + 4).then(|| le::u32(params, OFF_GPU_ID))
}

const DSM_SLOT_COUNT: usize = 3;
const DSM_STATE_UNINIT: u8 = 0;
const DSM_STATE_ERR_UNSUPPORTED: u8 = 1;
const DSM_STATE_ALL_NOT_SUPPORTED: u8 = 2;
const DSM_STATE_ALL_SUPPORTED: u8 = 3;
const DSM_ERR_BASE: u32 = 0x8000_0001;

#[derive(Clone, Copy)]
struct DsmSlot {
    state: u8,
    mask_len: u8,
    mask: [u8; 8],
}

impl DsmSlot {
    const fn new() -> Self {
        Self {
            state: DSM_STATE_UNINIT,
            mask_len: 0,
            mask: [0u8; 8],
        }
    }
}

/// Per-GPU ACPI `_DSM` supported-function cache matching `acpiDsmInit` / `checkDsmCall` /
/// `cacheDsmSupportedFunction` / `testIfDsmSubFunctionEnabled` in 620.85.02.
#[derive(Clone, Copy)]
pub struct DsmCache {
    slots: [DsmSlot; DSM_SLOT_COUNT],
}

impl Default for DsmCache {
    fn default() -> Self {
        Self::new()
    }
}

impl DsmCache {
    pub const fn new() -> Self {
        Self {
            slots: [DsmSlot::new(); DSM_SLOT_COUNT],
        }
    }

    fn slot_index(acpi_method: u32) -> Option<usize> {
        match acpi_method {
            ACPI_METHOD_2X => Some(0),
            ACPI_METHOD_1X => Some(1),
            ACPI_METHOD_3X => Some(2),
            _ => None,
        }
    }

    #[inline(never)]
    fn ensure_probed(&mut self, os: &mut dyn OsMemory, acpi_method: u32) -> Option<usize> {
        let idx = Self::slot_index(acpi_method)?;
        if self.slots[idx].state == DSM_STATE_UNINIT {
            let mut probe = [0u8; 8];
            let (st, out_len) = os.acpi_call_nvpcf_dsm(acpi_method, 0, 8, &mut probe);
            let slot = &mut self.slots[idx];
            slot.state = DSM_STATE_ERR_UNSUPPORTED;
            slot.mask_len = 0;
            le::idx::zero(&mut slot.mask);
            if st == status::OK && out_len > 0 {
                let dsm_err = out_len == 4 && le::u32(&probe, 0).wrapping_sub(DSM_ERR_BASE) <= 2;
                if !dsm_err {
                    let n = usize::from(out_len).min(slot.mask.len());
                    le::idx::copy(&mut slot.mask[..n], &probe[..n]);
                    slot.mask_len = n as u8;
                    slot.state = if (slot.mask[0] & 1) != 0 {
                        DSM_STATE_ALL_SUPPORTED
                    } else {
                        DSM_STATE_ALL_NOT_SUPPORTED
                    };
                }
            }
        }
        Some(idx)
    }

    #[inline(never)]
    fn call_dsm(
        &mut self,
        os: &mut dyn OsMemory,
        acpi_method: u32,
        subfunc: u32,
        cap: usize,
        io_buf: &mut [u8],
    ) -> (NvStatus, u16) {
        let Some(idx) = self.ensure_probed(os, acpi_method) else {
            return (status::NOT_SUPPORTED, 0);
        };
        let slot = &self.slots[idx];
        if subfunc == 0 {
            let n = usize::from(slot.mask_len).min(cap).min(io_buf.len());
            le::idx::copy(&mut io_buf[..n], &slot.mask[..n]);
            return (status::OK, u16::from(slot.mask_len));
        }
        if slot.state != DSM_STATE_ALL_SUPPORTED && slot.state != DSM_STATE_ALL_NOT_SUPPORTED {
            return (status::NOT_SUPPORTED, 0);
        }
        let byte_idx = (subfunc >> 3) as usize;
        if byte_idx >= usize::from(slot.mask_len)
            || (slot.mask[byte_idx] & (1u8 << (subfunc & 7))) == 0
        {
            return (status::NOT_SUPPORTED, 0);
        }
        os.acpi_call_nvpcf_dsm(acpi_method, subfunc, cap, io_buf)
    }
}

/// Handles `NV0000_CTRL_CMD_SYSTEM_NVPCF_GET_POWER_MODE_INFO` (`0x0000_013b`).
///
/// Matches `cliresCtrlCmdSystemNVPCFGetPowerModeInfo_IMPL` (`0x3d8df0`) in 620.85.02.
#[inline(never)]
pub fn get_power_mode_info(
    os: &mut dyn OsMemory,
    gpu_known: bool,
    params: &mut [u8],
    nested: &mut [u8],
    scratch: &mut [u8; 256],
    dsm_cache: &mut DsmCache,
) -> NvStatus {
    if params.len() < PARAMS_580 || !gpu_known {
        return status::INVALID_REQUEST;
    }
    let acpi_method = le::u32(params, OFF_ACPI_METHOD);
    let sub_func = le::u32(params, OFF_SUB_FUNC);
    if acpi_method == ACPI_METHOD_3X {
        return handle_nvpcf_3x(os, sub_func, params, nested, dsm_cache);
    }
    match sub_func {
        0 => handle_supported(os, ACPI_METHOD_1X, params, dsm_cache),
        1 => handle_sub1(os, params, dsm_cache),
        2 => handle_supported(os, ACPI_METHOD_2X, params, dsm_cache),
        3 => handle_sub3(os, params, &mut scratch[..245], dsm_cache),
        4 => handle_sub4(os, params, &mut scratch[..255], dsm_cache),
        5 => handle_sub5(os, params, &mut scratch[..140], dsm_cache),
        6 => handle_sub6(os, params, dsm_cache),
        7 => handle_sub7(os, params, &mut scratch[..255], dsm_cache),
        _ => status::NOT_SUPPORTED,
    }
}

fn verify_and_strip_checksum(buf: &[u8], out_len: u16) -> Option<usize> {
    let len = usize::from(out_len);
    if !(2..=255).contains(&len) || len > buf.len() {
        return None;
    }
    let sum = buf[..len].iter().fold(0u8, |acc, &b| acc.wrapping_add(b));
    if sum != 0 {
        return None;
    }
    Some(len - 1)
}

fn write_table_entry(params: &mut [u8], flags_u32: u32, val0: u32, data_u32: u32, bit0: u8) {
    le::set::u32(params, OFF_TBL_FLAGS_U32, flags_u32);
    params[OFF_TBL_BYTES] = val0 as u8;
    params[OFF_TBL_BYTES + 1] = (val0 >> 8) as u8;
    le::set::u16(params, OFF_TBL_VAL16, (val0 >> 16) as u16);
    params[OFF_TBL_VALID] = 1;
    le::set::u32(params, OFF_TBL_DATA_U32, data_u32);
    params[OFF_TBL_BIT0] = bit0;
}

fn clear_table_entry(params: &mut [u8]) {
    le::set::u32(params, OFF_TBL_FLAGS_U32, 1);
    params[OFF_TBL_VALID] = 0;
    le::set::u32(params, OFF_TBL_DATA_U32, 0);
    params[OFF_TBL_BIT0] = 0;
}

#[inline(never)]
fn handle_nvpcf_3x(
    os: &mut dyn OsMemory,
    sub_func: u32,
    params: &mut [u8],
    nested: &mut [u8],
    dsm_cache: &mut DsmCache,
) -> NvStatus {
    if sub_func == 0 {
        let mut out = [0u8; 4];
        let (st, out_len) = dsm_cache.call_dsm(os, ACPI_METHOD_3X, 0, 4, &mut out);
        le::set::u32(params, 0, le::u32(&out, 0));
        return if st == status::OK && out_len != 0 {
            status::OK
        } else {
            status::NOT_SUPPORTED
        };
    }
    if params.len() < PARAMS_620 {
        return status::INVALID_ARGUMENT;
    }
    let ptr = le::u64(params, OFF_3X_PTR);
    let buf_len = usize::from(le::u16(params, OFF_3X_LEN));
    if ptr == 0 || buf_len == 0 || buf_len > NVPCF_3X_MAX_BUF || nested.len() < buf_len {
        return status::INVALID_ARGUMENT;
    }
    let dsm_cap = if sub_func == 4 || sub_func == 5 {
        buf_len
    } else {
        buf_len >> 2
    };
    let (st, out_len) = dsm_cache.call_dsm(
        os,
        ACPI_METHOD_3X,
        sub_func,
        dsm_cap,
        &mut nested[..dsm_cap],
    );
    if st != status::OK {
        return status::NOT_SUPPORTED;
    }
    if usize::from(out_len) > buf_len {
        return status::BUFFER_TOO_SMALL;
    }
    le::set::u16(params, OFF_3X_LEN, out_len);
    status::OK
}

#[inline(never)]
fn handle_supported(
    os: &mut dyn OsMemory,
    acpi_method: u32,
    params: &mut [u8],
    dsm_cache: &mut DsmCache,
) -> NvStatus {
    let mut buf = [0u8; 4];
    le::idx::copy(&mut buf, &params[..4]);
    let (st, out_len) = dsm_cache.call_dsm(os, acpi_method, 0, 4, &mut buf);
    le::idx::copy(&mut params[..4], &buf);
    if st == status::OK && (params[0] & 1) != 0 && out_len == 4 {
        status::OK
    } else {
        status::NOT_SUPPORTED
    }
}

#[inline(never)]
fn handle_sub1(os: &mut dyn OsMemory, params: &mut [u8], dsm_cache: &mut DsmCache) -> NvStatus {
    let mut buf = [0u8; 12];
    le::set::u64(&mut buf, 0, 0x0000_0004_0002_0410);
    let (st, _) = dsm_cache.call_dsm(os, ACPI_METHOD_1X, 2, 12, &mut buf);
    if st != status::OK {
        return status::NOT_SUPPORTED;
    }
    le::set::u32(params, OFF_SUB1_LO, u32::from(le::u16(&buf, 8)));
    le::set::u32(params, OFF_SUB1_HI, u32::from(le::u16(&buf, 10)));
    status::OK
}

#[inline(never)]
fn handle_sub6(os: &mut dyn OsMemory, params: &mut [u8], dsm_cache: &mut DsmCache) -> NvStatus {
    let mut buf = [0u8; 7];
    buf[0] = 0x10;
    buf[1] = 0x03;
    buf[2] = 0x04;
    le::set::u32(&mut buf, 3, le::u32(params, OFF_SUB6_ARG));
    let (st, _) = dsm_cache.call_dsm(os, ACPI_METHOD_2X, 9, 7, &mut buf);
    if st == status::OK {
        status::OK
    } else {
        status::NOT_SUPPORTED
    }
}

#[inline(never)]
fn handle_sub3(
    os: &mut dyn OsMemory,
    params: &mut [u8],
    buf: &mut [u8],
    dsm_cache: &mut DsmCache,
) -> NvStatus {
    le::idx::zero(buf);
    let mode = params[OFF_MODE];
    buf[0] = mode;
    le::set::u32(buf, 1, 0x001c_1005);
    let (st, out_len) = dsm_cache.call_dsm(os, ACPI_METHOD_2X, 2, 245, buf);
    if st != status::OK {
        return status::NOT_SUPPORTED;
    }
    let len = usize::from(out_len);
    if len <= 0x14 || buf[0] != mode || buf[1] != 5 || buf[2] != 0x10 || buf[3] != 0x1c {
        return status::INVALID_DATA;
    }
    let count = usize::from(buf[4]);
    let needed = 0x15 + count * 0x1c;
    if len < needed {
        return status::INVALID_DATA;
    }
    if count == 0 {
        return status::OK;
    }
    let base_mw = (le::u16(buf, 5) as i16 as i32).wrapping_mul(125);
    for i in 0..count {
        let off = 0x15 + i * 0x1c;
        let w0 = le::u32(buf, off);
        let w1 = le::u32(buf, off + 4);
        let w2 = le::u32(buf, off + 8);
        let w3 = le::u32(buf, off + 12);
        let w4 = le::u32(buf, off + 16);
        let w5 = le::u32(buf, off + 20);
        let w6 = le::u32(buf, off + 24);
        le::set::u32(params, 0x18, base_mw as u32);
        le::set::u64(params, 0x30, 0x98_9680);
        params[0x45] = (((w0 >> 9) & 1) ^ 1) as u8;
        params[0x44] = (((w0 >> 8) & 1) ^ 1) as u8;
        le::set::u32(
            params,
            0x1c,
            ((w1 as u16 as i16 as i32).wrapping_mul(125)) as u32,
        );
        le::set::u32(
            params,
            0x20,
            ((w2 as u16 as i16 as i32).wrapping_mul(125)) as u32,
        );
        le::set::u32(
            params,
            0x24,
            ((w3 as u16 as i16 as i32).wrapping_mul(125)) as u32,
        );
        if mode <= 0x21 {
            le::set::u32(params, 0x28, 0);
            le::set::u32(
                params,
                0x2c,
                ((w1 >> 16) as u16 as i16 as i32).wrapping_mul(125) as u32,
            );
        } else if mode != 0x22 {
            le::set::u32(params, 0x38, w4);
            if mode != 0x23 {
                le::set::u64(params, 0x3c, u64::from(w5) | (u64::from(w6) << 32));
            }
        }
    }
    status::OK
}

#[inline(never)]
fn handle_sub4(
    os: &mut dyn OsMemory,
    params: &mut [u8],
    buf: &mut [u8],
    dsm_cache: &mut DsmCache,
) -> NvStatus {
    le::idx::zero(buf);
    let (st, out_len) = dsm_cache.call_dsm(os, ACPI_METHOD_2X, 1, 255, buf);
    if st != status::OK {
        return status::NOT_SUPPORTED;
    }
    let Some(len) = verify_and_strip_checksum(buf, out_len) else {
        return status::INVALID_STATE;
    };
    if len <= 2 {
        return status::NOT_SUPPORTED;
    }
    if buf[0] != 0x20 || buf[1] != 3 || buf[2] != 1 {
        return status::INVALID_STATE;
    }
    params[OFF_B58] = buf[3] >> 4;
    params[OFF_B57] = buf[3] & 0xf;
    if len == 3 {
        return status::NOT_SUPPORTED;
    }
    let sub = &buf[4..len];
    if sub.len() <= 3 {
        return status::INVALID_STATE;
    }
    let h0 = sub[0];
    let h1 = sub[1];
    let h2 = sub[2];
    let h3 = sub[3];
    if (0x22..=0x25).contains(&h0) {
        let count = usize::from(h3);
        if h1 != 4 || h2 != 5 || count == 0 || sub.len() != 4 + count * 5 {
            return status::NOT_SUPPORTED;
        }
        let mut last_e0 = 0u32;
        for i in 0..count {
            let e_off = 4 + i * 5;
            let e0 = u32::from(sub[e_off]);
            last_e0 = e0;
            let e1 = le::u32(sub, e_off + 1);
            match e0 & 0xf {
                1 => write_table_entry(params, 0xe800_0001, 0, 0x1000_0e66, (e1 & 1) as u8),
                2 => clear_table_entry(params),
                _ => {}
            }
        }
        if h0 == 0x25 {
            le::set::u32(params, OFF_FLAG_36C, u32::from((last_e0 & 0x1e) == 2));
        }
        params[OFF_MODE] = h0;
        le::set::u16(params, OFF_THRESH_U16, 100);
        return status::OK;
    }
    if h0 == 4 || sub.len() < 7 {
        return status::NOT_SUPPORTED;
    }
    let count = usize::from(sub[4]);
    if (h0 != 0x20 && h0 != 0x21)
        || h1 != 5
        || h2 != 2
        || h3 != 0xf
        || count == 0
        || sub.len() != 7 + count * 0xf
    {
        return status::NOT_SUPPORTED;
    }
    let thresh = le::u16(sub, 5);
    if thresh == 0 {
        return status::NOT_SUPPORTED;
    }
    le::set::u16(params, OFF_THRESH_U16, thresh);
    for i in 0..count {
        let e_off = 7 + i * 0xf;
        let e0 = u32::from(sub[e_off]);
        let w1 = le::u16(sub, e_off + 1);
        let d2 = le::u32(sub, e_off + 3);
        let d3 = le::u32(sub, e_off + 7);
        let d4 = le::u32(sub, e_off + 11);
        match e0 & 0xf {
            1 => write_table_entry(params, u32::from(w1), d2, d3, (d4 & 1) as u8),
            2 => clear_table_entry(params),
            _ => {}
        }
    }
    params[OFF_MODE] = count as u8;
    status::OK
}

#[inline(never)]
fn handle_sub7(
    os: &mut dyn OsMemory,
    params: &mut [u8],
    buf: &mut [u8],
    dsm_cache: &mut DsmCache,
) -> NvStatus {
    le::idx::zero(buf);
    let (st, out_len) = dsm_cache.call_dsm(os, ACPI_METHOD_1X, 1, 255, buf);
    if st != status::OK {
        return status::NOT_SUPPORTED;
    }
    let Some(len) = verify_and_strip_checksum(buf, out_len) else {
        return status::INVALID_STATE;
    };
    if len <= 3 {
        return status::NOT_SUPPORTED;
    }
    let v0 = buf[0];
    let v1 = buf[1];
    let v2 = buf[2];
    let c1 = usize::from(buf[3]);
    if v0 != 0x10 || v1 != 4 || v2 != 9 {
        return status::NOT_SUPPORTED;
    }
    if c1 == 0 {
        return status::INVALID_STATE;
    }
    let mid_off = 4 + c1 * 9;
    if len < mid_off + 4 {
        return status::INVALID_STATE;
    }
    for i in 0..c1 {
        let typ = buf[4 + i * 9] & 0xf;
        if typ == 2 {
            params[OFF_B58] = 0;
        } else if typ == 1 {
            params[OFF_B57] = 0;
        } else if typ == 3 {
            params[OFF_B57] = 1;
        }
    }
    let s = &buf[mid_off..len];
    if s[0] != 0x10 || s[1] != 4 || s[2] != 5 {
        return status::INVALID_STATE;
    }
    let c2 = usize::from(s[3]);
    let off2 = mid_off + 4 + c2 * 5;
    if len < off2 {
        return status::INVALID_STATE;
    }
    let t = &buf[off2..len];
    if t.len() <= 5 || t[0] != 0x10 || t[1] != 6 || t[2] != 0x23 {
        return status::INVALID_STATE;
    }
    let c3 = usize::from(t[3]);
    let thresh = le::u16(t, 4);
    if c3 == 0 || thresh == 0 || t.len() < 6 + c3 * 0x23 {
        return status::INVALID_STATE;
    }
    le::set::u16(params, OFF_THRESH_U16, thresh);
    for i in 0..c3 {
        let e_off = 6 + i * 0x23;
        let e0 = u32::from(t[e_off]);
        let w1 = le::u16(t, e_off + 1);
        let d2 = le::u32(t, e_off + 3);
        let d6 = le::u32(t, e_off + 27);
        match e0 & 0xf {
            1 => write_table_entry(params, u32::from(w1), d2, d6, 0),
            2 => clear_table_entry(params),
            _ => {}
        }
    }
    params[OFF_MODE] = 0x10;
    status::OK
}

#[inline(never)]
fn handle_sub5(
    os: &mut dyn OsMemory,
    params: &mut [u8],
    buf: &mut [u8],
    dsm_cache: &mut DsmCache,
) -> NvStatus {
    le::idx::zero(buf);
    let (st, _) = dsm_cache.call_dsm(os, ACPI_METHOD_2X, 8, 140, buf);
    if st != status::OK {
        return status::NOT_SUPPORTED;
    }
    let ver = buf[0];
    le::set::u32(params, OFF_SUB5_ONE, 1);
    params[OFF_SUB5_VER] = ver;
    params[OFF_SUB5_FLAG_GT1F] = u8::from(ver > 0x1f);
    if ver == 0x20 {
        if buf[1] != 4 {
            return status::INVALID_STATE;
        }
        if buf[2] != 9 {
            return status::NOT_SUPPORTED;
        }
        let count = usize::from(buf[3]);
        if !(1..=8).contains(&count) {
            return status::NOT_SUPPORTED;
        }
        for i in 0..count {
            let src = 4 + i * 9;
            let dst = OFF_SUB5_SLOTS + i * 24;
            params[dst] = buf[src];
            le::set::u32(params, dst + 4, le::u32(buf, src + 1));
            le::set::u32(params, dst + 8, 0);
            le::set::u32(params, dst + 12, 0);
            le::set::u32(params, dst + 16, u32::MAX);
            le::set::u32(params, dst + 20, le::u32(buf, src + 5));
        }
        le::set::u32(params, OFF_SUB5_COUNT, count as u32);
        return check_descending_thresholds(params, count);
    }
    if ver == 0x10 {
        if buf[1] != 4 {
            return status::INVALID_STATE;
        }
        if buf[2] != 0x11 {
            return status::NOT_SUPPORTED;
        }
        let count = usize::from(buf[3]);
        if !(1..=8).contains(&count) {
            return status::NOT_SUPPORTED;
        }
        for i in 0..count {
            let src = 4 + i * 17;
            let dst = OFF_SUB5_SLOTS + i * 24;
            params[dst] = buf[src];
            le::set::u32(params, dst + 4, le::u32(buf, src + 1));
            le::set::u32(params, dst + 8, le::u32(buf, src + 5));
            le::set::u32(params, dst + 12, le::u32(buf, src + 9));
            le::set::u32(params, dst + 16, le::u32(buf, src + 13));
            le::set::u32(params, dst + 20, 0);
        }
        le::set::u32(params, OFF_SUB5_COUNT, count as u32);
        return check_descending_thresholds(params, count);
    }
    status::OK
}

fn check_descending_thresholds(params: &[u8], count: usize) -> NvStatus {
    if params[OFF_SUB5_SLOTS] != 100 {
        return status::INVALID_STATE;
    }
    let mut prev = 100u8;
    for i in 1..count {
        let cur = params[OFF_SUB5_SLOTS + i * 24];
        if cur >= prev {
            return status::INVALID_STATE;
        }
        prev = cur;
    }
    status::OK
}

#[cfg(test)]
#[path = "nvpcf_tests.rs"]
mod tests;
