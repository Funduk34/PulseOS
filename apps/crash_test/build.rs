fn main() {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo::rustc-link-arg=-T{manifest_dir}/../desktop/linker.ld");
    println!("cargo::rerun-if-changed=../desktop/linker.ld");
}
