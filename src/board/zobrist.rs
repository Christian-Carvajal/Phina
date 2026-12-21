const fn splitmix64(mut x: u64) -> (u64, u64) {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (x, z ^ (z >> 31))
}

pub struct ZobristTables {
    pub piece: [[u64; 64]; 12],
    pub castling: [u64; 16],
    pub ep_file: [u64; 8],
    pub side: u64,
}

const fn build_zobrist() -> ZobristTables {
    let mut seed = 0x5048_494E_415F_3031u64; // "PHINA_01"
    let mut piece = [[0u64; 64]; 12];
    let mut p = 0;
    while p < 12 {
        let mut sq = 0;
        while sq < 64 {
            let (next_seed, val) = splitmix64(seed);
            seed = next_seed;
            piece[p][sq] = val;
            sq += 1;
        }
        p += 1;
    }

    let mut castling = [0u64; 16];
    let mut c = 0;
    while c < 16 {
        let (next_seed, val) = splitmix64(seed);
        seed = next_seed;
        castling[c] = val;
        c += 1;
    }

    let mut ep_file = [0u64; 8];
    let mut f = 0;
    while f < 8 {
        let (next_seed, val) = splitmix64(seed);
        seed = next_seed;
        ep_file[f] = val;
        f += 1;
    }

    let (_, side) = splitmix64(seed);

    ZobristTables {
        piece,
        castling,
        ep_file,
        side,
    }
}

pub static ZOBRIST: ZobristTables = build_zobrist();
