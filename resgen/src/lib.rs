//! Called from build.rs: puts the icon, the version and the manifest into the exe, and lists the languages.
//! It writes an object file with a resource section itself, so no resource compiler is needed.

use std::path::Path;

pub struct Info {
    pub name: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    /// Path of the .ico file.
    pub icon: &'static str,
}

pub fn build(info: &Info) {
    let out = std::env::var("OUT_DIR").expect("run by cargo");
    let out = Path::new(&out);
    let object = out.join("resources.o");
    std::fs::write(&object, object_file(&resources(info))).expect("resources");
    println!("cargo:rustc-link-arg-bins={}", object.display());
    println!("cargo:rerun-if-changed={}", info.icon);
    println!("cargo:rerun-if-changed=build.rs");

    // languages
    println!("cargo:rerun-if-changed=lang");
    let folder = std::env::current_dir().expect("folder").join("lang");
    let mut files: Vec<_> = std::fs::read_dir(folder).expect("lang").map(|f| f.expect("file").path()).filter(|p| p.extension().is_some_and(|e| e == "txt")).collect();
    files.sort();
    let list: String = files.iter().map(|p| format!("({:?}, include_str!({:?})),\n", p.file_stem().unwrap(), p)).collect();
    std::fs::write(out.join("lang.rs"), format!("&[\n{list}]")).expect("lang.rs");
}

struct Resource {
    kind: u32,
    id: u32,
    data: Vec<u8>,
}

fn resources(info: &Info) -> Vec<Resource> {
    let ico = std::fs::read(info.icon).expect("icon");
    let n = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let mut list = Vec::new();
    let mut group = ico[..6].to_vec();
    for i in 0..n {
        let e = &ico[6 + 16 * i..22 + 16 * i];
        let word = |at: usize| u32::from_le_bytes(e[at..at + 4].try_into().unwrap()) as usize;
        list.push(Resource { kind: 3, id: i as u32 + 1, data: ico[word(12)..word(12) + word(8)].to_vec() });
        group.extend(&e[..12]);
        group.extend((i as u16 + 1).to_le_bytes());
    }
    list.push(Resource { kind: 14, id: 32512, data: group });
    list.push(Resource { kind: 16, id: 1, data: version(info) });
    list.push(Resource { kind: 24, id: 1, data: manifest(info.name).into_bytes() });
    list
}

fn manifest(name: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" version="1.0.0.0" name="{name}"/>
  <dependency><dependentAssembly>
    <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
  </dependentAssembly></dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application><supportedOS Id="{{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}}"/></application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2, PerMonitor</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>
"#
    )
}

/// One block of VERSIONINFO: length, length of the value, kind, name, value, children.
fn block(name: &str, text: bool, value: &[u8], value_len: usize, children: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![0u8, 0];
    b.extend((value_len as u16).to_le_bytes());
    b.extend((text as u16).to_le_bytes());
    b.extend(utf16(name));
    pad(&mut b);
    b.extend(value);
    for c in children {
        pad(&mut b);
        b.extend(c);
    }
    let n = b.len() as u16;
    b[..2].copy_from_slice(&n.to_le_bytes());
    b
}

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(|c| c.to_le_bytes()).collect()
}

fn pad(b: &mut Vec<u8>) {
    while b.len() % 4 != 0 {
        b.push(0);
    }
}

fn version(info: &Info) -> Vec<u8> {
    let number = |part: &str| std::env::var(format!("CARGO_PKG_VERSION_{part}")).ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
    let (major, minor, patch) = (number("MAJOR"), number("MINOR"), number("PATCH"));
    let text = format!("{major}.{minor}.{patch}.0");
    let (high, low) = (major << 16 | minor, patch << 16);
    let fixed: Vec<u8> = [0xFEEF04BDu32, 0x10000, high, low, high, low, 0x3F, 0, 0x40004, 1, 0, 0, 0].iter().flat_map(|v| v.to_le_bytes()).collect();
    let file = format!("{}.exe", info.name);
    // FileDescription is the name that Task Manager shows
    let strings: Vec<Vec<u8>> = [("CompanyName", info.title), ("FileDescription", info.title), ("Comments", info.about), ("FileVersion", &text),
        ("InternalName", &file), ("OriginalFilename", &file), ("ProductName", info.title), ("ProductVersion", &text)]
        .iter().map(|(k, v)| block(k, true, &utf16(v), v.encode_utf16().count() + 1, &[])).collect();
    let table = block("040904B0", true, &[], 0, &strings);
    let translation = block("Translation", false, &[9, 4, 0xB0, 4], 4, &[]);
    block("VS_VERSION_INFO", false, &fixed, fixed.len(), &[
        block("StringFileInfo", true, &[], 0, &[table]),
        block("VarFileInfo", true, &[], 0, &[translation]),
    ])
}

/// An object file with the section .rsrc: three levels of folders (kind, number, language), then the data.
fn object_file(list: &[Resource]) -> Vec<u8> {
    let mut kinds: Vec<u32> = list.iter().map(|r| r.kind).collect();
    kinds.dedup();
    let folder = |n: usize| 16 + 8 * n;
    let numbers_at = folder(kinds.len());
    let languages_at = numbers_at + kinds.iter().map(|k| folder(list.iter().filter(|r| r.kind == *k).count())).sum::<usize>();
    let entries_at = languages_at + list.len() * folder(1);
    let data_at = entries_at + list.len() * 16;

    let mut b = Vec::new();
    let head = |b: &mut Vec<u8>, n: usize| {
        b.extend([0u8; 14]);
        b.extend((n as u16).to_le_bytes());
    };
    let line = |b: &mut Vec<u8>, id: u32, at: usize, is_folder: bool| {
        b.extend(id.to_le_bytes());
        b.extend((at as u32 | (is_folder as u32) << 31).to_le_bytes());
    };
    head(&mut b, kinds.len());
    let mut at = numbers_at;
    for k in &kinds {
        line(&mut b, *k, at, true);
        at += folder(list.iter().filter(|r| r.kind == *k).count());
    }
    let mut index = 0;
    for k in &kinds {
        let own: Vec<_> = list.iter().filter(|r| r.kind == *k).collect();
        head(&mut b, own.len());
        for r in own {
            line(&mut b, r.id, languages_at + index * folder(1), true);
            index += 1;
        }
    }
    for i in 0..list.len() {
        head(&mut b, 1);
        line(&mut b, 0x409, entries_at + i * 16, false);
    }
    let mut at = data_at;
    for r in list {
        for v in [at as u32, r.data.len() as u32, 0, 0] {
            b.extend(v.to_le_bytes());
        }
        at += r.data.len().next_multiple_of(8);
    }
    for r in list {
        b.extend(&r.data);
        b.resize(b.len().next_multiple_of(8), 0);
    }

    // the file: header, one section, its data, an address fix for every entry, one symbol, an empty string table
    let (section, fixes) = (60u32, 60 + b.len() as u32);
    let symbols = fixes + 10 * list.len() as u32;
    let mut f = Vec::new();
    f.extend(0x8664u16.to_le_bytes());
    f.extend(1u16.to_le_bytes());
    for v in [0u32, symbols, 1] {
        f.extend(v.to_le_bytes());
    }
    f.extend([0u8; 4]);
    f.extend(b".rsrc\0\0\0");
    for v in [0u32, 0, b.len() as u32, section, fixes, 0] {
        f.extend(v.to_le_bytes());
    }
    f.extend((list.len() as u16).to_le_bytes());
    f.extend(0u16.to_le_bytes());
    f.extend(0x4030_0040u32.to_le_bytes()); // data, aligned to 4, readable
    f.extend(&b);
    for i in 0..list.len() {
        f.extend(((entries_at + i * 16) as u32).to_le_bytes());
        f.extend(0u32.to_le_bytes());
        f.extend(3u16.to_le_bytes()); // address relative to the start of the image
    }
    f.extend(b".rsrc\0\0\0");
    f.extend(0u32.to_le_bytes());
    f.extend(1u16.to_le_bytes());
    f.extend(0u16.to_le_bytes());
    f.extend([3, 0]);
    f.extend(4u32.to_le_bytes());
    f
}
