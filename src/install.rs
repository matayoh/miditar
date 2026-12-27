//! Puts the plugin and this app where FL Studio looks.
use crate::update::{place, sum, tidy};
use std::path::{Path, PathBuf};

/// C:\Program Files\Common Files\VST3\Miditar
pub fn home() -> Option<PathBuf> {
    // For trying things out without touching the real folder.
    if let Some(p) = std::env::var_os("MIDITAR_HOME") {
        return Some(p.into());
    }
    use windows::Win32::UI::Shell::{FOLDERID_ProgramFilesCommon, SHGetKnownFolderPath, KNOWN_FOLDER_FLAG};
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_ProgramFilesCommon, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let s = p.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as _));
        s.map(|s| PathBuf::from(s).join("VST3").join("Miditar"))
    }
}
/// Writes the plugin and a copy of the app, when they are not there already. True when something changed.
pub fn install(plugin: &[u8], me: &Path, home: &Path) -> std::io::Result<bool> {
    std::fs::create_dir_all(home)?;
    let mut changed = false;
    let mut put = |name: &str, bytes: &[u8]| {
        let at = home.join(name);
        tidy(&at);
        if std::fs::read(&at).is_ok_and(|b| b.len() == bytes.len() && sum(&b) == sum(bytes)) {
            return Ok(());
        }
        changed = true;
        place(&at, bytes)
    };
    put("Miditar.vst3", plugin)?;
    put("Miditar.exe", &std::fs::read(me)?)?;
    Ok(changed)
}

#[test]
fn installs_once_and_replaces_a_loaded_plugin() {
    use std::os::windows::fs::OpenOptionsExt;
    let d = std::env::temp_dir().join(format!("miditar-install-{}", std::process::id()));
    let (me, home) = (d.join("download.exe"), d.join("home"));
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(&me, b"MZ app").unwrap();
    assert!(install(b"MZ one", &me, &home).unwrap());
    assert!(!install(b"MZ one", &me, &home).unwrap());
    let held = std::fs::OpenOptions::new().read(true).share_mode(1 | 4).open(home.join("Miditar.vst3")).unwrap();
    assert!(install(b"MZ two", &me, &home).unwrap());
    assert_eq!(std::fs::read(home.join("Miditar.vst3")).unwrap(), b"MZ two");
    drop(held);
    assert!(!install(b"MZ two", &me, &home).unwrap());
    assert_eq!(std::fs::read_dir(&home).unwrap().count(), 2);
    std::fs::remove_dir_all(d).unwrap();
}
