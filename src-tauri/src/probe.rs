mod cmdline {
    pub fn is_pi_cmdline(cmd: &str) -> bool {
        // Modern pi-coding-agent always launches through dist/cli.js, so we
        // must treat that entry point as a Pi session. Older dist/index.js
        // still works as well.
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
    use super::cmdline::{is_pi_cmdline, parse_cmdline};
    use crate::store::SessionStore;
    use std::sync::Arc;
    use std::time::Instant;
    use tokio::sync::Mutex;
    use windows::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation};
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_BASIC_INFORMATION, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ,
    };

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

    /// Reads the command line of another process by reading its
    /// `RTL_USER_PROCESS_PARAMETERS` header from the *target* process.
    ///
    /// The UNICODE_STRING pointer stored in the PEB refers to memory in the
    /// target process's address space, so dereferencing it directly in our own
    /// process is undefined and produced garbage on some systems. Instead we use
    /// `ReadProcessMemory` to copy the parameter-block header, then read the
    /// command-line buffer (again from the target process) using the header's
    /// `MaximumLength` and `Buffer` fields. This keeps process discovery reliable
    /// without relying on cross-process pointer dereferences.
    fn process_cmdline(pid: u32) -> Option<String> {
        let h =
            unsafe { OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid) }.ok()?;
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
        let r = unsafe {
            ReadProcessMemory(
                h.0,
                peb_addr as *const _,
                peb.as_mut_ptr() as *mut _,
                peb.len(),
                Some(&mut read as *mut usize),
            )
        };
        if r.is_err() {
            return None;
        }

        // PEB offsets (x64): ProcessParameters pointer at +0x20.
        let proc_params_addr = unsafe { *(peb.as_ptr().offset(0x20) as *const usize) };
        if proc_params_addr == 0 {
            return None;
        }

        // Read the RTL_USER_PROCESS_PARAMETERS header from the *target* process.
        // CommandLine UNICODE_STRING is at offset 0x70:
        //   +0x70 Length (u16)
        //   +0x72 MaximumLength (u16)
        //   +0x78 Buffer (*u16)
        let mut params = [0u8; 0x80];
        let mut read = 0usize;
        let r = unsafe {
            ReadProcessMemory(
                h.0,
                proc_params_addr as *const _,
                params.as_mut_ptr() as *mut _,
                params.len(),
                Some(&mut read as *mut usize),
            )
        };
        if r.is_err() {
            return None;
        }
        if read < 0x80 {
            return None;
        }

        let cmdline_max_len = unsafe { *(params.as_ptr().offset(0x72) as *const u16) as usize };
        let cmdline_buf_ptr =
            unsafe { *(params.as_ptr().offset(0x78) as *const usize) as *const u16 };

        if cmdline_buf_ptr.is_null() || cmdline_max_len == 0 {
            return None;
        }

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

            let mut pe = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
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
            s.touch_pid(pid);
            s.seed_from_process(pid, cwd, now);
        }
    }

    #[cfg(test)]
    mod win_tests {
        use super::*;

        #[test]
        fn process_cmdline_reads_self() {
            let cmd = process_cmdline(std::process::id()).unwrap();
            let stem = std::env::current_exe()
                .unwrap()
                .file_stem()
                .unwrap()
                .to_string_lossy()
                .to_lowercase();
            assert!(
                cmd.to_lowercase().contains(&stem),
                "expected command line to contain test binary stem {stem}, got: {cmd}"
            );
        }
    }
}

#[cfg(target_os = "windows")]
pub use win::scan_and_seed;

#[cfg(not(target_os = "windows"))]
mod stub {
    use crate::store::SessionStore;
    use std::sync::Arc;
    use tokio::sync::Mutex;

    pub async fn scan_and_seed(_store: Arc<Mutex<SessionStore>>) {}
}

#[cfg(not(target_os = "windows"))]
pub use stub::scan_and_seed;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_pi_in_cmdline() {
        assert!(is_pi_cmdline(
            r#"node C:\Users\x\node_modules\@earendil-works\pi-coding-agent\dist\index.js"#
        ));
        assert!(!is_pi_cmdline(
            r#"node C:\Users\x\node_modules\foo\index.js"#
        ));
    }

    #[test]
    fn accepts_cli_js_entry_point() {
        // Current pi-coding-agent uses dist/cli.js as its only entry point.
        assert!(is_pi_cmdline(
            r#""C:\Program Files\nodejs\node.exe" C:\Users\nikit\AppData\Roaming\npm/node_modules/@earendil-works/pi-coding-agent/dist/cli.js"#
        ));
        assert!(is_pi_cmdline(
            r#"node C:\Users\nikit\AppData\Roaming\npm\node_modules\@earendil-works\pi-coding-agent\dist\index.js"#
        ));
    }

    #[test]
    fn parse_cmdline_strips_nulls() {
        let mut data: Vec<u16> = vec![104, 105, 0, 0, 0]; // "hi" followed by nulls
        data.push(0); // double-null terminator
        let s = parse_cmdline(&data);
        assert_eq!(s, "hi");
    }
}
