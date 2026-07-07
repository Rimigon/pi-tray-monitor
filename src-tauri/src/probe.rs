mod cmdline {
    pub fn is_pi_cmdline(cmd: &str) -> bool {
        cmd.contains("pi-coding-agent")
    }

    /// Decode a NUL-terminated UTF-16 slice read from another process.
    ///
    /// Uses `String::from_utf16_lossy` intentionally: the command line comes from
    /// a live process and may contain partial or invalid UTF-16 data. Replacing
    /// invalid sequences keeps process discovery resilient instead of failing the
    /// entire scan over one malformed command line.
    pub fn parse_cmdline(data: &[u16]) -> String {
        let s: Vec<u16> = data.iter().copied().take_while(|b| *b != 0).collect();
        String::from_utf16_lossy(&s)
    }
}

#[cfg(test)]
pub use cmdline::{is_pi_cmdline, parse_cmdline};

#[cfg(target_os = "windows")]
mod win {
    use std::sync::Arc;
    use std::time::Instant;
    use tokio::sync::Mutex;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_BASIC_INFORMATION, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ,
    };
    use windows::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation};
    use crate::store::SessionStore;
    use super::cmdline::{is_pi_cmdline, parse_cmdline};

    /// RAII wrapper that always closes the Windows handle on drop.
    struct ProcessHandle(HANDLE);

    impl Drop for ProcessHandle {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    /// RAII wrapper for a toolhelp snapshot handle.
    struct ToolhelpSnapshot(HANDLE);

    impl Drop for ToolhelpSnapshot {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    fn read_process_memory_u16_slice(
        h: HANDLE,
        addr: *const u16,
        max_len: usize,
    ) -> Option<Vec<u16>> {
        const MAX_U16_WORDS: usize = 32 * 1024;
        if addr.is_null() || max_len == 0 {
            return None;
        }
        let max_len = max_len.min(MAX_U16_WORDS);
        let mut out = vec![0u16; max_len];
        let mut read = 0usize;
        let ok = unsafe {
            ReadProcessMemory(
                h,
                addr as *const _,
                out.as_mut_ptr() as *mut _,
                max_len * 2,
                Some(&mut read as *mut usize),
            )
        };
        if ok.is_ok() {
            let words = read / 2;
            out.truncate(words);
            Some(out)
        } else {
            None
        }
    }

    fn process_cmdline(pid: u32) -> Option<String> {
        // PEB / RTL_USER_PROCESS_PARAMETERS offsets below are for x64 Windows
        // processes only. pi-tray-monitor is shipped as an x64 binary.

        let h = unsafe { OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid) }.ok()?;
        let h = ProcessHandle(h);

        let mut pbi = PROCESS_BASIC_INFORMATION::default();
        let mut ret_len = 0u32;
        let nt_result = unsafe {
            NtQueryInformationProcess(
                h.0,
                ProcessBasicInformation,
                &mut pbi as *mut _ as *mut _,
                std::mem::size_of::<PROCESS_BASIC_INFORMATION>() as u32,
                &mut ret_len as *mut u32,
            )
        };
        if nt_result.is_err() {
            return None;
        }

        let peb_addr = pbi.PebBaseAddress as *const u8;
        if peb_addr.is_null() {
            return None;
        }

        let mut peb = [0u8; 0x100];
        let mut read = 0usize;
        unsafe {
            ReadProcessMemory(
                h.0,
                peb_addr as *const _,
                peb.as_mut_ptr() as *mut _,
                peb.len(),
                Some(&mut read as *mut usize),
            )
        }
        .ok()?;

        // PEB offsets (x64): ProcessParameters pointer at +0x20.
        // RTL_USER_PROCESS_PARAMETERS offsets: CommandLine UNICODE_STRING at +0x70.
        let proc_params_addr = unsafe { *(peb.as_ptr().offset(0x20) as *const usize) };
        if proc_params_addr == 0 {
            return None;
        }

        // UNICODE_STRING: Length (u16) at +0x70, MaximumLength (u16) at +0x72,
        // Buffer (*mut u16) at +0x78. Use MaximumLength for the read size.
        let cmdline_buf_ptr =
            unsafe { *(proc_params_addr as *const usize).offset(0x78 / 8) as *const u16 };
        let cmdline_max_len =
            unsafe { *(proc_params_addr as *const u16).offset(0x70 / 2 + 1) as usize };

        let data = read_process_memory_u16_slice(h.0, cmdline_buf_ptr, cmdline_max_len / 2 + 1)?;
        Some(parse_cmdline(&data))
    }

    fn process_cwd(_pid: u32) -> String {
        // Reading CWD via PEB.CurrentDirectory is unreliable cross-architecture;
        // return empty string as allowed by the task brief.
        String::new()
    }

    pub async fn scan_and_seed(store: Arc<Mutex<SessionStore>>) {
        let discovered: Vec<(u32, String, Instant)> = tokio::task::spawn_blocking(move || {
            let snap = match unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) } {
                Ok(snap) => snap,
                Err(_) => return Vec::new(),
            };
            let snap = ToolhelpSnapshot(snap);

            let mut pe = PROCESSENTRY32W::default();
            pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut out = Vec::new();
            if unsafe { Process32FirstW(snap.0, &mut pe) }.is_ok() {
                loop {
                    let pid = pe.th32ProcessID;
                    let exe = String::from_utf16_lossy(
                        &pe.szExeFile
                            .iter()
                            .copied()
                            .take_while(|b| *b != 0)
                            .collect::<Vec<_>>(),
                    );
                    if exe.eq_ignore_ascii_case("node.exe") {
                        if let Some(cmd) = process_cmdline(pid) {
                            if is_pi_cmdline(&cmd) {
                                let cwd = process_cwd(pid);
                                out.push((pid, cwd, Instant::now()));
                            }
                        }
                    }
                    if unsafe { Process32NextW(snap.0, &mut pe) }.is_err() {
                        break;
                    }
                }
            }
            // snap is closed automatically by ToolhelpSnapshot::drop.
            out
        })
        .await
        .unwrap_or_default();

        let mut s = store.lock().await;
        for (pid, cwd, now) in discovered {
            s.seed_from_process(pid, cwd, now);
        }
    }
}

#[cfg(target_os = "windows")]
pub use win::scan_and_seed;

#[cfg(not(target_os = "windows"))]
mod stub {
    use std::sync::Arc;
    use tokio::sync::Mutex;
    use crate::store::SessionStore;

    pub async fn scan_and_seed(_store: Arc<Mutex<SessionStore>>) {}
}

#[cfg(not(target_os = "windows"))]
pub use stub::scan_and_seed;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_pi_in_cmdline() {
        assert!(is_pi_cmdline(r#"node C:\Users\x\node_modules\@earendil-works\pi-coding-agent\dist\index.js"#));
        assert!(!is_pi_cmdline(r#"node C:\Users\x\node_modules\foo\index.js"#));
    }

    #[test]
    fn parse_cmdline_strips_nulls() {
        let mut data: Vec<u16> = vec![104, 105, 0, 0, 0]; // "hi" followed by nulls
        data.push(0); // double-null terminator
        let s = parse_cmdline(&data);
        assert_eq!(s, "hi");
    }
}
