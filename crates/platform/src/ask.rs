//! Asking another program something: start it without a window, read what it prints, and be sure that
//! it and everything it started is gone afterwards.
use std::io::{Error, Read, Result};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Threading::{WaitForSingleObject, CREATE_NO_WINDOW};

/// More than any answer worth waiting for.
const MOST: usize = 8 << 20;

pub struct Answer {
    /// What it printed, as far as it got.
    pub text: String,
    /// It came to an end by itself.
    pub done: bool,
}

/// Programs that end together. Windows ends them when the last handle is closed, so also if this program dies.
struct Job(HANDLE);
impl Job {
    fn new() -> windows::core::Result<Job> {
        unsafe {
            let j = Job(CreateJobObjectW(None, PCWSTR::null())?);
            let mut i = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            i.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(j.0, JobObjectExtendedLimitInformation, &i as *const _ as _, size_of_val(&i) as u32)?;
            Ok(j)
        }
    }
    /// What the program starts from now on belongs to it as well.
    fn take(&self, p: &Child) -> windows::core::Result<()> {
        unsafe { AssignProcessToJobObject(self.0, HANDLE(p.as_raw_handle())) }
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Run a program with exactly these arguments, no shell in between and nothing to read, for no longer than `time`.
pub fn run(exe: &Path, args: &[&str], dir: &Path, time: Duration) -> Result<Answer> {
    let until = Instant::now() + time;
    let left = || until.saturating_duration_since(Instant::now());
    let job = Job::new().map_err(Error::other)?;
    let mut c = Command::new(exe);
    c.args(args).current_dir(dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0);
    let mut p = c.spawn()?;
    // Nothing runs that could not be ended.
    if let Err(e) = job.take(&p) {
        let _ = p.kill();
        let _ = p.wait();
        return Err(Error::other(e));
    }
    let (tx, rx) = channel::<Vec<u8>>();
    if let Some(mut out) = p.stdout.take() {
        crate::util::thread("answer", move || {
            let mut b = vec![0; 64 << 10];
            // Ends with the last of the programs that could write here.
            while let Ok(n @ 1..) = out.read(&mut b) {
                if tx.send(b[..n].to_vec()).is_err() {
                    return;
                }
            }
        });
    }
    let mut text = vec![];
    let done = loop {
        match rx.recv_timeout(left()) {
            Ok(b) => text.extend(b),
            Err(RecvTimeoutError::Disconnected) => break unsafe { WaitForSingleObject(HANDLE(p.as_raw_handle()), left().as_millis() as u32) }.0 == 0,
            Err(RecvTimeoutError::Timeout) => break false,
        }
        if text.len() > MOST {
            break false;
        }
    };
    drop(job);
    let _ = p.wait();
    Ok(Answer { text: String::from_utf8_lossy(&text).into_owned(), done })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn system(name: &str) -> std::path::PathBuf {
        Path::new(&std::env::var_os("SystemRoot").unwrap()).join("System32").join(name)
    }
    #[test]
    fn reads_an_answer() {
        let a = run(&system("cmd.exe"), &["/d", "/c", "echo yes"], &std::env::temp_dir(), Duration::from_secs(20)).unwrap();
        assert!(a.done);
        assert_eq!(a.text.trim(), "yes");
        assert!(run(Path::new(r"C:\there is\no such.exe"), &[], &std::env::temp_dir(), Duration::from_secs(1)).is_err());
    }
    /// The program starts another one and waits for it. Both have to go, and what was said until then is kept.
    #[test]
    fn whoever_hangs_is_ended_with_everything_it_started() {
        let dir = std::env::temp_dir().join(format!("smooth-hangs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Windows does not let go of the file of a program that still runs.
        let other = dir.join("other.exe");
        std::fs::copy(system("ping.exe"), &other).unwrap();
        let script = dir.join("hangs.cmd");
        std::fs::write(&script, "@echo started\r\n@\"%~dp0other.exe\" -n 300 127.0.0.1 >nul\r\n").unwrap();
        let since = Instant::now();
        let a = run(&script, &[], &dir, Duration::from_secs(3)).unwrap();
        assert!(!a.done && a.text.trim() == "started", "{}", a.text);
        assert!((3..10).contains(&since.elapsed().as_secs()), "{:?}", since.elapsed());
        // It needs a moment to clear away the one we do not wait for.
        let gone = (0..50).any(|_| {
            std::fs::remove_file(&other).is_ok() || {
                std::thread::sleep(Duration::from_millis(100));
                false
            }
        });
        assert!(gone, "the other one still runs");
        let _ = std::fs::remove_dir_all(dir);
    }
}
