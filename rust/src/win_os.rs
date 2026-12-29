//! Windows kernel primitives for cross-account exclusivity and crash-safe child cleanup.
//! On non-Windows platforms these compile to safe no-ops so callers remain cross-platform.

#[cfg(windows)]
mod imp {
    use std::{ffi::OsStr, os::windows::ffi::OsStrExt, os::windows::io::AsRawHandle};
    use windows::{
        Win32::{
            Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT},
            System::{
                JobObjects::{
                    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
                    SetInformationJobObject,
                },
                Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject},
            },
        },
        core::PCWSTR,
    };

    fn wide_null(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    pub struct KernelMutex {
        handle: HANDLE,
        pub recovered_abandoned: bool,
        pub scope: &'static str,
    }

    // Kernel mutex handles can safely be dropped on the owning thread; we avoid sharing across threads.
    impl KernelMutex {
        pub fn try_acquire(base_name: &str) -> Result<Self, &'static str> {
            let global_name = format!(r"Global\{base_name}");
            let local_name = format!(r"Local\{base_name}");
            let (handle, scope) = match Self::create(&global_name) {
                Ok(h) => (h, "global"),
                Err(_) => (Self::create(&local_name)?, "local"),
            };
            let wait = unsafe { WaitForSingleObject(handle, 0) };
            if wait == WAIT_OBJECT_0 || wait == WAIT_ABANDONED {
                return Ok(Self {
                    handle,
                    recovered_abandoned: wait == WAIT_ABANDONED,
                    scope,
                });
            }
            unsafe {
                let _ = CloseHandle(handle);
            }
            if wait == WAIT_TIMEOUT {
                Err("busy")
            } else {
                Err("lock_unavailable")
            }
        }

        fn create(name: &str) -> Result<HANDLE, &'static str> {
            let w = wide_null(name);
            unsafe { CreateMutexW(None, false, PCWSTR(w.as_ptr())) }
                .map_err(|_| "lock_unavailable")
        }
    }

    impl Drop for KernelMutex {
        fn drop(&mut self) {
            unsafe {
                let _ = ReleaseMutex(self.handle);
                let _ = CloseHandle(self.handle);
            }
        }
    }

    pub struct ChildJob {
        handle: HANDLE,
    }

    impl ChildJob {
        pub fn new() -> Result<Self, &'static str> {
            let handle = unsafe { CreateJobObjectW(None, PCWSTR::null()) }
                .map_err(|_| "job_unavailable")?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = unsafe {
                SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const _,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if ok.is_err() {
                unsafe {
                    let _ = CloseHandle(handle);
                }
                return Err("job_unavailable");
            }
            Ok(Self { handle })
        }

        pub fn assign(&self, child: &std::process::Child) -> Result<(), &'static str> {
            let proc_handle = HANDLE(child.as_raw_handle());
            unsafe { AssignProcessToJobObject(self.handle, proc_handle) }
                .map_err(|_| "job_unavailable")
        }
    }

    impl Drop for ChildJob {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.handle);
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub struct KernelMutex {
        pub recovered_abandoned: bool,
        pub scope: &'static str,
    }
    impl KernelMutex {
        pub fn try_acquire(_base_name: &str) -> Result<Self, &'static str> {
            Ok(Self {
                recovered_abandoned: false,
                scope: "posix_file",
            })
        }
    }
    pub struct ChildJob;
    impl ChildJob {
        pub fn new() -> Result<Self, &'static str> {
            Ok(Self)
        }
        pub fn assign(&self, _child: &std::process::Child) -> Result<(), &'static str> {
            Ok(())
        }
    }
}

pub use imp::{ChildJob, KernelMutex};

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn kernel_mutex_is_exclusive_across_threads_and_recovers() {
        let name = format!("AgentWebCam-Test-{}", std::process::id());
        let first = KernelMutex::try_acquire(&name).unwrap();
        let name2 = name.clone();
        let second = thread::spawn(move || KernelMutex::try_acquire(&name2).err())
            .join()
            .unwrap();
        assert_eq!(second, Some("busy"));
        drop(first);
        let third = KernelMutex::try_acquire(&name).unwrap();
        assert!(!third.recovered_abandoned);
    }

    #[test]
    fn child_job_creates_cleanly() {
        assert!(ChildJob::new().is_ok());
    }
}
