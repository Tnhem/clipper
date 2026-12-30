//! Starting ffmpeg/ffprobe without console windows and without leaving orphans.

use std::io;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::process::{Child, ChildStderr, ChildStdout, Command, ExitStatus, Stdio};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};

/// A command with no console window and no stdin.
pub fn command(program: &str) -> Command {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::null()).creation_flags(CREATE_NO_WINDOW);
    cmd
}

/// A running program plus everything it starts, all ended together by `kill`, on drop,
/// or by Windows if Clipper itself dies.
///
/// `Child::kill` isn't enough: with Chocolatey or Scoop, the `ffmpeg` on PATH is a small
/// launcher, and killing it leaves the real ffmpeg running.
pub struct Process {
    child: Child,
    job: JobHandle,
}

impl Process {
    pub fn spawn(cmd: &mut Command) -> io::Result<Process> {
        let job = JobHandle::new()?;
        let mut child = cmd.spawn()?;
        // SAFETY: both handles are open.
        if unsafe { AssignProcessToJobObject(job.0, child.as_raw_handle() as HANDLE) } == 0 {
            let error = io::Error::last_os_error();
            // It may simply have finished already.
            if child.try_wait()?.is_none() {
                let _ = child.kill();
                return Err(error);
            }
        }
        Ok(Process { child, job })
    }

    pub fn kill(&mut self) {
        // SAFETY: the job handle is open until drop.
        unsafe { TerminateJobObject(self.job.0, 1) };
        let _ = self.child.kill();
    }

    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.child.try_wait()
    }

    pub fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.child.stdout.take()
    }

    pub fn take_stderr(&mut self) -> Option<ChildStderr> {
        self.child.stderr.take()
    }
}

struct JobHandle(HANDLE);

// SAFETY: a job handle is a process-wide kernel handle, usable from any thread.
unsafe impl Send for JobHandle {}

impl JobHandle {
    fn new() -> io::Result<JobHandle> {
        // SAFETY: plain Win32 calls. `info` outlives the call and its real size is passed.
        unsafe {
            let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = JobHandle(handle);
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&info).cast(),
                std::mem::size_of_val(&info) as u32,
            );
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(job)
        }
    }
}

impl Drop for JobHandle {
    fn drop(&mut self) {
        // SAFETY: closed exactly once. Closing also ends whatever is still in the job.
        unsafe { CloseHandle(self.0) };
    }
}
