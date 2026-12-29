//! To take down a Windows program together with the ones it opened.
//!
//! TeX calls other programs, and ending only the first leaves the rest running. The idea:
//! a Job Object, the group of processes of Windows, created before the program starts;
//! closing it takes down all. In: a `Command`. Out: the process inside the group.
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};

use std::{
    io,
    mem::size_of,
    os::windows::process::CommandExt,
    process::{Child, Command},
};

// windows-sys comes without Win32_System_JobObjects. The functions of kernel32 are
// declared here, and the list of features of the dependency does not change.
#[repr(C)]
#[derive(Default)]
struct ExtendedLimits {
    time: [i64; 2],
    flags: u32,
    working_set: [usize; 2],
    active: u32,
    affinity: usize,
    priority: u32,
    scheduling: u32,
    io_counters: [u64; 6],
    memory: [usize; 4],
}

#[repr(C)]
#[derive(Default)]
struct ThreadEntry {
    size: u32,
    usage: u32,
    id: u32,
    owner: u32,
    base: i32,
    delta: i32,
    flags: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetInformationJobObject(
        job: RawHandle,
        class: i32,
        info: *const ExtendedLimits,
        size: u32,
    ) -> i32;
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> RawHandle;
    fn Thread32First(snapshot: RawHandle, entry: *mut ThreadEntry) -> i32;
    fn Thread32Next(snapshot: RawHandle, entry: *mut ThreadEntry) -> i32;
    fn OpenThread(access: u32, inherit: i32, thread: u32) -> RawHandle;
    fn ResumeThread(thread: RawHandle) -> u32;
    fn CreateJobObjectW(attributes: *const std::ffi::c_void, name: *const u16) -> RawHandle;
    fn AssignProcessToJobObject(job: RawHandle, process: RawHandle) -> i32;
    fn TerminateJobObject(job: RawHandle, code: u32) -> i32;
}

pub fn attach(child: &std::process::Child) -> Option<OwnedHandle> {
    // A private group, without a name and not inherited. The descendants enter it by
    // themselves, even if the parent ends before Stop.
    let raw = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
    if raw.is_null() {
        return None;
    }
    // SAFETY: CreateJobObjectW returned a new handle of ours. Both live during the call,
    // also on systems that refuse nested groups.
    let job = unsafe { OwnedHandle::from_raw_handle(raw) };
    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x2000;
    const EXTENDED_LIMIT_INFORMATION: i32 = 9;
    let limits = ExtendedLimits {
        flags: JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        ..Default::default()
    };
    // SAFETY: the structure of limits has the layout of C, is filled in and is only lent
    // to this call.
    if unsafe {
        SetInformationJobObject(
            raw,
            EXTENDED_LIMIT_INFORMATION,
            &limits,
            size_of::<ExtendedLimits>() as u32,
        )
    } == 0
    {
        return None;
    }
    let assigned = unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) };
    (assigned != 0).then_some(job)
}

pub fn terminate(job: &OwnedHandle) -> bool {
    // SAFETY: who compiles owns the group until the child is collected.
    unsafe { TerminateJobObject(job.as_raw_handle(), 1) != 0 }
}
// Command does not show the main thread of the process. A suspended child has only one,
// and opens no others before entering the group.
fn resume(pid: u32) -> io::Result<()> {
    const SNAP_THREAD: u32 = 4;
    const THREAD_SUSPEND_RESUME: u32 = 2;
    // SAFETY: both handles are checked before they are taken. The function only writes to
    // the THREADENTRY32 structure, which says its own size.
    unsafe {
        let handle = CreateToolhelp32Snapshot(SNAP_THREAD, 0);
        if handle == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let snapshot = OwnedHandle::from_raw_handle(handle);
        let mut entry = ThreadEntry {
            size: size_of::<ThreadEntry>() as u32,
            ..Default::default()
        };
        let mut ok = Thread32First(snapshot.as_raw_handle(), &mut entry);
        while ok != 0 {
            if entry.owner == pid {
                let handle = OpenThread(THREAD_SUSPEND_RESUME, 0, entry.id);
                if handle.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let thread = OwnedHandle::from_raw_handle(handle);
                if ResumeThread(thread.as_raw_handle()) == u32::MAX {
                    return Err(io::Error::last_os_error());
                }
                return Ok(());
            }
            ok = Thread32Next(snapshot.as_raw_handle(), &mut entry);
        }
        Err(io::Error::last_os_error())
    }
}

pub fn spawn(cmd: &mut Command) -> io::Result<(Child, OwnedHandle)> {
    const CREATE_SUSPENDED: u32 = 4;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let mut child = cmd
        .creation_flags(CREATE_SUSPENDED | CREATE_NO_WINDOW)
        .spawn()?;
    let job = attach(&child)
        .ok_or_else(io::Error::last_os_error)
        .and_then(|job| resume(child.id()).map(|()| job));
    match job {
        Ok(job) => Ok((child, job)),
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            Err(error)
        }
    }
}
