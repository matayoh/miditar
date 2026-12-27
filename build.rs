use std::path::{Path, PathBuf};

/// Gives the exe its icon, its build number and, for a release, the plugin it installs.
fn main() {
    for v in ["MIDITAR_BUILD", "MIDITAR_PLUGIN"] {
        println!("cargo:rerun-if-env-changed={v}");
    }
    println!("cargo:rerun-if-changed=icon");
    let to = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let build = std::env::var("MIDITAR_BUILD").unwrap_or_default();
    println!("cargo:rustc-env=MIDITAR_BUILD={}", build.parse::<u32>().unwrap_or(0));
    // Empty when the exe is built on its own. It then says so instead of installing nothing.
    let plugin = std::env::var("MIDITAR_PLUGIN").ok().filter(|p| !p.is_empty()).map(|p| {
        println!("cargo:rerun-if-changed={p}");
        std::fs::read(&p).unwrap_or_else(|e| panic!("{p}: {e}"))
    });
    std::fs::write(to.join("plugin.bin"), plugin.unwrap_or_default()).unwrap();
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") && Path::new("icon/icon.ico").exists() {
        let res = to.join("icon.res");
        std::fs::write(&res, resource(Path::new("icon/icon.ico"))).unwrap();
        println!("cargo:rustc-link-arg-bins={}", res.display());
    }
}
/// The .ico as a compiled Windows resource, which the linker takes as it is.
fn resource(ico: &Path) -> Vec<u8> {
    let ico = std::fs::read(ico).unwrap();
    let small = |at: usize| u16::from_le_bytes([ico[at], ico[at + 1]]);
    let big = |at: usize| u32::from_le_bytes(ico[at..at + 4].try_into().unwrap()) as usize;
    let mut out = vec![];
    let mut put = |kind: u16, id: u16, data: &[u8]| {
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(32u32.to_le_bytes());
        for v in [0xFFFF, kind, 0xFFFF, id, 0, 0, 0x1030, 0x0409, 0, 0, 0, 0] {
            out.extend(v.to_le_bytes());
        }
        out.extend(data);
        while out.len() % 4 != 0 {
            out.push(0);
        }
    };
    put(0, 0, &[]);
    // The group lists the pictures by number instead of by where they sit in the file.
    let mut group = ico[..6].to_vec();
    for i in 0..small(4) {
        let e = 6 + 16 * i as usize;
        let (size, from) = (big(e + 8), big(e + 12));
        put(3, i + 1, &ico[from..from + size]);
        group.extend(&ico[e..e + 12]);
        group.extend((i + 1).to_le_bytes());
    }
    put(14, 1, &group);
    out
}
