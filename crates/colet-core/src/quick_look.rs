//! QuickLook (QL-Win), which previews a file in a window of its own: told what to show through the named
//! pipe it listens on, one line per connection, `<message>|<path>|`.
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
};

use windows::Win32::Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_PIPE_BUSY, GENERIC_WRITE, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_NONE, OPEN_EXISTING, WriteFile};
use windows::Win32::System::Pipes::WaitNamedPipeW;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::PWSTR;

use crate::wide::Wide;

/// What QuickLook is asked to do with a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Message {
    /// Shows it, or closes the preview when it is showing it already.
    Toggle,
    /// Shows it in place of what the preview shows; nothing while no preview is open.
    Switch,
}

impl Message {
    fn name(self) -> &'static str {
        match self {
            Message::Toggle => "QuickLook.App.PipeMessages.Toggle",
            Message::Switch => "QuickLook.App.PipeMessages.Switch",
        }
    }
}

#[derive(Debug)]
pub enum Error {
    /// No QuickLook listens: it is not running, or not installed.
    NotRunning,
    Failed(windows::core::Error),
    /// The path is not text, as a name holding half a surrogate pair is not: the line QuickLook reads
    /// could only name another file.
    Unnamable,
}

impl From<windows::core::Error> for Error {
    fn from(error: windows::core::Error) -> Self {
        if error.code() == ERROR_FILE_NOT_FOUND.to_hresult() { Error::NotRunning } else { Error::Failed(error) }
    }
}

/// How long to wait for QuickLook to finish with the line before, as it takes one at a time.
const BUSY_WAIT_MS: u32 = 1000;

struct Request {
    message: Message,
    path: PathBuf,
    done: mpsc::Sender<Result<(), Error>>,
}

/// The thread every message goes from, so they reach QuickLook in the order they were sent.
#[derive(Clone)]
pub struct Sender(mpsc::Sender<Request>);

impl Sender {
    /// Starts the thread; failing to, as for want of memory, it says so rather than stop the app.
    pub fn spawn() -> Result<Self, Error> {
        Self::spawn_on(thread::Builder::new().name("quick-look".into()))
    }

    fn spawn_on(thread: thread::Builder) -> Result<Self, Error> {
        let (requests, received) = mpsc::channel::<Request>();
        thread
            .spawn(move || {
                let pipe = pipe_name();
                for request in received {
                    let result = match &pipe {
                        Ok(pipe) => send(pipe, request.message, &request.path),
                        Err(error) => Err(Error::Failed(error.clone())),
                    };
                    request.done.send(result).ok();
                }
            })
            .map_err(|error| Error::Failed(error.into()))?;
        Ok(Self(requests))
    }

    /// Queues `message` for `path`, and tells how it went through what it returns.
    pub fn send(&self, message: Message, path: PathBuf) -> mpsc::Receiver<Result<(), Error>> {
        let (done, result) = mpsc::channel();
        self.0.send(Request { message, path, done }).ok();
        result
    }
}

/// The pipe QuickLook listens on, its own per user: named after the user's SID.
fn pipe_name() -> windows::core::Result<String> {
    let mut token = HANDLE::default();
    // SAFETY: takes the current process's pseudo handle, which needs no closing, and a place for the token, closed
    // below.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)? };
    let sid = (|| {
        let mut size = 0;
        // Asked once for the size it needs, which fails as it should.
        // SAFETY: `token` is live and `size` lives through the call; given no buffer, it only says the size.
        let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut size) };
        // As `u64`s, so that the `TOKEN_USER` at its start is aligned.
        let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
        // SAFETY: `buffer` holds at least `size` bytes, as it is told, and lives through the call.
        unsafe { GetTokenInformation(token, TokenUser, Some(buffer.as_mut_ptr().cast()), size, &mut size)? };
        // SAFETY: GetTokenInformation filled `buffer` with a TOKEN_USER at its start, which `u64`s keep aligned; it
        // lives while `buffer` does, longer than `user`.
        let user = unsafe { &*(buffer.as_ptr() as *const TOKEN_USER) };
        let mut text = PWSTR::null();
        // SAFETY: the SID lies inside `buffer`, alive through the call; the string it makes is freed below.
        unsafe { ConvertSidToStringSidW(user.User.Sid, &mut text)? };
        // SAFETY: `text` is the NUL-ended string ConvertSidToStringSidW just made, alive until freed below.
        let sid = unsafe { text.to_string() };
        // SAFETY: `text` came from ConvertSidToStringSidW, owned here and freed once.
        unsafe { LocalFree(Some(HLOCAL(text.0.cast()))) };
        sid.map_err(|_| windows::core::Error::empty())
    })();
    // SAFETY: `token` was opened above and is closed once.
    unsafe { CloseHandle(token).ok() };
    Ok(format!(r"\\.\pipe\QuickLook.App.Pipe.{}", sid?))
}

fn send(pipe: &str, message: Message, path: &Path) -> Result<(), Error> {
    // Before connecting: QuickLook takes a connection with nothing on it for a line.
    let line = line(message, path).ok_or(Error::Unnamable)?;
    let name = Wide::new(pipe);
    let connect =
        // SAFETY: `name` is a NUL-ended wide string that outlives each call.
        || unsafe { CreateFileW(name.get(), GENERIC_WRITE.0, FILE_SHARE_NONE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None) };
    let handle = match connect() {
        Err(error) if error.code() == ERROR_PIPE_BUSY.to_hresult() => {
            // Still reading the line before: tried again once it takes the next.
            // SAFETY: `name` is a NUL-ended wide string that outlives the call.
            if !unsafe { WaitNamedPipeW(name.get(), BUSY_WAIT_MS) }.as_bool() {
                // It may have closed meanwhile, as much as kept busy.
                return Err(windows::core::Error::from_thread().into());
            }
            connect()?
        }
        result => result?,
    };
    let mut written = 0;
    // SAFETY: `handle` is the pipe just opened, `line` and `written` live through the call.
    let result = unsafe { WriteFile(handle, Some(line.as_bytes()), Some(&mut written), None) };
    // SAFETY: `handle` was opened above and is closed once.
    unsafe { CloseHandle(handle).ok() };
    Ok(result?)
}

/// The line that tells QuickLook `message` for `path`; none for a path that is not text, which the line
/// cannot name as it is.
fn line(message: Message, path: &Path) -> Option<String> {
    Some(format!("{}|{}|\n", message.name(), path.to_str()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_it_could_not_start_is_a_failure_not_a_stop() {
        // A stack no machine has room for.
        let failed = Sender::spawn_on(thread::Builder::new().stack_size(usize::MAX / 2));
        assert!(matches!(failed, Err(Error::Failed(_))));
    }

    #[test]
    fn names_a_path_as_it_is_or_not_at_all() {
        use std::os::windows::ffi::OsStringExt;
        assert_eq!(
            line(Message::Toggle, Path::new(r"D:\写真\a.png")).as_deref(),
            Some("QuickLook.App.PipeMessages.Toggle|D:\\写真\\a.png|\n")
        );
        // Half a surrogate pair would come out as U+FFFD, the name of another file.
        let wide: Vec<u16> = r"D:\a".encode_utf16().chain([0xD800]).collect();
        assert_eq!(line(Message::Switch, Path::new(&std::ffi::OsString::from_wide(&wide))), None);
    }

    #[test]
    fn names_the_pipe_after_the_users_sid() {
        let pipe = pipe_name().unwrap();
        assert!(pipe.starts_with(r"\\.\pipe\QuickLook.App.Pipe.S-1-5-"), "{pipe}");
    }

    #[test]
    #[ignore = "needs QuickLook to be running, and shows its preview"]
    fn shows_a_file_in_quick_look() {
        let file = std::env::current_exe().unwrap();
        let sender = Sender::spawn().unwrap();
        sender.send(Message::Toggle, file.clone()).recv().unwrap().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(1));
        sender.send(Message::Toggle, file).recv().unwrap().unwrap();
    }
}
