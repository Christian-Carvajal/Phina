use std::alloc::{alloc_zeroed, handle_alloc_error, Layout};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::nnue::constants::{
    HL_SIZE, L1_CHUNKS, L2_DUAL_SIZE, L2_SIZE, L3_SIZE, OUT_BUCKETS, PADDED_NET_SIZE,
    TOTAL_FEATURES, UNPADDED_NET_SIZE,
};

static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);

#[cfg(phina_embedded_net)]
static EMBEDDED_NET_BYTES: &[u8] = include_bytes!(env!("PHINA_EMBEDDED_NET_PATH"));

#[repr(C, align(64))]
pub struct NetworkData {
    pub l0w: [[i16; HL_SIZE]; TOTAL_FEATURES],
    pub l0b: [i16; HL_SIZE],
    pub psqt: [[i16; OUT_BUCKETS]; TOTAL_FEATURES],
    pub l1w: [[[[i8; 4]; L2_SIZE]; L1_CHUNKS]; OUT_BUCKETS],
    pub l1b: [[f32; L2_SIZE]; OUT_BUCKETS],
    pub l2w: [[[f32; L3_SIZE]; L2_DUAL_SIZE]; OUT_BUCKETS],
    pub l2b: [[f32; L3_SIZE]; OUT_BUCKETS],
    pub l3w: [[f32; L3_SIZE]; OUT_BUCKETS],
    pub l3b: [f32; OUT_BUCKETS],
}

pub struct Network {
    pub data: Box<NetworkData>,
    pub generation: u64,
    pub source: String,
}

impl Network {
    pub fn has_embedded() -> bool {
        cfg!(phina_embedded_net)
    }

    pub fn load_default() -> Result<Network, String> {
        #[cfg(phina_embedded_net)]
        {
            Self::from_bytes(EMBEDDED_NET_BYTES, "<embedded>")
        }
        #[cfg(not(phina_embedded_net))]
        {
            let candidates = ["networks/phina.nnue", "phina.nnue"];
            for path in candidates {
                if Path::new(path).exists() {
                    return Self::from_file(path);
                }
            }
            Err(
                "No embedded network and no default network found at networks/phina.nnue"
                    .to_string(),
            )
        }
    }

    pub fn from_file<P: AsRef<Path>>(path: P) -> Result<Network, String> {
        let p = path.as_ref();
        let bytes =
            fs::read(p).map_err(|e| format!("Failed to read NNUE file '{}': {e}", p.display()))?;
        Self::from_bytes(&bytes, &p.display().to_string())
    }

    pub fn from_bytes(bytes: &[u8], source: &str) -> Result<Network, String> {
        if bytes.len() != UNPADDED_NET_SIZE && bytes.len() != PADDED_NET_SIZE {
            return Err(format!(
                "Invalid NNUE size for '{}': got {} bytes (expected {} or {})",
                source,
                bytes.len(),
                UNPADDED_NET_SIZE,
                PADDED_NET_SIZE
            ));
        }

        let mut data = alloc_network_data();
        let mut cursor = 0usize;

        // 1. l0w: [12288][1536] i16
        for row in data.l0w.iter_mut() {
            read_i16_slice(bytes, &mut cursor, row);
        }
        // 2. l0b: [1536] i16
        read_i16_slice(bytes, &mut cursor, &mut data.l0b);
        // 3. psqt: [12288][8] i16
        for row in data.psqt.iter_mut() {
            read_i16_slice(bytes, &mut cursor, row);
        }
        // 4. l1w: [8][384][16][4] i8
        for bucket in data.l1w.iter_mut() {
            for chunk in bucket.iter_mut() {
                for j in chunk.iter_mut() {
                    for k in j.iter_mut() {
                        *k = bytes[cursor] as i8;
                        cursor += 1;
                    }
                }
            }
        }
        // 5. l1b: [8][16] f32
        for bucket in data.l1b.iter_mut() {
            read_f32_slice(bytes, &mut cursor, bucket);
        }
        // 6. l2w: [8][32][32] f32
        for bucket in data.l2w.iter_mut() {
            for row in bucket.iter_mut() {
                read_f32_slice(bytes, &mut cursor, row);
            }
        }
        // 7. l2b: [8][32] f32
        for bucket in data.l2b.iter_mut() {
            read_f32_slice(bytes, &mut cursor, bucket);
        }
        // 8. l3w: [8][32] f32
        for bucket in data.l3w.iter_mut() {
            read_f32_slice(bytes, &mut cursor, bucket);
        }
        // 9. l3b: [8] f32
        read_f32_slice(bytes, &mut cursor, &mut data.l3b);

        debug_assert_eq!(cursor, UNPADDED_NET_SIZE);

        let generation = NEXT_GENERATION.fetch_add(1, Ordering::Relaxed);
        Ok(Network {
            data,
            generation,
            source: source.to_string(),
        })
    }
}

fn alloc_network_data() -> Box<NetworkData> {
    let layout = Layout::new::<NetworkData>();
    unsafe {
        let ptr = alloc_zeroed(layout) as *mut NetworkData;
        if ptr.is_null() {
            handle_alloc_error(layout);
        }
        Box::from_raw(ptr)
    }
}

#[inline(always)]
fn read_i16_slice(bytes: &[u8], cursor: &mut usize, dst: &mut [i16]) {
    let mut c = *cursor;
    for v in dst.iter_mut() {
        *v = i16::from_le_bytes([bytes[c], bytes[c + 1]]);
        c += 2;
    }
    *cursor = c;
}

#[inline(always)]
fn read_f32_slice(bytes: &[u8], cursor: &mut usize, dst: &mut [f32]) {
    let mut c = *cursor;
    for v in dst.iter_mut() {
        *v = f32::from_le_bytes([bytes[c], bytes[c + 1], bytes[c + 2], bytes[c + 3]]);
        c += 4;
    }
    *cursor = c;
}
