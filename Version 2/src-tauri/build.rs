use std::{env, fs, path::PathBuf};

fn main() {
    let ci_placeholder = env::var_os("CYPERFX_CI_PLACEHOLDER_ICON").is_some()
        && env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");

    if ci_placeholder {
        let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR is set by Cargo"));
        let icon_path = out_dir.join("cyperfx-ci-placeholder.ico");
        fs::write(&icon_path, minimal_ico()).expect("write CI placeholder icon");

        tauri_build::try_build(
            tauri_build::Attributes::new().windows_attributes(
                tauri_build::WindowsAttributes::new().window_icon_path(icon_path),
            ),
        )
        .expect("tauri-build with CI-only placeholder icon");
    } else {
        // Real desktop builds must provide the final CyperfX icon at icons/icon.ico.
        tauri_build::build();
    }
}

fn minimal_ico() -> Vec<u8> {
    let mut bytes = Vec::with_capacity(70);
    // ICONDIR
    bytes.extend_from_slice(&0u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    // One 1x1, 32-bit ICONDIRENTRY; image data starts after the 22-byte header.
    bytes.extend_from_slice(&[1, 1, 0, 0]);
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&32u16.to_le_bytes());
    bytes.extend_from_slice(&48u32.to_le_bytes());
    bytes.extend_from_slice(&22u32.to_le_bytes());
    // BITMAPINFOHEADER (height includes XOR + AND masks).
    bytes.extend_from_slice(&40u32.to_le_bytes());
    bytes.extend_from_slice(&1i32.to_le_bytes());
    bytes.extend_from_slice(&2i32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&32u16.to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(&4u32.to_le_bytes());
    bytes.extend_from_slice(&0i32.to_le_bytes());
    bytes.extend_from_slice(&0i32.to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    // Opaque teal pixel (BGRA) and transparent AND mask.
    bytes.extend_from_slice(&[0x99, 0xa6, 0x00, 0xff]);
    bytes.extend_from_slice(&[0, 0, 0, 0]);
    bytes
}
