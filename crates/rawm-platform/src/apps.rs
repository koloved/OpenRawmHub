//! OS-native application discovery and executable file chooser.
//!
//! Used by the Profiles view to provide the "Locate applications" and
//! "Add .exe file" workflows without manual path typing.

use std::path::Path;

/// A discovered application that can be bound to an auto-profile rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredApp {
    /// Human-readable display name.
    pub name: String,
    /// Normalized executable stem (or bundle/app name).
    pub process: String,
    /// Full path on disk.
    pub path: String,
    /// Discovery source (`Running`, `Installed`, `Steam`, etc.).
    pub source: &'static str,
}

/// Discovers running and installed user applications on the current OS.
#[must_use]
pub fn discover_installed_apps() -> Vec<DiscoveredApp> {
    platform::discover_installed_apps()
}

/// Opens a native OS file picker for choosing an application executable.
///
/// Returns `(display_name, normalized_process, full_path)`.
#[must_use]
pub fn browse_executable(title: &str) -> Option<(String, String, String)> {
    platform::browse_executable(title)
}

/// Normalizes a path or filename into a lowercase executable stem.
#[must_use]
pub fn normalize_process_name(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"');
    let file = Path::new(trimmed)
        .file_name()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    file.strip_suffix(".exe").unwrap_or(&file).to_owned()
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::fs;
    use std::mem;
    use std::path::{Path, PathBuf};
    use std::ptr;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_READ, REG_EXPAND_SZ,
        REG_NONE, REG_SZ, RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };

    use super::{DiscoveredApp, normalize_process_name};

    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;

    #[repr(C)]
    struct ProcessEntry32W {
        dw_size: u32,
        cnt_usage: u32,
        th32_process_id: u32,
        th32_default_heap_id: usize,
        th32_module_id: u32,
        cnt_threads: u32,
        th32_parent_process_id: u32,
        pc_pri_class_base: i32,
        dw_flags: u32,
        sz_exe_file: [u16; 260],
    }

    #[repr(C)]
    struct OpenFileNameW {
        l_struct_size: u32,
        hwnd_owner: HWND,
        h_instance: *mut c_void,
        lpstr_filter: *const u16,
        lpstr_custom_filter: *mut u16,
        n_max_custom_filter: u32,
        n_filter_index: u32,
        lpstr_file: *mut u16,
        n_max_file: u32,
        lpstr_file_title: *mut u16,
        n_max_file_title: u32,
        lpstr_initial_dir: *const u16,
        lpstr_title: *const u16,
        flags: u32,
        n_file_offset: u16,
        n_file_extension: u16,
        lpstr_def_ext: *const u16,
        l_cust_data: isize,
        lpfn_hook: *const c_void,
        lp_template_name: *const u16,
        pv_reserved: *mut c_void,
        dw_reserved: u32,
        flags_ex: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, th32_process_id: u32) -> HANDLE;
        fn Process32FirstW(snapshot: HANDLE, entry: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(snapshot: HANDLE, entry: *mut ProcessEntry32W) -> i32;
    }

    #[link(name = "comdlg32")]
    unsafe extern "system" {
        fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> i32;
    }

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn from_wide(slice: &[u16]) -> String {
        let len = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
        String::from_utf16_lossy(&slice[..len])
    }

    fn is_system_path(path: &str) -> bool {
        let lower = path.to_ascii_lowercase();
        lower.starts_with(r"c:\windows\")
            || lower.contains(r"\windows\system32\")
            || lower.contains(r"\windows\syswow64\")
    }

    fn is_noise_exe(stem: &str) -> bool {
        const NOISE: [&str; 12] = [
            "unins",
            "setup",
            "install",
            "redist",
            "vcredist",
            "dxsetup",
            "crashreport",
            "crashhandler",
            "updater",
            "update",
            "easyanticheat_setup",
            "battleye",
        ];
        NOISE.iter().any(|part| stem.contains(part))
    }

    fn clean_exe_path(raw: &str) -> String {
        raw.trim().trim_matches('"').to_owned()
    }

    fn query_process_path(pid: u32) -> Option<String> {
        if pid == 0 {
            return None;
        }
        // SAFETY: the handle is closed before returning.
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let mut buffer = [0u16; 1024];
            let mut size = buffer.len() as u32;
            let ok = QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &raw mut size);
            CloseHandle(process);
            if ok == 0 || size == 0 {
                return None;
            }
            Some(String::from_utf16_lossy(&buffer[..size as usize]))
        }
    }

    pub(super) fn discover_installed_apps() -> Vec<DiscoveredApp> {
        let mut map: HashMap<String, DiscoveredApp> = HashMap::new();
        let self_stem = std::env::current_exe()
            .ok()
            .and_then(|p| {
                p.file_stem()
                    .map(|s| s.to_string_lossy().to_ascii_lowercase())
            })
            .unwrap_or_default();

        let mut insert = |name: String, path: String, source: &'static str| {
            let cleaned = clean_exe_path(&path);
            if cleaned.is_empty() || is_system_path(&cleaned) {
                return;
            }
            let process = normalize_process_name(&cleaned);
            if process.is_empty() || process == self_stem || is_noise_exe(&process) {
                return;
            }
            let display_name = if name.trim().is_empty() {
                process.clone()
            } else {
                name.trim().to_owned()
            };
            map.entry(process.clone()).or_insert(DiscoveredApp {
                name: display_name,
                process,
                path: cleaned,
                source,
            });
        };

        collect_running(&mut insert);
        collect_app_paths(&mut insert);
        collect_uninstall(&mut insert);
        collect_steam(&mut insert);

        let mut list: Vec<DiscoveredApp> = map.into_values().collect();
        list.sort_by_key(|item| item.name.to_ascii_lowercase());
        list
    }

    fn collect_running(insert: &mut impl FnMut(String, String, &'static str)) {
        // SAFETY: snapshot handle is always closed via `CloseHandle`.
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE || snap.is_null() {
                return;
            }
            let mut entry: ProcessEntry32W = mem::zeroed();
            entry.dw_size = mem::size_of::<ProcessEntry32W>() as u32;
            if Process32FirstW(snap, &raw mut entry) != 0 {
                loop {
                    if let Some(path) = query_process_path(entry.th32_process_id) {
                        let name = Path::new(&path)
                            .file_stem()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        insert(name, path, "Running");
                    }
                    if Process32NextW(snap, &raw mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
        }
    }

    fn collect_app_paths(insert: &mut impl FnMut(String, String, &'static str)) {
        let subkey = wide(r"Software\Microsoft\Windows\CurrentVersion\App Paths");
        for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            let mut handle: HKEY = ptr::null_mut();
            // SAFETY: registry handle is closed before moving on.
            if unsafe { RegOpenKeyExW(root, subkey.as_ptr(), 0, KEY_READ, &raw mut handle) } != 0 {
                continue;
            }
            for child in enum_subkeys(handle) {
                if !child.to_ascii_lowercase().ends_with(".exe") {
                    continue;
                }
                if let Some(path) = read_reg_string(handle, Some(&child), None)
                    && Path::new(&clean_exe_path(&path)).is_file()
                {
                    let name = Path::new(&child)
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or(child);
                    insert(name, path, "Installed");
                }
            }
            // SAFETY: `handle` was opened by `RegOpenKeyExW`.
            unsafe {
                RegCloseKey(handle);
            }
        }
    }

    fn collect_uninstall(insert: &mut impl FnMut(String, String, &'static str)) {
        let paths = [
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
            r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        ];
        for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            for path in paths {
                let wide_path = wide(path);
                let mut handle: HKEY = ptr::null_mut();
                // SAFETY: registry handle is closed below.
                if unsafe { RegOpenKeyExW(root, wide_path.as_ptr(), 0, KEY_READ, &raw mut handle) }
                    != 0
                {
                    continue;
                }
                for sub in enum_subkeys(handle) {
                    let wide_sub = wide(&sub);
                    let mut entry_key: HKEY = ptr::null_mut();
                    // SAFETY: `entry_key` is closed before continuing.
                    if unsafe {
                        RegOpenKeyExW(
                            handle,
                            wide_sub.as_ptr(),
                            0,
                            KEY_QUERY_VALUE,
                            &raw mut entry_key,
                        )
                    } != 0
                    {
                        continue;
                    }
                    let display_name =
                        read_reg_string(entry_key, None, Some("DisplayName")).unwrap_or_default();
                    if !display_name.trim().is_empty() {
                        if let Some(icon) = read_reg_string(entry_key, None, Some("DisplayIcon"))
                            && let Some(exe) = extract_exe_from_icon(&icon)
                            && Path::new(&exe).is_file()
                        {
                            insert(display_name, exe, "Installed");
                        } else if let Some(loc) =
                            read_reg_string(entry_key, None, Some("InstallLocation"))
                            && let Some(exe) = pick_dir_exe(Path::new(loc.trim().trim_matches('"')))
                        {
                            insert(
                                display_name,
                                exe.to_string_lossy().into_owned(),
                                "Installed",
                            );
                        }
                    }
                    // SAFETY: `entry_key` was opened by `RegOpenKeyExW`.
                    unsafe {
                        RegCloseKey(entry_key);
                    }
                }
                // SAFETY: `handle` was opened by `RegOpenKeyExW`.
                unsafe {
                    RegCloseKey(handle);
                }
            }
        }
    }

    fn collect_steam(insert: &mut impl FnMut(String, String, &'static str)) {
        let steam_key = wide(r"Software\Valve\Steam");
        let mut handle: HKEY = ptr::null_mut();
        // SAFETY: registry handle is closed immediately after reading `SteamPath`.
        if unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                steam_key.as_ptr(),
                0,
                KEY_QUERY_VALUE,
                &raw mut handle,
            )
        } != 0
        {
            return;
        }
        let steam_path = read_reg_string(handle, None, Some("SteamPath"));
        // SAFETY: `handle` was opened by `RegOpenKeyExW`.
        unsafe {
            RegCloseKey(handle);
        }
        let Some(steam_root) = steam_path.map(PathBuf::from) else {
            return;
        };
        let mut libs = vec![steam_root.clone()];
        let lib_vdf = steam_root.join("steamapps").join("libraryfolders.vdf");
        if let Ok(content) = fs::read_to_string(lib_vdf) {
            for path in parse_steam_library_paths(&content) {
                let pb = PathBuf::from(path);
                if !libs.contains(&pb) {
                    libs.push(pb);
                }
            }
        }

        for lib in libs {
            let steamapps = lib.join("steamapps");
            let Ok(entries) = fs::read_dir(&steamapps) else {
                continue;
            };
            for entry in entries.flatten() {
                let fname = entry.file_name();
                let name_str = fname.to_string_lossy();
                if !name_str.starts_with("appmanifest_") || !name_str.ends_with(".acf") {
                    continue;
                }
                let Ok(text) = fs::read_to_string(entry.path()) else {
                    continue;
                };
                let Some((name, installdir)) = parse_appmanifest_acf(&text) else {
                    continue;
                };
                let game_dir = steamapps.join("common").join(installdir);
                if let Some(exe) = pick_dir_exe(&game_dir) {
                    insert(name, exe.to_string_lossy().into_owned(), "Steam");
                }
            }
        }
    }

    fn parse_steam_library_paths(vdf: &str) -> Vec<String> {
        let mut result = Vec::new();
        for line in vdf.lines() {
            let mut cursor = line.trim();
            while let Some(idx) = cursor.find("\"path\"") {
                let after = &cursor[idx + 6..];
                if let Some(val) = extract_quoted_value(after) {
                    result.push(val.replace("\\\\", "\\"));
                }
                cursor = after;
            }
        }
        result
    }

    fn parse_appmanifest_acf(acf: &str) -> Option<(String, String)> {
        let mut name = None;
        let mut installdir = None;
        for line in acf.lines() {
            let trimmed = line.trim();
            if name.is_none()
                && let Some(rest) = trimmed.strip_prefix("\"name\"")
            {
                name = extract_quoted_value(rest);
            } else if installdir.is_none()
                && let Some(rest) = trimmed.strip_prefix("\"installdir\"")
            {
                installdir = extract_quoted_value(rest);
            }
            if name.is_some() && installdir.is_some() {
                break;
            }
        }
        Some((name?, installdir?))
    }

    fn extract_quoted_value(after_key: &str) -> Option<String> {
        let first = after_key.find('"')?;
        let rest = &after_key[first + 1..];
        let second = rest.find('"')?;
        Some(rest[..second].to_owned())
    }

    fn pick_dir_exe(dir: &Path) -> Option<PathBuf> {
        let entries = fs::read_dir(dir).ok()?;
        let mut candidates = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file()
                && path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
                && let Some(stem) = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_ascii_lowercase())
                && !is_noise_exe(&stem)
            {
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                candidates.push((size, path));
            }
        }
        candidates.sort_by_key(|item| std::cmp::Reverse(item.0));
        candidates.into_iter().next().map(|(_, p)| p)
    }

    fn extract_exe_from_icon(raw: &str) -> Option<String> {
        let trimmed = raw.trim().trim_matches('"');
        let without_idx = match trimmed.rsplit_once(',') {
            Some((before, after))
                if after.trim().chars().all(|c| c.is_ascii_digit() || c == '-') =>
            {
                before
            }
            _ => trimmed,
        };
        let cleaned = clean_exe_path(without_idx);
        if cleaned.to_ascii_lowercase().ends_with(".exe") {
            Some(cleaned)
        } else {
            None
        }
    }

    fn enum_subkeys(parent: HKEY) -> Vec<String> {
        let mut result = Vec::new();
        let mut index = 0u32;
        let mut buf = [0u16; 260];
        loop {
            let mut len = buf.len() as u32;
            // SAFETY: `buf` is 260 UTF-16 code units and `len` is initialized to its capacity.
            let rc = unsafe {
                RegEnumKeyExW(
                    parent,
                    index,
                    buf.as_mut_ptr(),
                    &raw mut len,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                )
            };
            if rc != 0 {
                break;
            }
            result.push(String::from_utf16_lossy(&buf[..len as usize]));
            index += 1;
        }
        result
    }

    fn read_reg_string(
        root: HKEY,
        subkey: Option<&str>,
        value_name: Option<&str>,
    ) -> Option<String> {
        let mut opened: HKEY = ptr::null_mut();
        let target_key = if let Some(sub) = subkey {
            let wide_sub = wide(sub);
            // SAFETY: `opened` is closed before returning.
            if unsafe {
                RegOpenKeyExW(root, wide_sub.as_ptr(), 0, KEY_QUERY_VALUE, &raw mut opened)
            } != 0
            {
                return None;
            }
            opened
        } else {
            root
        };
        let wide_val = value_name.map(wide);
        let val_ptr = wide_val.as_ref().map_or(ptr::null(), |v| v.as_ptr());
        let mut kind = REG_NONE;
        let mut size = 0u32;
        // SAFETY: querying buffer size first with a null data pointer.
        let rc = unsafe {
            RegQueryValueExW(
                target_key,
                val_ptr,
                ptr::null_mut(),
                &raw mut kind,
                ptr::null_mut(),
                &raw mut size,
            )
        };
        let out =
            if rc == 0 && (kind == REG_SZ || kind == REG_EXPAND_SZ) && (2..=4096).contains(&size) {
                let mut buf = vec![0u16; (size as usize).div_ceil(2)];
                // SAFETY: `buf` holds at least `size` bytes.
                if unsafe {
                    RegQueryValueExW(
                        target_key,
                        val_ptr,
                        ptr::null_mut(),
                        &raw mut kind,
                        buf.as_mut_ptr().cast(),
                        &raw mut size,
                    )
                } == 0
                {
                    Some(from_wide(&buf))
                } else {
                    None
                }
            } else {
                None
            };
        if !opened.is_null() {
            // SAFETY: `opened` was opened above.
            unsafe {
                RegCloseKey(opened);
            }
        }
        out
    }

    pub(super) fn browse_executable(title: &str) -> Option<(String, String, String)> {
        const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
        const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
        const OFN_NOCHANGEDIR: u32 = 0x0000_0008;

        let mut file_buf = vec![0u16; 1024];
        let filter: Vec<u16> = "Executables (*.exe)\0*.exe\0All files (*.*)\0*.*\0\0"
            .encode_utf16()
            .collect();
        let title_w = wide(title);
        // SAFETY: `ofn` fields point to stack/heap buffers that outlive `GetOpenFileNameW`.
        let mut ofn: OpenFileNameW = unsafe { mem::zeroed() };
        ofn.l_struct_size = mem::size_of::<OpenFileNameW>() as u32;
        ofn.lpstr_filter = filter.as_ptr();
        ofn.n_filter_index = 1;
        ofn.lpstr_file = file_buf.as_mut_ptr();
        ofn.n_max_file = file_buf.len() as u32;
        ofn.lpstr_title = title_w.as_ptr();
        ofn.flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;

        if unsafe { GetOpenFileNameW(&raw mut ofn) } == 0 {
            return None;
        }
        let path = from_wide(&file_buf);
        if path.is_empty() {
            return None;
        }
        let stem = normalize_process_name(&path);
        if stem.is_empty() {
            return None;
        }
        let name = Path::new(&path)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| stem.clone());
        Some((name, stem, path))
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::collections::HashMap;
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::{DiscoveredApp, normalize_process_name};

    pub(super) fn discover_installed_apps() -> Vec<DiscoveredApp> {
        let mut map: HashMap<String, DiscoveredApp> = HashMap::new();
        if let Ok(entries) = fs::read_dir("/proc") {
            for entry in entries.flatten() {
                let name = entry.file_name();
                if !name.to_string_lossy().chars().all(|c| c.is_ascii_digit()) {
                    continue;
                }
                let Ok(comm) = fs::read_to_string(entry.path().join("comm")) else {
                    continue;
                };
                let stem = comm.trim().to_owned();
                if stem.is_empty() {
                    continue;
                }
                let exe_path = fs::read_link(entry.path().join("exe"))
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_else(|_| stem.clone());
                map.entry(stem.to_ascii_lowercase())
                    .or_insert(DiscoveredApp {
                        name: stem.clone(),
                        process: stem.to_ascii_lowercase(),
                        path: exe_path,
                        source: "Running",
                    });
            }
        }

        let mut dirs = vec![PathBuf::from("/usr/share/applications")];
        if let Some(home) = dirs::data_local_dir() {
            dirs.push(home.join("applications"));
        }
        for dir in dirs {
            let Ok(entries) = fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                    continue;
                }
                let Ok(text) = fs::read_to_string(&path) else {
                    continue;
                };
                let mut name = None;
                let mut exec = None;
                let mut no_display = false;
                for line in text.lines() {
                    if let Some(v) = line.strip_prefix("Name=") {
                        name.get_or_insert_with(|| v.trim().to_owned());
                    } else if let Some(v) = line.strip_prefix("Exec=") {
                        exec.get_or_insert_with(|| v.trim().to_owned());
                    } else if line.trim() == "NoDisplay=true" {
                        no_display = true;
                    }
                }
                if no_display {
                    continue;
                }
                if let (Some(name), Some(exec)) = (name, exec) {
                    let bin = exec.split_whitespace().next().unwrap_or("");
                    let process = normalize_process_name(bin);
                    if !process.is_empty() {
                        map.entry(process.clone()).or_insert(DiscoveredApp {
                            name,
                            process,
                            path: bin.to_owned(),
                            source: "Installed",
                        });
                    }
                }
            }
        }

        let mut list: Vec<DiscoveredApp> = map.into_values().collect();
        list.sort_by_key(|item| item.name.to_ascii_lowercase());
        list
    }

    pub(super) fn browse_executable(title: &str) -> Option<(String, String, String)> {
        let out = std::process::Command::new("zenity")
            .args(["--file-selection", "--title", title])
            .output()
            .ok()
            .or_else(|| {
                std::process::Command::new("kdialog")
                    .args(["--getopenfilename", ".", "--title", title])
                    .output()
                    .ok()
            })?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if path.is_empty() {
            return None;
        }
        let stem = normalize_process_name(&path);
        let name = Path::new(&path)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| stem.clone());
        Some((name, stem, path))
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::fs;
    use std::path::Path;

    use super::{DiscoveredApp, normalize_process_name};

    pub(super) fn discover_installed_apps() -> Vec<DiscoveredApp> {
        let mut list = Vec::new();
        for dir in ["/Applications", "/System/Applications"] {
            let Ok(entries) = fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("app")
                    && let Some(stem) = path.file_stem().map(|s| s.to_string_lossy().into_owned())
                {
                    list.push(DiscoveredApp {
                        name: stem.clone(),
                        process: stem.to_ascii_lowercase(),
                        path: path.to_string_lossy().into_owned(),
                        source: "Applications",
                    });
                }
            }
        }
        list.sort_by_key(|item| item.name.to_ascii_lowercase());
        list
    }

    pub(super) fn browse_executable(title: &str) -> Option<(String, String, String)> {
        let script = format!("POSIX path of (choose file with prompt \"{}\")", title);
        let out = std::process::Command::new("osascript")
            .args(["-e", &script])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if path.is_empty() {
            return None;
        }
        let stem = normalize_process_name(&path);
        let name = Path::new(&path)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| stem.clone());
        Some((name, stem, path))
    }
}
