#![allow(dead_code)]
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
};
use wormhole_rs::Options;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}
pub fn cli(dir: &Path) -> Command {
    let mut cmd = Command::new(
        std::env::var_os("WORMHOLE_TEST_BIN")
            .unwrap_or_else(|| env!("CARGO_BIN_EXE_wormhole-rs").into()),
    );
    cmd.current_dir(dir)
        .env("HOME", dir)
        .env("USERPROFILE", dir)
        .env_remove("LLM_PROVIDER")
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env("OPENAI_BASE_URL", "http://127.0.0.1:1/v1")
        .env_remove("OPENAI_API_KEY")
        .env_remove("OPENAI_MODEL")
        .env_remove("WORMHOLE_PROVIDER_DEBUG")
        .env_remove("WORMHOLE_DEBUG_PROVIDER")
        .env_remove("WORMHOLE_AGENT_TIMEOUT")
        .env_remove("WORMHOLE_ENV_FILE");
    cmd
}
pub fn options(dir: &Path, name: &str) -> Options {
    let mut opts = Options::new(fixture(name), "es");
    opts.non_interactive = true;
    opts.output = Some(dir.join(name));
    opts
}
pub fn xml(file: &Path, part: &str) -> String {
    let mut z = ZipArchive::new(File::open(file).unwrap()).unwrap();
    let mut xml = String::new();
    z.by_name(part).unwrap().read_to_string(&mut xml).unwrap();
    xml
}
pub fn rewrite(src: &Path, dest: &Path, part: &str, content: &str) {
    let mut z = ZipArchive::new(File::open(src).unwrap()).unwrap();
    let mut out = ZipWriter::new(File::create(dest).unwrap());
    for i in 0..z.len() {
        let f = z.by_index(i).unwrap();
        if f.name() == part {
            out.start_file(part, SimpleFileOptions::default()).unwrap();
            out.write_all(content.as_bytes()).unwrap();
        } else {
            out.raw_copy_file(f).unwrap();
        }
    }
    out.finish().unwrap();
}
pub fn simple(dir: &Path) -> PathBuf {
    let path = dir.join("simple.docx");
    rewrite(
        &fixture("word.docx"),
        &path,
        "word/document.xml",
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>SRCHello</w:t></w:r></w:p></w:body></w:document>"#,
    );
    path
}
pub fn assert_unchanged(src: &Path, out: &Path, except: &[&str]) {
    let members = |path: &Path| {
        let mut archive = ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
        (0..archive.len())
            .map(|i| {
                let mut item = archive.by_index(i).unwrap();
                let mut bytes = Vec::new();
                if !except.contains(&item.name()) {
                    item.read_to_end(&mut bytes).unwrap();
                }
                (item.name().to_owned(), bytes)
            })
            .collect::<Vec<_>>()
    };
    let a = members(src);
    let b = members(out);
    assert_eq!(a.len(), b.len());
    for (a, b) in a.iter().zip(b.iter()) {
        assert!(a == b, "Unexpected change in {}", a.0)
    }
}
