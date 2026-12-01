#![windows_subsystem = "windows"]

use std::env;
use std::ffi::c_void;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::Command;

static EDITOR: &[u8] = include_bytes!(env!("GTA_BANK_APP"));
static LOADER: &[u8] = include_bytes!(env!("GTA_BANK_LOADER"));

#[link(name = "bcrypt")]
extern "system" {
    fn BCryptGenRandom(algorithm: *mut c_void, bytes: *mut u8, length: u32, flags: u32) -> i32;
}

#[link(name = "user32")]
extern "system" {
    fn MessageBoxW(window: *mut c_void, text: *const u16, title: *const u16, style: u32) -> i32;
}

struct SessionDir(PathBuf);

impl SessionDir {
    fn create() -> io::Result<Self> {
        let temp = env::temp_dir().canonicalize()?;
        loop {
            let mut random = [0u8; 16];
            // Use the system-preferred random generator without opening an algorithm handle.
            let status =
                unsafe { BCryptGenRandom(std::ptr::null_mut(), random.as_mut_ptr(), 16, 2) };
            if status < 0 {
                return Err(io::Error::other(format!(
                    "Windows random generator error {status:#x}"
                )));
            }
            let mut name = String::from("GTA-VI-Save-Editor-");
            for byte in random {
                write!(&mut name, "{byte:02x}").unwrap();
            }
            let dir = temp.join(name);
            match fs::create_dir(&dir) {
                Ok(()) => return Ok(Self(dir)),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(err),
            }
        }
    }

    fn write(&self, name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
        let path = self.0.join(name);
        let mut out = File::create_new(&path)?;
        out.write_all(bytes)?;
        out.flush()?;
        Ok(path)
    }
}

impl Drop for SessionDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn launch() -> io::Result<()> {
    let session = SessionDir::create()?;
    session.write("WebView2Loader.dll", LOADER)?;
    let editor = session.write("GTA VI Save Editor.exe", EDITOR)?;
    let launcher = env::current_exe()?;
    let install_dir = launcher.parent().ok_or_else(|| {
        io::Error::other("Cannot locate the installed editor folder.")
    })?;
    let result = Command::new(editor)
        .env("GTA_VI_EDITOR_HOME", install_dir)
        .args(env::args_os().skip(1))
        .status()?;
    if result.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "The editor stopped with {result}."
        )))
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn main() {
    if let Err(err) = launch() {
        let body = wide(&format!("The save editor could not run.\n\n{err}\n\nCheck that your temporary folder is writable and Microsoft Edge WebView2 Runtime is installed."));
        let title = wide("GTA VI Save Editor");
        unsafe { MessageBoxW(std::ptr::null_mut(), body.as_ptr(), title.as_ptr(), 0x10) };
        std::process::exit(1);
    }
}
