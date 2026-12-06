//! Administrator rights: detect them and relaunch the app elevated through the UAC prompt.
//!
//! The elevated instance receives the folders to retry as `--add <path>` arguments and queues them
//! on start; every path still goes through the safety checks there.

pub const ADD_FLAG: &str = "--add";

/// Arguments that make the relaunched app queue `paths`.
pub fn relaunch_args(paths: &[String]) -> Vec<String> {
    paths
        .iter()
        .flat_map(|path| [ADD_FLAG.to_string(), path.clone()])
        .collect()
}

/// Paths passed with `--add <path>`. `args` must not contain the program name.
pub fn paths_from_args(args: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut paths = Vec::new();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == ADD_FLAG
            && let Some(path) = args.next()
        {
            paths.push(path);
        }
    }
    paths
}

/// Joins arguments into one Windows command line, quoted the way `CommandLineToArgvW` splits it back.
pub fn command_line(args: &[String]) -> String {
    args.iter().map(|arg| quote(arg)).collect::<Vec<_>>().join(" ")
}

// Backslashes are literal except right before a quote, where they must be doubled.
fn quote(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_string();
    }

    let mut out = String::from('"');
    let mut backslashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', backslashes * 2));
    out.push('"');
    out
}

#[cfg(windows)]
pub use win::{is_elevated, relaunch_elevated};

#[cfg(not(windows))]
pub fn is_elevated() -> bool {
    false
}

#[cfg(not(windows))]
pub fn relaunch_elevated(_args: &[String]) -> std::io::Result<()> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "only supported on Windows"))
}

/// Windows error code when the user answers "No" in the UAC prompt.
pub const ERROR_CANCELLED: i32 = 1223;

#[cfg(windows)]
mod win {
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

    use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    pub fn is_elevated() -> bool {
        let mut raw = std::ptr::null_mut();
        // SAFETY: GetCurrentProcess returns a pseudo handle that needs no closing;
        // `raw` receives a real token handle on success.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw) } == 0 {
            return false;
        }
        // SAFETY: `raw` is a valid handle we own; `OwnedHandle` closes it once.
        let token = unsafe { OwnedHandle::from_raw_handle(raw) };

        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut returned = 0u32;
        // SAFETY: the buffer is a TOKEN_ELEVATION and its exact size is passed.
        let ok = unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenElevation,
                (&mut elevation as *mut TOKEN_ELEVATION).cast(),
                size_of::<TOKEN_ELEVATION>() as u32,
                &mut returned,
            )
        };
        ok != 0 && elevation.TokenIsElevated != 0
    }

    /// Starts a new elevated instance of this executable. The UAC prompt is shown by Windows.
    pub fn relaunch_elevated(args: &[String]) -> io::Result<()> {
        let exe = std::env::current_exe()?;
        let file: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
        let verb = wide("runas");
        let parameters = wide(&super::command_line(args));

        // SAFETY: every string is a NUL-terminated UTF-16 buffer that outlives the call;
        // no owner window and no working directory are passed.
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                parameters.as_ptr(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };

        // ShellExecute reports success with any value above 32.
        if result as isize > 32 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn relaunch_args_round_trip() {
        let paths = strings(&[r"C:\Users\me\AppData\Local\Yarn\Cache", r"D:\with space\x"]);
        let args = relaunch_args(&paths);
        assert_eq!(paths_from_args(args), paths);
    }

    #[test]
    fn unrelated_and_dangling_arguments_are_ignored() {
        let args = strings(&["--verbose", "--add", r"C:\a", "--add"]);
        assert_eq!(paths_from_args(args), strings(&[r"C:\a"]));
    }

    #[test]
    fn quotes_like_the_windows_command_line_parser() {
        assert_eq!(quote(r"C:\plain"), r"C:\plain");
        assert_eq!(quote(r"C:\Program Files\App"), r#""C:\Program Files\App""#);
        // A trailing backslash would escape the closing quote, so it is doubled.
        assert_eq!(quote(r"C:\Program Files\"), r#""C:\Program Files\\""#);
        assert_eq!(quote(""), r#""""#);
        assert_eq!(command_line(&strings(&["--add", r"D:\a b"])), r#"--add "D:\a b""#);
    }
}
