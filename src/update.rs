//! Looks for a newer build on the project's GitHub page, fetches it when asked to, and puts it in place.
//! After the updater in Pearled. The build number is the number of commits. A build made by hand has 0.
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    path::{Path, PathBuf},
    sync::{Mutex, Once},
    time::Duration,
};

pub const PAGE: &str = "https://github.com/dayonesonly/miditar";
const BIGGEST: u64 = 200 << 20;

pub fn build() -> u32 {
    env!("MIDITAR_BUILD").parse().unwrap_or(0)
}
/// Where releases are. A test may point it at this same computer, and nowhere else.
fn local() -> Option<String> {
    std::env::var("MIDITAR_UPDATE_FROM").ok().filter(|u| u.starts_with("http://127.0.0.1:"))
}
fn note() -> String {
    local().map_or_else(|| format!("{PAGE}/releases/latest/download/latest.json"), |u| format!("{u}/latest.json"))
}
/// The address is made from the build number, so the note cannot send anybody somewhere else.
fn exe(n: u32) -> String {
    local().map_or_else(|| format!("{PAGE}/releases/download/build-{n}/Miditar.exe"), |u| format!("{u}/Miditar.exe"))
}
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct News {
    pub build: u32,
    #[serde(default)]
    pub notes: Vec<String>,
    pub size: u64,
    pub sha256: String,
}
impl News {
    fn sound(mut self) -> Option<Self> {
        self.notes.retain(|n| !n.trim().is_empty());
        self.notes.truncate(8);
        for n in &mut self.notes {
            *n = n.chars().filter(|c| !c.is_control()).take(160).collect();
        }
        (self.size > 0 && self.size <= BIGGEST && self.sha256.len() == 64 && self.sha256.bytes().all(|b| b.is_ascii_hexdigit())).then_some(self)
    }
}

static FOUND: Mutex<Option<News>> = Mutex::new(None);
/// Asks once per run of the host, away from its threads.
pub fn check_once() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let _ = std::thread::Builder::new().name("miditar update".into()).spawn(|| {
            if let Ok(Some(n)) = look() {
                *FOUND.lock().unwrap_or_else(|e| e.into_inner()) = Some(n);
            }
        });
    });
}
pub fn found() -> Option<News> {
    FOUND.try_lock().ok()?.clone()
}
fn client(url: &str) -> ureq::Request {
    ureq::AgentBuilder::new().https_only(!url.starts_with("http://127.0.0.1:")).user_agent("Miditar").timeout_connect(Duration::from_secs(12)).timeout_read(Duration::from_secs(20)).build().get(url)
}
/// The newest build, or None when this is it.
pub fn look() -> Result<Option<News>, String> {
    Ok(read_note(&note())?.filter(|n| n.build > build()))
}
fn read_note(url: &str) -> Result<Option<News>, String> {
    let r = match client(url).call() {
        Ok(r) => r,
        // Nothing released yet.
        Err(ureq::Error::Status(404, _)) => return Ok(None),
        Err(_) => return Err("Could not reach GitHub. Check your internet.".into()),
    };
    let mut all = vec![];
    r.into_reader().take(64 << 10).read_to_end(&mut all).map_err(|_| "Could not reach GitHub. Check your internet.")?;
    Ok(serde_json::from_slice::<News>(&all).ok().and_then(News::sound))
}
/// Downloads next to `me`, checks it is the very file the note described, and puts it in the old one's place.
pub fn fetch(news: &News, me: &Path, tell: impl FnMut(f32)) -> Result<(), String> {
    get(&exe(news.build), news, me, tell)
}
fn get(url: &str, news: &News, me: &Path, mut tell: impl FnMut(f32)) -> Result<(), String> {
    let lost = "The download didn't make it. Check your internet.";
    let wrong = "The download wasn't what it should be. Nothing was changed.";
    let mut from = client(url).call().map_err(|_| lost)?.into_reader().take(news.size + 1);
    let mut all = Vec::with_capacity(news.size as usize);
    let mut buf = vec![0; 64 << 10];
    loop {
        let n = from.read(&mut buf).map_err(|_| lost)?;
        if n == 0 {
            break;
        }
        all.extend_from_slice(&buf[..n]);
        tell(all.len() as f32 / news.size as f32);
    }
    if all.len() as u64 != news.size || !sum(&all).eq_ignore_ascii_case(&news.sha256) || !all.starts_with(b"MZ") {
        return Err(wrong.into());
    }
    place(me, &all).map_err(|_| "Couldn't write to the Miditar folder.".into())
}
pub fn sum(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|b| format!("{b:02x}")).collect()
}
fn beside(at: &Path, what: &str) -> PathBuf {
    let mut name = at.file_name().unwrap_or_default().to_os_string();
    name.push(what);
    at.with_file_name(name)
}
/// Writes a file that may be in use. Windows will not overwrite a running one, but it lets it be renamed.
pub fn place(at: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let new = beside(at, ".new");
    std::fs::write(&new, bytes)?;
    if !at.exists() {
        return std::fs::rename(&new, at);
    }
    let old = (0..100).map(|i| beside(at, &format!(".old{i}"))).find(|p| !p.exists() || std::fs::remove_file(p).is_ok()).ok_or(std::io::ErrorKind::PermissionDenied)?;
    std::fs::rename(at, &old)?;
    if let Err(e) = std::fs::rename(&new, at) {
        std::fs::rename(&old, at)?;
        return Err(e);
    }
    let _ = std::fs::remove_file(&old);
    Ok(())
}
/// Clears away earlier builds that have been let go of.
pub fn tidy(at: &Path) {
    for i in 0..100 {
        let old = beside(at, &format!(".old{i}"));
        if old.exists() {
            let _ = std::fs::remove_file(old);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    fn serve(body: Vec<u8>) -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://127.0.0.1:{}/x", l.local_addr().unwrap().port());
        std::thread::spawn(move || {
            for s in l.incoming() {
                let mut s = s.unwrap();
                let _ = s.read(&mut [0; 4096]);
                let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = s.write_all(&body);
            }
        });
        at
    }
    fn news(of: &[u8]) -> News {
        News { build: 9, notes: vec!["hi".into()], size: of.len() as u64, sha256: sum(of) }
    }
    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("miditar-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("Miditar.exe"), b"MZ old").unwrap();
        d
    }
    #[test]
    fn a_new_build_takes_the_old_ones_place_even_while_it_is_open() {
        let new = [b"MZ new".to_vec(), vec![7; 300_000]].concat();
        let d = folder("good");
        let me = d.join("Miditar.exe");
        // Held the way Windows holds a loaded plugin: may be renamed, may not be written.
        use std::os::windows::fs::OpenOptionsExt;
        let held = std::fs::OpenOptions::new().read(true).share_mode(1 | 4).open(&me).unwrap();
        get(&serve(new.clone()), &news(&new), &me, |_| ()).unwrap();
        assert_eq!(std::fs::read(&me).unwrap(), new);
        drop(held);
        tidy(&me);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn a_tampered_build_changes_nothing() {
        let d = folder("bad");
        let me = d.join("Miditar.exe");
        for sent in [b"MZ evil".to_vec(), b"MZ much longer than it said".to_vec(), b"MZ".to_vec()] {
            assert!(get(&serve(sent), &news(b"MZ good"), &me, |_| ()).is_err());
        }
        assert_eq!(std::fs::read(&me).unwrap(), b"MZ old");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn the_note_is_read_and_rubbish_is_not() {
        let n = news(b"MZ good");
        let json = format!(r#"{{"build":9,"notes":["hi",""],"size":7,"sha256":"{}"}}"#, n.sha256);
        assert_eq!(read_note(&serve(json.into_bytes())), Ok(Some(n)));
        assert_eq!(read_note(&serve(b"<html>".to_vec())), Ok(None));
        assert_eq!(read_note(&serve(br#"{"build":9,"size":7,"sha256":"../x"}"#.to_vec())), Ok(None));
    }
}
