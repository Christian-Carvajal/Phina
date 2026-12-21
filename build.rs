use std::env;
use std::fs;
use std::path::PathBuf;

const UNPADDED_BYTES: u64 = 38_180_384;
const PADDED_BYTES: u64 = 38_180_416;

fn main() {
    println!("cargo:rustc-check-cfg=cfg(phina_embedded_net)");
    println!("cargo:rerun-if-env-changed=PHINA_EVALFILE");
    println!("cargo:rerun-if-env-changed=PHINA_NO_EMBED");
    println!("cargo:rerun-if-changed=networks/phina.nnue");

    if env::var("PHINA_NO_EMBED").ok().as_deref() == Some("1") {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let candidate = match env::var("PHINA_EVALFILE") {
        Ok(p) if !p.trim().is_empty() => {
            let pb = PathBuf::from(p);
            if pb.is_absolute() {
                pb
            } else {
                manifest_dir.join(pb)
            }
        }
        _ => manifest_dir.join("networks").join("phina.nnue"),
    };

    if candidate.exists() {
        let meta = fs::metadata(&candidate).expect("failed to stat NNUE network file");
        let len = meta.len();
        if len != UNPADDED_BYTES && len != PADDED_BYTES {
            panic!(
                "Invalid NNUE file size for {}: got {} bytes (expected {} or {})",
                candidate.display(),
                len,
                UNPADDED_BYTES,
                PADDED_BYTES
            );
        }
        let abs = fs::canonicalize(&candidate).unwrap_or(candidate);
        println!("cargo:rustc-cfg=phina_embedded_net");
        println!("cargo:rustc-env=PHINA_EMBEDDED_NET_PATH={}", abs.display());
    }
}
