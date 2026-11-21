//! Local-only parity check against a Python-built oracle pack:
//!   cargo run --release -p johjoh-pak --example parity -- <rom.nds> <oracle.pak> <oracle.manifest.json>
//! Prints only hashes and counts, never game data.
use std::io::{BufWriter, Read};

use sha2::{Digest, Sha256};

fn sha256(b: &[u8]) -> String {
    hex::encode(Sha256::digest(b))
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (rom, oracle_pak, oracle_manifest) = (&a[0], &a[1], &a[2]);
    let rom = johjoh_rom::inspect(std::path::Path::new(rom), &mut ()).expect("verify");
    println!("{}: {}", rom.identity.label, rom.sha1_short());
    let mut f = rom.open().unwrap();
    let fs = johjoh_rom::nitrofs::parse(&mut f, &rom.header, rom.length, rom.profile.nitrofs).unwrap();
    let s = fs.summary();
    println!("files {} overlays {} unnamed {} bytes {}", s.files, s.overlays, s.unnamed, s.bytes);
    let layout = johjoh_pak::plan(&fs.entries).unwrap();
    let mut out = BufWriter::new(Vec::with_capacity(layout.total_size as usize));
    johjoh_pak::write(&mut f, &layout, rom.profile.pak_build_id, &rom.sha1, &mut out, &mut |_, _| true).unwrap();
    let out = out.into_inner().unwrap();
    let mut oracle = Vec::new();
    std::fs::File::open(oracle_pak).unwrap().read_to_end(&mut oracle).unwrap();
    let manifest = johjoh_pak::manifest_json(&rom.sha1_hex(), &fs.entries);
    let om = std::fs::read(oracle_manifest).unwrap();
    println!("pak      rust {} oracle {} {}", sha256(&out), sha256(&oracle), if out == oracle { "MATCH" } else { "DIFFER" });
    println!("manifest rust {} oracle {} {}", sha256(manifest.as_bytes()), sha256(&om), if manifest.as_bytes() == om { "MATCH" } else { "DIFFER" });
    if out != oracle || manifest.as_bytes() != om {
        std::process::exit(1);
    }
}
