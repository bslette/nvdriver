extern crate std;

use super::*;
use crate::rmapi::memory::{MappingContext, OsMemory, OsToken};
use std::vec;
use std::vec::Vec;

struct MockNvpcfOs {
    calls: Vec<(u32, u32, Vec<u8>)>,
    probe_reply: [u8; 4],
    reply_status: NvStatus,
    reply_data: Vec<u8>,
    reply_len_override: Option<u16>,
}

impl MockNvpcfOs {
    fn new(status: NvStatus, data: Vec<u8>) -> Self {
        Self {
            calls: Vec::new(),
            probe_reply: 0xffff_ffffu32.to_le_bytes(),
            reply_status: status,
            reply_data: data,
            reply_len_override: None,
        }
    }
}

impl OsMemory for MockNvpcfOs {
    fn alloc_pages(
        &mut self,
        _: u32,
        _: u64,
        _: u64,
        _: bool,
        _: u32,
        _: i32,
    ) -> Result<OsToken, NvStatus> {
        Err(status::NOT_SUPPORTED)
    }
    fn free_pages(&mut self, _: u32, _: OsToken, _: u64, _: bool, _: u32) {}
    fn kernel_map(&mut self, _: u32, _: OsToken, _: u64) -> Result<(), NvStatus> {
        Err(status::NOT_SUPPORTED)
    }
    fn kernel_unmap(&mut self, _: u32, _: OsToken) {}
    fn user_map(&mut self, _: OsToken, _: u64, _: u32, _: u64, _: u32) -> Result<u64, NvStatus> {
        Err(status::NOT_SUPPORTED)
    }
    fn user_unmap(&mut self, _: OsToken, _: u64) {}
    fn match_offset(&mut self, _: OsToken, _: u64) -> Option<u64> {
        None
    }
    fn add_context(&mut self, _: &MappingContext) -> NvStatus {
        status::NOT_SUPPORTED
    }
    fn lock_user_pages(&mut self, _: u64, _: u64, _: bool) -> Result<OsToken, NvStatus> {
        Err(status::NOT_SUPPORTED)
    }
    fn unlock_user_pages(&mut self, _: OsToken, _: u64, _: bool) {}
    fn lookup_user_io(&mut self, _: u64, _: u64) -> NvStatus {
        status::NOT_SUPPORTED
    }
    fn register_user_pages(
        &mut self,
        _: u32,
        _: OsToken,
        _: u64,
        _: bool,
    ) -> Result<OsToken, NvStatus> {
        Err(status::NOT_SUPPORTED)
    }
    fn unregister_user_pages(&mut self, _: u32, _: OsToken, _: u64) {}
    fn reserve_page_tables(&mut self, _: u32, _: u64, _: u64) -> NvStatus {
        status::NOT_SUPPORTED
    }
    fn flush_gpu_cache(&mut self, _: u32) {}
    fn map_video(&mut self, _: u32, _: u64, _: u64, _: i32) -> Result<u64, NvStatus> {
        Err(status::NOT_SUPPORTED)
    }
    fn unmap_video(&mut self, _: u32, _: u64) {}

    fn acpi_call_nvpcf_dsm(
        &mut self,
        acpi_method: u32,
        subfunc: u32,
        in_len: usize,
        io_buf: &mut [u8],
    ) -> (NvStatus, u16) {
        self.calls.push((
            acpi_method,
            subfunc,
            io_buf[..in_len.min(io_buf.len())].to_vec(),
        ));
        if subfunc == 0 {
            let copy = self.probe_reply.len().min(io_buf.len());
            io_buf[..copy].copy_from_slice(&self.probe_reply[..copy]);
            return (status::OK, copy as u16);
        }
        if self.reply_status != status::OK {
            return (self.reply_status, self.reply_len_override.unwrap_or(0));
        }
        let copy = self.reply_data.len().min(io_buf.len());
        io_buf[..copy].copy_from_slice(&self.reply_data[..copy]);
        let len = self
            .reply_len_override
            .unwrap_or(self.reply_data.len() as u16);
        (status::OK, len)
    }
}

fn with_checksum(mut body: Vec<u8>) -> Vec<u8> {
    let sum = body.iter().fold(0u8, |acc, &b| acc.wrapping_add(b));
    body.push(sum.wrapping_neg());
    body
}

#[test]
fn rejects_unknown_gpu() {
    let mut os = MockNvpcfOs::new(status::OK, Vec::new());
    let mut params = [0u8; PARAMS_620];
    let mut scratch = [0u8; 256];
    let mut dsm_cache = DsmCache::new();
    assert_eq!(
        get_power_mode_info(
            &mut os,
            false,
            &mut params,
            &mut [],
            &mut scratch,
            &mut dsm_cache
        ),
        status::INVALID_REQUEST
    );
}

#[test]
fn dsm_error_words_mark_method_and_subfunctions_unsupported() {
    for err_word in [0x8000_0001u32, 0x8000_0002u32, 0x8000_0003u32] {
        let mut os = MockNvpcfOs::new(status::OK, [1, 2, 3, 4].to_vec());
        os.probe_reply = err_word.to_le_bytes();
        let mut params = [0u8; PARAMS_620];
        let mut scratch = [0u8; 256];
        let mut dsm_cache = DsmCache::new();
        le::set::u32(&mut params, OFF_ACPI_METHOD, 0x0c);
        assert_eq!(
            get_power_mode_info(
                &mut os,
                true,
                &mut params,
                &mut [],
                &mut scratch,
                &mut dsm_cache
            ),
            status::NOT_SUPPORTED
        );
        assert_eq!(os.calls.len(), 1);
        le::set::u32(&mut params, OFF_SUB_FUNC, 1);
        le::set::u64(&mut params, OFF_3X_PTR, 0x7fff_1000);
        le::set::u16(&mut params, OFF_3X_LEN, 1024);
        let mut nested = [0u8; 1024];
        assert_eq!(
            get_power_mode_info(
                &mut os,
                true,
                &mut params,
                &mut nested,
                &mut scratch,
                &mut dsm_cache
            ),
            status::NOT_SUPPORTED
        );
        assert_eq!(os.calls.len(), 1);
    }

    // 2x mask 0x307 supports subfunc 1 (bit 1), rejects unsupported subfunc 7 on 1x mask 0x1
    let mut os = MockNvpcfOs::new(status::OK, Vec::new());
    os.probe_reply = 0x0000_0001u32.to_le_bytes();
    let mut params = [0u8; PARAMS_620];
    let mut scratch = [0u8; 256];
    let mut dsm_cache = DsmCache::new();
    le::set::u32(&mut params, OFF_SUB_FUNC, 7);
    assert_eq!(
        get_power_mode_info(
            &mut os,
            true,
            &mut params,
            &mut [],
            &mut scratch,
            &mut dsm_cache
        ),
        status::NOT_SUPPORTED
    );
    assert_eq!(os.calls.len(), 1);
    assert_eq!(os.calls[0].0, ACPI_METHOD_1X);
    assert_eq!(os.calls[0].1, 0);
}

#[test]
fn nvpcf_3x_subfunc_0_and_nested_roundtrip() {
    let mut os = MockNvpcfOs::new(status::OK, Vec::new());
    os.probe_reply = [0x1f, 0, 0, 0];
    let mut params = [0u8; PARAMS_620];
    let mut scratch = [0u8; 256];
    let mut dsm_cache = DsmCache::new();
    le::set::u32(&mut params, OFF_ACPI_METHOD, 0x0c);
    assert_eq!(
        get_power_mode_info(
            &mut os,
            true,
            &mut params,
            &mut [],
            &mut scratch,
            &mut dsm_cache
        ),
        status::OK
    );
    assert_eq!(le::u32(&params, 0), 0x1f);
    assert_eq!(os.calls[0].0, 0x0c);
    assert_eq!(os.calls[0].1, 0);

    // sub_func 1 (output-only nested buffer): passes len >> 2 = 256 to DSM and updates u16@0x378
    let mut os = MockNvpcfOs::new(status::OK, [0xaa, 0xbb, 0xcc, 0xdd].to_vec());
    let mut params = [0u8; PARAMS_620];
    let mut dsm_cache = DsmCache::new();
    le::set::u32(&mut params, OFF_ACPI_METHOD, 0x0c);
    le::set::u32(&mut params, OFF_SUB_FUNC, 1);
    le::set::u64(&mut params, OFF_3X_PTR, 0x7fff_1000);
    le::set::u16(&mut params, OFF_3X_LEN, 1024);
    assert_eq!(nested_plan(&params), Some((0, 0x7fff_1000, 1024)));
    let mut nested = [0u8; 1024];
    assert_eq!(
        get_power_mode_info(
            &mut os,
            true,
            &mut params,
            &mut nested,
            &mut scratch,
            &mut dsm_cache
        ),
        status::OK
    );
    assert_eq!(os.calls[1].1, 1);
    assert_eq!(os.calls[1].2.len(), 256);
    assert_eq!(le::u16(&params, OFF_3X_LEN), 4);
    assert_eq!(&nested[..4], &[0xaa, 0xbb, 0xcc, 0xdd]);
    assert_eq!(nested_plan(&params), Some((0, 0x7fff_1000, 4)));

    // sub_func 4 (input-only nested buffer): passes full len and sets output = 0 in nested_plan
    let mut os = MockNvpcfOs::new(status::OK, Vec::new());
    let mut params = [0u8; PARAMS_620];
    let mut dsm_cache = DsmCache::new();
    le::set::u32(&mut params, OFF_ACPI_METHOD, 0x0c);
    le::set::u32(&mut params, OFF_SUB_FUNC, 4);
    le::set::u64(&mut params, OFF_3X_PTR, 0x7fff_2000);
    le::set::u16(&mut params, OFF_3X_LEN, 16);
    assert_eq!(nested_plan(&params), Some((0x7fff_2000, 0, 16)));
    let mut nested = [0x55u8; 16];
    assert_eq!(
        get_power_mode_info(
            &mut os,
            true,
            &mut params,
            &mut nested,
            &mut scratch,
            &mut dsm_cache
        ),
        status::OK
    );
    assert_eq!(os.calls[1].1, 4);
    assert_eq!(os.calls[1].2.len(), 16);
    assert!(os.calls[1].2.iter().all(|&b| b == 0x55));
}

#[test]
fn nvpcf_1x_2x_subfunctions_match_620_layouts() {
    let mut scratch = [0u8; 256];
    // sub_func 1
    let mut os = MockNvpcfOs::new(
        status::OK,
        [0, 0, 0, 0, 0, 0, 0, 0, 0x34, 0x12, 0x78, 0x56].to_vec(),
    );
    let mut params = [0u8; PARAMS_620];
    let mut dsm_cache = DsmCache::new();
    le::set::u32(&mut params, OFF_SUB_FUNC, 1);
    assert_eq!(
        get_power_mode_info(
            &mut os,
            true,
            &mut params,
            &mut [],
            &mut scratch,
            &mut dsm_cache
        ),
        status::OK
    );
    assert_eq!(le::u32(&params, OFF_SUB1_LO), 0x1234);
    assert_eq!(le::u32(&params, OFF_SUB1_HI), 0x5678);

    // sub_func 3 (245-byte packet with 1 entry @ mode 0x24)
    let mut r3 = vec![0u8; 0x15 + 0x1c];
    r3[0] = 0x24;
    r3[1] = 5;
    r3[2] = 0x10;
    r3[3] = 0x1c;
    r3[4] = 1;
    r3[5..9].copy_from_slice(&(10i32).to_le_bytes()); // i16 = 10 -> 1250 mW
    let off = 0x15;
    r3[off..off + 4].copy_from_slice(&0x0000_0100u32.to_le_bytes()); // b(0x45)=1, b(0x44)=0
    r3[off + 4..off + 8].copy_from_slice(&20u32.to_le_bytes()); // 2500
    r3[off + 8..off + 12].copy_from_slice(&30u32.to_le_bytes()); // 3750
    r3[off + 12..off + 16].copy_from_slice(&40u32.to_le_bytes()); // 5000
    r3[off + 16..off + 20].copy_from_slice(&0x1122_3344u32.to_le_bytes());
    r3[off + 20..off + 24].copy_from_slice(&0x5566_7788u32.to_le_bytes());
    r3[off + 24..off + 28].copy_from_slice(&0x99aa_bbccu32.to_le_bytes());
    let mut os = MockNvpcfOs::new(status::OK, r3);
    let mut params = [0u8; PARAMS_620];
    let mut dsm_cache = DsmCache::new();
    le::set::u32(&mut params, OFF_SUB_FUNC, 3);
    params[OFF_MODE] = 0x24;
    assert_eq!(
        get_power_mode_info(
            &mut os,
            true,
            &mut params,
            &mut [],
            &mut scratch,
            &mut dsm_cache
        ),
        status::OK
    );
    assert_eq!(le::u32(&params, 0x18), 1250);
    assert_eq!(le::u32(&params, 0x1c), 2500);
    assert_eq!(le::u32(&params, 0x20), 3750);
    assert_eq!(le::u32(&params, 0x24), 5000);
    assert_eq!(le::u64(&params, 0x30), 0x98_9680);
    assert_eq!(le::u32(&params, 0x38), 0x1122_3344);
    assert_eq!(le::u64(&params, 0x3c), 0x99aa_bbcc_5566_7788);
    assert_eq!(params[0x44], 0);
    assert_eq!(params[0x45], 1);

    // sub_func 4 (0x25 table + bad checksum)
    let mut bad = vec![0x20, 3, 1, 0x21, 0x25, 4, 5, 1, 0x01, 1, 0, 0, 0, 0x00];
    let mut os_bad = MockNvpcfOs::new(status::OK, bad.clone());
    let mut params = [0u8; PARAMS_620];
    let mut dsm_cache = DsmCache::new();
    le::set::u32(&mut params, OFF_SUB_FUNC, 4);
    assert_eq!(
        get_power_mode_info(
            &mut os_bad,
            true,
            &mut params,
            &mut [],
            &mut scratch,
            &mut dsm_cache
        ),
        status::INVALID_STATE
    );
    bad.pop();
    let good = with_checksum(bad);
    let mut os_good = MockNvpcfOs::new(status::OK, good);
    assert_eq!(
        get_power_mode_info(
            &mut os_good,
            true,
            &mut params,
            &mut [],
            &mut scratch,
            &mut dsm_cache
        ),
        status::OK
    );
    assert_eq!(params[OFF_B58], 2);
    assert_eq!(params[OFF_B57], 1);
    assert_eq!(params[OFF_MODE], 0x25);
    assert_eq!(le::u16(&params, OFF_THRESH_U16), 100);
    assert_eq!(le::u32(&params, OFF_FLAG_36C), 0);
    assert_eq!(params[OFF_TBL_VALID], 1);
    assert_eq!(params[OFF_TBL_BIT0], 1);

    // sub_func 5 (ver 0x20, 2 descending slots starting at 100)
    let mut r5 = vec![0x20, 4, 9, 2];
    r5.push(100);
    r5.extend_from_slice(&0x1111_2222u32.to_le_bytes());
    r5.extend_from_slice(&0x3333_4444u32.to_le_bytes());
    r5.push(50);
    r5.extend_from_slice(&0x5555_6666u32.to_le_bytes());
    r5.extend_from_slice(&0x7777_8888u32.to_le_bytes());
    let mut os5 = MockNvpcfOs::new(status::OK, r5);
    let mut params = [0u8; PARAMS_620];
    let mut dsm_cache = DsmCache::new();
    le::set::u32(&mut params, OFF_SUB_FUNC, 5);
    assert_eq!(
        get_power_mode_info(
            &mut os5,
            true,
            &mut params,
            &mut [],
            &mut scratch,
            &mut dsm_cache
        ),
        status::OK
    );
    assert_eq!(le::u32(&params, OFF_SUB5_COUNT), 2);
    assert_eq!(params[OFF_SUB5_SLOTS], 100);
    assert_eq!(params[OFF_SUB5_SLOTS + 24], 50);
    assert_eq!(le::u32(&params, OFF_SUB5_SLOTS + 4), 0x1111_2222);
    assert_eq!(le::u32(&params, OFF_SUB5_SLOTS + 16), u32::MAX);
    assert_eq!(le::u32(&params, OFF_SUB5_SLOTS + 20), 0x3333_4444);
    assert_eq!(params[OFF_SUB5_VER], 0x20);
    assert_eq!(params[OFF_SUB5_FLAG_GT1F], 1);

    // sub_func 7
    let mut r7 = vec![0x10, 4, 9, 1];
    r7.push(0x03);
    r7.extend_from_slice(&[0u8; 8]);
    r7.extend_from_slice(&[0x10, 4, 5, 1]);
    r7.extend_from_slice(&[0u8; 5]);
    r7.extend_from_slice(&[0x10, 6, 0x23, 1, 80, 0]);
    let mut e7 = vec![0u8; 0x23];
    e7[0] = 0x01;
    e7[1..3].copy_from_slice(&0x1234u16.to_le_bytes());
    e7[3..7].copy_from_slice(&0x00ab_cdefu32.to_le_bytes());
    e7[27..31].copy_from_slice(&0xdead_beefu32.to_le_bytes());
    r7.extend_from_slice(&e7);
    let mut os7 = MockNvpcfOs::new(status::OK, with_checksum(r7));
    let mut params = [0u8; PARAMS_620];
    let mut dsm_cache = DsmCache::new();
    le::set::u32(&mut params, OFF_SUB_FUNC, 7);
    assert_eq!(
        get_power_mode_info(
            &mut os7,
            true,
            &mut params,
            &mut [],
            &mut scratch,
            &mut dsm_cache
        ),
        status::OK
    );
    assert_eq!(params[OFF_B57], 1);
    assert_eq!(params[OFF_MODE], 0x10);
    assert_eq!(le::u16(&params, OFF_THRESH_U16), 80);
    assert_eq!(le::u32(&params, OFF_TBL_DATA_U32), 0xdead_beef);
}
