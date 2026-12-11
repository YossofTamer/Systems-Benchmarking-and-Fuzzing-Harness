use std::io::{Read, Write};
use std::os::windows::io::AsRawHandle;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::ProcessStatus::{
    K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
};
use windows_sys::Win32::System::Threading::GetProcessTimes;

/// High-level outcome of running a target process once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunStatus {
    Success,
    Timeout,
    Crash(String),
    NonZeroExit(i32),
}

/// Complete telemetry & output captured from one target execution.
#[derive(Debug, Clone)]
pub struct RunResult {
    pub status: RunStatus,
    pub exit_code: Option<i32>,
    pub wall_time: Duration,
    pub cpu_user_us: u64,
    pub cpu_kernel_us: u64,
    pub peak_memory_kb: u64,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// RAII wrapper around a Win32 Job Object handle so it is always closed.
struct JobObject {
    handle: HANDLE,
}

impl JobObject {
    fn create_kill_on_close() -> Result<Self, String> {
        unsafe {
            let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if handle.is_null() {
                return Err("CreateJobObjectW failed".to_string());
            }

            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;

            let ok = SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 {
                CloseHandle(handle);
                return Err("SetInformationJobObject failed".to_string());
            }

            Ok(Self { handle })
        }
    }

    fn assign(&self, child: &Child) -> Result<(), String> {
        let proc_handle = child.as_raw_handle() as HANDLE;
        let ok = unsafe { AssignProcessToJobObject(self.handle, proc_handle) };
        if ok == 0 {
            Err("AssignProcessToJobObject failed".to_string())
        } else {
            Ok(())
        }
    }

    fn terminate(&self, exit_code: u32) {
        unsafe {
            TerminateJobObject(self.handle, exit_code);
        }
    }
}

impl Drop for JobObject {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.handle);
        }
    }
}

/// Convert a Win32 FILETIME (100-nanosecond intervals) to microseconds.
fn filetime_to_us(ft: FILETIME) -> u64 {
    let ticks = ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64);
    ticks / 10
}

/// Query CPU times and peak working set memory for a process handle before closing it.
fn query_process_metrics(child: &Child) -> (u64, u64, u64) {
    let proc_handle = child.as_raw_handle() as HANDLE;
    unsafe {
        let mut creation: FILETIME = std::mem::zeroed();
        let mut exit: FILETIME = std::mem::zeroed();
        let mut kernel: FILETIME = std::mem::zeroed();
        let mut user: FILETIME = std::mem::zeroed();

        let (user_us, kernel_us) =
            if GetProcessTimes(proc_handle, &mut creation, &mut exit, &mut kernel, &mut user) != 0 {
                (filetime_to_us(user), filetime_to_us(kernel))
            } else {
                (0, 0)
            };

        let mut mem: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        mem.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        let peak_kb = if K32GetProcessMemoryInfo(
            proc_handle,
            &mut mem,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ) != 0
        {
            (mem.PeakWorkingSetSize as u64) / 1024
        } else {
            0
        };

        (user_us, kernel_us, peak_kb)
    }
}

/// Classify a Windows exit code (including NTSTATUS exception codes and Rust panics).
pub fn classify_exit_code(code: i32, stderr: &[u8]) -> RunStatus {
    if code == 0 {
        return RunStatus::Success;
    }

    let ucode = code as u32;
    let stderr_str = String::from_utf8_lossy(stderr);

    match ucode {
        0xC000_0005 => RunStatus::Crash("Access Violation (0xC0000005)".to_string()),
        0xC000_0094 => RunStatus::Crash("Integer Divide by Zero (0xC0000094)".to_string()),
        0xC000_00FD => RunStatus::Crash("Stack Overflow (0xC00000FD)".to_string()),
        0xC000_0409 => RunStatus::Crash("Stack Buffer Overrun / Fast-Fail (0xC0000409)".to_string()),
        0xC000_001D => RunStatus::Crash("Illegal Instruction (0xC000001D)".to_string()),
        0x8000_0003 => RunStatus::Crash("Breakpoint / Abort (0x80000003)".to_string()),
        101 if stderr_str.contains("panicked at") => {
            RunStatus::Crash("Rust Panic (exit 101)".to_string())
        }
        _ if stderr_str.contains("AddressSanitizer") => {
            RunStatus::Crash(format!("AddressSanitizer Error (exit {})", code))
        }
        _ if stderr_str.contains("UndefinedBehaviorSanitizer") => {
            RunStatus::Crash(format!("UndefinedBehaviorSanitizer Error (exit {})", code))
        }
        _ => RunStatus::NonZeroExit(code),
    }
}

/// Execute `target_path` with `target_args`, feeding `stdin_data` and enforcing `timeout`.
pub fn run_target(
    target_path: &str,
    target_args: &[String],
    stdin_data: &[u8],
    timeout: Duration,
) -> Result<RunResult, String> {
    let job = JobObject::create_kill_on_close()?;

    let start = Instant::now();
    let mut child = Command::new(target_path)
        .args(target_args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn '{}': {}", target_path, e))?;

    // Best-effort assign to job object (may fail only if process already exited).
    let _ = job.assign(&child);

    // Write stdin on a separate scope and drop it so the target sees EOF.
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(stdin_data);
    }

    // Drain stdout/stderr in background threads to prevent pipe buffer deadlocks.
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();

    let out_handle = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut p) = stdout_pipe {
            let _ = p.read_to_end(&mut buf);
        }
        buf
    });

    let err_handle = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut p) = stderr_pipe {
            let _ = p.read_to_end(&mut buf);
        }
        buf
    });

    // Poll until child exits or timeout expires.
    let mut timed_out = false;
    let exit_status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if start.elapsed() >= timeout {
                    timed_out = true;
                    job.terminate(1);
                    let _ = child.wait();
                    break None;
                }
                thread::sleep(Duration::from_millis(1));
            }
            Err(e) => return Err(format!("try_wait failed: {}", e)),
        }
    };

    let wall_time = start.elapsed();
    let (cpu_user_us, cpu_kernel_us, peak_memory_kb) = query_process_metrics(&child);
    let stdout = out_handle.join().unwrap_or_default();
    let stderr = err_handle.join().unwrap_or_default();

    let (status, exit_code) = if timed_out {
        (RunStatus::Timeout, None)
    } else if let Some(st) = exit_status {
        let code = st.code().unwrap_or(-1);
        (classify_exit_code(code, &stderr), Some(code))
    } else {
        (RunStatus::NonZeroExit(-1), None)
    };

    Ok(RunResult {
        status,
        exit_code,
        wall_time,
        cpu_user_us,
        cpu_kernel_us,
        peak_memory_kb,
        stdout,
        stderr,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_classify_ntstatus_codes() {
        assert_eq!(classify_exit_code(0, b""), RunStatus::Success);
        assert_eq!(
            classify_exit_code(0xC000_0005u32 as i32, b""),
            RunStatus::Crash("Access Violation (0xC0000005)".to_string())
        );
        assert_eq!(
            classify_exit_code(0xC000_0094u32 as i32, b""),
            RunStatus::Crash("Integer Divide by Zero (0xC0000094)".to_string())
        );
        assert_eq!(
            classify_exit_code(101, b"thread 'main' panicked at ..."),
            RunStatus::Crash("Rust Panic (exit 101)".to_string())
        );
        assert_eq!(classify_exit_code(2, b""), RunStatus::NonZeroExit(2));
    }

    #[test]
    fn test_run_demo_target_success_crash_and_timeout() {
        let demo_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("debug")
            .join("demo_target.exe");
        let target = demo_path.to_str().unwrap();

        // 1. Normal execution
        let ok = run_target(target, &[], b"B1234", Duration::from_secs(2)).unwrap();
        assert_eq!(ok.status, RunStatus::Success);
        assert!(ok.peak_memory_kb > 0);

        // 2. Crash execution (FUZZ panic)
        let crash = run_target(target, &[], b"FUZZ", Duration::from_secs(2)).unwrap();
        assert!(matches!(crash.status, RunStatus::Crash(_)));

        // 3. Timeout execution (HANG infinite loop killed by Job Object)
        let hang = run_target(target, &[], b"HANG", Duration::from_millis(120)).unwrap();
        assert_eq!(hang.status, RunStatus::Timeout);
    }
}
