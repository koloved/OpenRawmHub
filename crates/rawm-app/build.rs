use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    let build_id = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    println!("cargo:rustc-env=OPENRAWMHUB_BUILD_ID={build_id}");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    if let Ok(out_dir) = std::env::var("OUT_DIR") {
        // SAFETY: `build.rs` is single-threaded here before spawning tool subprocesses.
        unsafe {
            std::env::set_var("TEMP", &out_dir);
            std::env::set_var("TMP", &out_dir);
        }
    }
    let manifest_dir =
        PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let icon = manifest_dir
        .join("..")
        .join("..")
        .join("assets")
        .join("openrawmhub.ico");
    println!("cargo:rerun-if-changed={}", icon.display());

    let mut res = winresource::WindowsResource::new();
    let icon_str = icon.to_string_lossy().replace('\\', "/");
    res.set_icon(&icon_str);
    res.set("FileDescription", "OpenRawmHub");
    res.set("ProductName", "OpenRawmHub");
    res.set("LegalCopyright", "MIT License");
    if res.compile().is_ok() {
        return;
    }

    // Fallback when `rc.exe` cannot run (e.g. restricted sandbox environments):
    // emit a Win32 `.res` containing `RT_ICON` + `RT_GROUP_ICON` directly for MSVC `link.exe`.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
        && let Ok(out_dir) = std::env::var("OUT_DIR")
        && let Err(error) = emit_icon_res(&icon, &Path::new(&out_dir).join("icon_fallback.res"))
    {
        println!("cargo:warning=fallback icon embedding skipped: {error}");
    }
}

fn push_res_record(buf: &mut Vec<u8>, res_type: u16, res_name: u16, mem_flags: u16, data: &[u8]) {
    let data_size = u32::try_from(data.len()).unwrap_or(0);
    buf.extend_from_slice(&data_size.to_le_bytes());
    buf.extend_from_slice(&32u32.to_le_bytes()); // HeaderSize
    buf.extend_from_slice(&0xFFFFu16.to_le_bytes());
    buf.extend_from_slice(&res_type.to_le_bytes());
    buf.extend_from_slice(&0xFFFFu16.to_le_bytes());
    buf.extend_from_slice(&res_name.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
    buf.extend_from_slice(&mem_flags.to_le_bytes());
    buf.extend_from_slice(&0x0409u16.to_le_bytes()); // LanguageId (en-US)
    buf.extend_from_slice(&0u32.to_le_bytes()); // Version
    buf.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
    buf.extend_from_slice(data);
    while !buf.len().is_multiple_of(4) {
        buf.push(0);
    }
}

fn emit_icon_res(ico_path: &Path, out_res: &Path) -> std::io::Result<()> {
    let ico = fs::read(ico_path)?;
    if ico.len() < 6 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "ico header too short",
        ));
    }
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let dir_end = 6 + count * 16;
    if count == 0 || ico.len() < dir_end {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "invalid ico directory",
        ));
    }

    let mut res = Vec::with_capacity(ico.len() + 256);
    // Empty sentinel record required at the start of every Win32 `.res` file.
    push_res_record(&mut res, 0, 0, 0, &[]);

    let mut group = Vec::with_capacity(6 + count * 14);
    group.extend_from_slice(&ico[0..6]);

    for idx in 0..count {
        let entry_off = 6 + idx * 16;
        let bytes_in_res = u32::from_le_bytes([
            ico[entry_off + 8],
            ico[entry_off + 9],
            ico[entry_off + 10],
            ico[entry_off + 11],
        ]) as usize;
        let image_offset = u32::from_le_bytes([
            ico[entry_off + 12],
            ico[entry_off + 13],
            ico[entry_off + 14],
            ico[entry_off + 15],
        ]) as usize;
        let end = image_offset.saturating_add(bytes_in_res);
        if end > ico.len() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "ico slice out of bounds",
            ));
        }

        let icon_id = (idx + 1) as u16;
        // RT_ICON = 3
        push_res_record(&mut res, 3, icon_id, 0x1010, &ico[image_offset..end]);
        group.extend_from_slice(&ico[entry_off..entry_off + 12]);
        group.extend_from_slice(&icon_id.to_le_bytes());
    }

    // RT_GROUP_ICON = 14
    push_res_record(&mut res, 14, 1, 0x1030, &group);

    fs::write(out_res, res)?;
    println!("cargo:rustc-link-arg={}", out_res.display());
    Ok(())
}
