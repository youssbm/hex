//! Launch at login on Windows: a `Hex.lnk` shortcut in the user's Startup
//! folder that runs `hex.exe app --hidden`. It is what other apps register, so
//! Windows lists it in Settings > Apps > Startup and in Task Manager, and the
//! switch there is the same state Hex reads (`StartupApproved`).
//!
//! Older versions registered a `Run` value, then a `Hex.vbs` script in the same
//! folder. Windows never ran that script's name on at least one machine (the
//! same script under another name ran), so `ensure_launcher` moves both to the
//! shortcut.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use color_eyre::eyre::{Result, WrapErr, eyre};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize, IPersistFile, STGM_READ,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::core::{HSTRING, Interface};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "Hex";
/// The Startup folder shortcut Launch at login is.
const SHORTCUT_NAME: &str = "Hex.lnk";
/// The script launcher Hex 3.4.0 wrote to the same folder.
const LEGACY_LAUNCHER_NAME: &str = "Hex.vbs";
/// What the shortcut passes to `hex.exe`: the resident app without its window.
const STARTUP_ARGUMENTS: &str = "app --hidden";
/// Windows' own enabled/disabled state for a Startup folder item.
const APPROVED_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder";

/// Return the startup registration state: the shortcut, unless Windows turned
/// it off. A launcher or Run value left by an older version still reads as on
/// until the next launch migrates it.
pub fn is_enabled() -> Result<bool> {
    if shortcut_path().is_some_and(|path| path.exists()) {
        return item_approved(SHORTCUT_NAME);
    }
    if legacy_launcher_path().is_some_and(|path| path.exists()) {
        return legacy_launcher_on();
    }
    run_value_present()
}

fn run_value_present() -> Result<bool> {
    let current_user = RegKey::predef(HKEY_CURRENT_USER);
    let key = match current_user.open_subkey_with_flags(RUN_KEY, KEY_READ) {
        Ok(key) => key,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error).wrap_err("could not read Windows startup applications"),
    };
    match key.get_value::<String, _>(VALUE_NAME) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error).wrap_err("could not read the Hex startup registration"),
    }
}

/// Register or unregister the current executable for the current Windows user.
/// Turning it on also clears a Windows-side off switch for the shortcut, and
/// removes the old launcher and Run value so Windows does not list, or start,
/// Hex twice.
pub fn set_enabled(enabled: bool) -> Result<()> {
    if enabled {
        let executable = std::env::current_exe().wrap_err("could not locate the Hex executable")?;
        let path = shortcut_path().ok_or_else(|| eyre!("the Startup folder is unavailable"))?;
        write_shortcut(&path, &executable)?;
        clear_approval(SHORTCUT_NAME)?;
    } else {
        remove_shortcut()?;
        clear_approval(SHORTCUT_NAME)?;
    }
    remove_legacy_launcher()?;
    remove_run_value()
}

/// Rewrite an existing startup registration to a new executable, e.g.
/// after a self-update activates a new version directory. Does nothing
/// when launch at login is disabled.
pub fn repoint(executable: &Path) -> Result<()> {
    if !is_enabled()? {
        return Ok(());
    }
    let Some(path) = shortcut_path() else {
        return Ok(());
    };
    write_shortcut(&path, executable)?;
    remove_legacy_launcher()?;
    remove_run_value()
}

/// Keeps the Startup folder shortcut right when Launch at login is on: writes
/// it for this executable if it is missing or names another, and moves a
/// `Hex.vbs` launcher or Run value left by an older version to it. A launcher
/// Windows had turned off stays off. Runs at every launch before the
/// single-instance claim.
pub fn ensure_launcher() -> Result<()> {
    let (Some(path), Some(legacy)) = (shortcut_path(), legacy_launcher_path()) else {
        return Ok(());
    };
    let run = run_value_present()?;
    let legacy_present = legacy.exists();
    if !run && !legacy_present && !path.exists() {
        return Ok(());
    }
    // The shortcut stays current even when Windows turned it off, so turning
    // it back on there starts this version.
    let wanted = path.exists() || run || (legacy_present && legacy_launcher_on()?);
    if wanted {
        let executable = std::env::current_exe().wrap_err("could not locate the Hex executable")?;
        if !shortcut_matches(&path, &executable) {
            write_shortcut(&path, &executable)?;
            tracing::info!(path = %path.display(), "wrote the Startup folder shortcut");
        }
    }
    if legacy_present {
        remove_legacy_launcher()?;
        tracing::info!("replaced the Hex.vbs launcher with the Startup folder shortcut");
    }
    if run {
        remove_run_value()?;
        tracing::info!("moved Launch at login from the Run key to the Startup folder");
    }
    Ok(())
}

fn remove_run_value() -> Result<()> {
    let current_user = RegKey::predef(HKEY_CURRENT_USER);
    match current_user.open_subkey_with_flags(RUN_KEY, KEY_WRITE) {
        Ok(key) => {
            if let Err(error) = key.delete_value(VALUE_NAME)
                && error.kind() != ErrorKind::NotFound
            {
                return Err(error).wrap_err("could not unregister Hex from Windows startup");
            }
            Ok(())
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).wrap_err("could not open Windows startup applications"),
    }
}

/// Windows keeps an item's state in the first byte of its approval value: even
/// (`02`, `06`) runs it, odd (`01`, `03`, `07`) skips it. An empty or missing
/// value runs it too.
fn approved(bytes: &[u8]) -> bool {
    bytes.first().is_none_or(|first| first % 2 == 0)
}

/// What Hex 3.4.0 wrote to "approve" its `Hex.vbs`: `03` is a disabled state to
/// Windows, and the all-zero tail marks it as Hex's own write, since Windows
/// stamps the time a user turned an item off in Settings.
const LEGACY_DISABLED_APPROVAL: [u8; 12] = [3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

fn approval_bytes(name: &str) -> Result<Option<Vec<u8>>> {
    let current_user = RegKey::predef(HKEY_CURRENT_USER);
    let key = match current_user.open_subkey_with_flags(APPROVED_KEY, KEY_READ) {
        Ok(key) => key,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).wrap_err("could not read Windows startup approvals"),
    };
    match key.get_raw_value(name) {
        Ok(value) => Ok(Some(value.bytes)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).wrap_err("could not read the Hex startup approval"),
    }
}

/// Whether Windows still approves a Startup folder item. A missing approval is
/// enabled.
fn item_approved(name: &str) -> Result<bool> {
    Ok(approval_bytes(name)?.is_none_or(|bytes| approved(&bytes)))
}

/// Whether the `Hex.vbs` launcher was on: what Hex 3.4.0 wrote for it counts as
/// on (it meant it so), and any other off state is the user's.
fn legacy_launcher_on() -> Result<bool> {
    Ok(match approval_bytes(LEGACY_LAUNCHER_NAME)? {
        None => true,
        Some(bytes) => bytes == LEGACY_DISABLED_APPROVAL || approved(&bytes),
    })
}

/// Removes an item's approval value, which Windows reads as enabled.
fn clear_approval(name: &str) -> Result<()> {
    let current_user = RegKey::predef(HKEY_CURRENT_USER);
    let key = match current_user.open_subkey_with_flags(APPROVED_KEY, KEY_WRITE) {
        Ok(key) => key,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error).wrap_err("could not open Windows startup approvals"),
    };
    match key.delete_value(name) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).wrap_err("could not clear the Hex startup approval"),
    }
}

fn startup_folder() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|appdata| {
        PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs\Startup")
    })
}

fn shortcut_path() -> Option<PathBuf> {
    startup_folder().map(|folder| folder.join(SHORTCUT_NAME))
}

fn legacy_launcher_path() -> Option<PathBuf> {
    startup_folder().map(|folder| folder.join(LEGACY_LAUNCHER_NAME))
}

fn remove_file_if_present(path: &Path, what: &'static str) -> Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).wrap_err(what),
    }
}

fn remove_shortcut() -> Result<()> {
    let Some(path) = shortcut_path() else {
        return Ok(());
    };
    remove_file_if_present(&path, "could not remove the Startup folder shortcut")
}

fn remove_legacy_launcher() -> Result<()> {
    if let Some(path) = legacy_launcher_path() {
        remove_file_if_present(&path, "could not remove the old Startup folder launcher")?;
    }
    clear_approval(LEGACY_LAUNCHER_NAME)
}

/// Runs `work` on its own short-lived COM apartment: the shell link classes need
/// COM, and the callers' threads (the window, the runtime) may or may not have
/// initialized it, in either mode.
fn on_com_thread<T: Send + 'static>(
    work: impl FnOnce() -> windows::core::Result<T> + Send + 'static,
) -> Result<T> {
    std::thread::spawn(move || {
        // SAFETY: a fresh thread, so this is its first COM initialization; it is
        // balanced below only when it succeeded.
        let init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let result = if init.is_ok() {
            work()
        } else {
            Err(windows::core::Error::from(init))
        };
        if init.is_ok() {
            // SAFETY: balances the successful CoInitializeEx above.
            unsafe { CoUninitialize() };
        }
        result
    })
    .join()
    .map_err(|_| eyre!("the Startup shortcut worker stopped unexpectedly"))?
    .map_err(|error| eyre!("{error}"))
}

fn save_shortcut(target: &Path, executable: &Path) -> windows::core::Result<()> {
    // SAFETY: plain COM calls on a link this function owns; every argument is
    // an owned HSTRING that outlives its call.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(executable.as_os_str()))?;
        link.SetArguments(&HSTRING::from(STARTUP_ARGUMENTS))?;
        if let Some(directory) = executable.parent() {
            link.SetWorkingDirectory(&HSTRING::from(directory.as_os_str()))?;
        }
        link.SetDescription(&HSTRING::from("Hex"))?;
        link.SetIconLocation(&HSTRING::from(executable.as_os_str()), 0)?;
        let file: IPersistFile = link.cast()?;
        file.Save(&HSTRING::from(target.as_os_str()), true)
    }
}

fn read_shortcut(path: &Path) -> windows::core::Result<(String, String)> {
    let mut target = [0u16; 1024];
    let mut arguments = [0u16; 1024];
    // SAFETY: plain COM calls; the buffers outlive them and the find-data
    // pointer is allowed to be null.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let file: IPersistFile = link.cast()?;
        file.Load(&HSTRING::from(path.as_os_str()), STGM_READ)?;
        link.GetPath(&mut target, std::ptr::null_mut(), 0)?;
        link.GetArguments(&mut arguments)?;
    }
    Ok((from_wide(&target), from_wide(&arguments)))
}

fn from_wide(buffer: &[u16]) -> String {
    let length = buffer.iter().position(|unit| *unit == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..length])
}

/// Writes the shortcut through a staging file in Hex's own folder and moves it
/// into place, so the Startup folder never holds a half-written one, and no
/// stray file whose type Windows would ask about.
fn write_shortcut(path: &Path, executable: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).wrap_err("could not create the Startup folder")?;
    }
    let staging = crate::app_paths::support_dir()?.join("Hex.lnk.new");
    let (stage, program) = (staging.clone(), executable.to_path_buf());
    on_com_thread(move || save_shortcut(&stage, &program))
        .wrap_err("could not create the Startup folder shortcut")?;
    // A rename cannot cross volumes, which a redirected Startup folder may.
    if std::fs::rename(&staging, path).is_err() {
        std::fs::copy(&staging, path).wrap_err("could not place the Startup folder shortcut")?;
        let _ = std::fs::remove_file(&staging);
    }
    Ok(())
}

/// Whether the shortcut already starts this executable the way Launch at login
/// does. One that cannot be read counts as not matching, so it is rewritten.
fn shortcut_matches(path: &Path, executable: &Path) -> bool {
    let file = path.to_path_buf();
    match on_com_thread(move || read_shortcut(&file)) {
        Ok((target, arguments)) => {
            Path::new(&target)
                .as_os_str()
                .eq_ignore_ascii_case(executable.as_os_str())
                && arguments == STARTUP_ARGUMENTS
        }
        Err(_) => false,
    }
}

/// Points Launch at login at this Hex when it starts another version of the
/// same managed install. Setup and install-windows.ps1 switch
/// `current-version` without touching the Run value, which names a
/// version's `hex.exe`, so after a manual upgrade signing in started the
/// version it replaced. Runs at every launch, before the single-instance
/// claim, so opening the new version once fixes it even while the old one
/// still runs. A disabled registration, a value outside the managed
/// `versions` folder, and a copy that isn't the current version stay as they
/// are.
pub fn follow_current_version() -> Result<()> {
    let current_user = RegKey::predef(HKEY_CURRENT_USER);
    let key = match current_user.open_subkey_with_flags(RUN_KEY, KEY_READ) {
        Ok(key) => key,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error).wrap_err("could not read Windows startup applications"),
    };
    let command = match key.get_value::<String, _>(VALUE_NAME) {
        Ok(command) => command,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error).wrap_err("could not read the Hex startup registration"),
    };
    let executable = std::env::current_exe().wrap_err("could not locate the Hex executable")?;
    let support = crate::app_paths::support_dir()?;
    let current = std::fs::read_to_string(support.join("current-version")).ok();
    if !starts_another_version(&command, &executable, &support, current.as_deref()) {
        return Ok(());
    }
    write_startup_command(
        &executable,
        "could not repoint the Hex startup registration",
    )?;
    tracing::info!(
        previous = %command,
        "pointed Launch at login at this version of Hex"
    );
    Ok(())
}

/// Whether the Run value `command` starts a `hex.exe` in `support\versions`
/// other than `executable`, which is that install's current version.
fn starts_another_version(
    command: &str,
    executable: &Path,
    support: &Path,
    current: Option<&str>,
) -> bool {
    let versions = format!(
        r"{}\",
        support
            .join("versions")
            .display()
            .to_string()
            .to_lowercase()
    );
    let running = executable.display().to_string().to_lowercase();
    let Some(version) = running.strip_prefix(&versions) else {
        return false;
    };
    let is_current = current.is_some_and(|current| {
        version.eq_ignore_ascii_case(&format!(r"{}\hex.exe", current.trim()))
    });
    is_current
        && command.to_lowercase().contains(&versions)
        && !command.eq_ignore_ascii_case(&startup_command(executable))
}

fn write_startup_command(executable: &Path, context: &'static str) -> Result<()> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(RUN_KEY)
        .wrap_err("could not open Windows startup applications")?;
    key.set_value(VALUE_NAME, &startup_command(executable))
        .wrap_err(context)?;
    Ok(())
}

fn startup_command(executable: &Path) -> String {
    format!(r#""{}" {STARTUP_ARGUMENTS}"#, executable.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_command_quotes_paths_with_spaces() {
        assert_eq!(
            startup_command(Path::new(r"C:\Program Files\Hex\hex.exe")),
            r#""C:\Program Files\Hex\hex.exe" app --hidden"#
        );
    }

    #[test]
    fn an_odd_startup_approval_reads_off() {
        assert!(approved(&[2, 0, 0, 0]));
        assert!(approved(&[6, 0, 0, 0]));
        assert!(approved(&[]));
        assert!(!approved(&[1, 0, 0, 0]));
        // Windows skips an item whose value starts with 3, which Hex 3.4.0
        // wrote to approve its launcher.
        assert!(!approved(&[3, 0, 0, 0]));
        assert!(!approved(&LEGACY_DISABLED_APPROVAL));
    }

    /// The shortcut Windows reads at sign-in names the executable, its arguments,
    /// and the version folder, including a profile path with spaces and
    /// non-ASCII letters.
    #[test]
    fn the_shortcut_starts_the_app_hidden_and_reads_back() {
        let directory = std::env::temp_dir().join(format!("hex login ü {}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let executable = directory.join("hex.exe");
        let path = directory.join("Hex.lnk");
        let (target, program) = (path.clone(), executable.clone());
        on_com_thread(move || save_shortcut(&target, &program)).unwrap();
        assert!(path.is_file());
        assert!(shortcut_matches(&path, &executable));
        // Windows paths compare without case.
        assert!(shortcut_matches(
            &path,
            Path::new(&executable.to_string_lossy().to_ascii_uppercase())
        ));
        // Another executable, or a missing file, is not a match.
        assert!(!shortcut_matches(&path, &directory.join("other").join("hex.exe")));
        assert!(!shortcut_matches(&directory.join("missing.lnk"), &executable));
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// Setup or install-windows.ps1 put 3.4.0 over 3.3.0 and left Launch at
    /// login on the 3.3.0 executable.
    #[test]
    fn a_manual_upgrade_moves_launch_at_login_to_the_current_version() {
        let support = Path::new(r"C:\Users\Jürgen\AppData\Roaming\hex");
        let running = support.join(r"versions\3.4.0\hex.exe");
        let old = r#""C:\Users\Jürgen\AppData\Roaming\hex\versions\3.3.0\hex.exe" app --hidden"#;
        let moves = |command: &str, executable: &Path, current: Option<&str>| {
            starts_another_version(command, executable, support, current)
        };
        assert!(moves(old, &running, Some("3.4.0\n")));
        // Windows paths compare without case.
        assert!(moves(&old.to_uppercase(), &running, Some("3.4.0")));
        // Already this version's.
        assert!(!moves(&startup_command(&running), &running, Some("3.4.0")));
        // Not the version current-version names: an older copy started by
        // hand, or an update staged while this one runs.
        assert!(!moves(old, &running, Some("3.5.0")));
        assert!(!moves(old, &running, None));
        // A value outside the managed layout is the user's.
        assert!(!moves(
            r#""D:\Tools\hex.exe" app --hidden"#,
            &running,
            Some("3.4.0")
        ));
        // A copy running outside the layout, such as a build.
        assert!(!moves(
            old,
            Path::new(r"C:\src\hex\target\release\hex.exe"),
            Some("3.4.0")
        ));
    }
}
