fn main() {
    // musl implements dlopen in libc. Some rust-std self-contained sysroots
    // omit the empty libdl archive that libloading still requests.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("musl") {
        let out = std::env::var("OUT_DIR").unwrap();
        std::fs::write(format!("{out}/libdl.a"), b"!<arch>\n").unwrap();
        println!("cargo:rustc-link-search=native={out}");
    }
}
