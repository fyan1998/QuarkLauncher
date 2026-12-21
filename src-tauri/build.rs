fn main() {
    println!("cargo:rerun-if-changed=../third_party/kuake_cli");
    println!("cargo:rerun-if-changed=../scripts/build-kuake.sh");
    println!("cargo:rerun-if-changed=../packaging/compile-kuake.sh");
    let status = std::process::Command::new("sh")
        .arg("../scripts/build-kuake.sh")
        .arg(std::env::var_os("TARGET").unwrap())
        .status()
        .expect("run scripts/build-kuake.sh");
    assert!(status.success(), "could not build the bundled kuake CLI");
    tauri_build::build()
}
