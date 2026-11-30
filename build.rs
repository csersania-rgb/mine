use std::{env, path::PathBuf};
fn main() {
    println!("cargo:rustc-check-cfg=cfg(ngx)");
    println!("cargo:rerun-if-env-changed=MINE_NGX_SDK");
    println!("cargo:rerun-if-changed=src/render/gpu/ngx.cpp");
    if env::var("TARGET").as_deref() != Ok("x86_64-pc-windows-msvc") {
        return;
    }
    let Some(path) = env::var_os("MINE_NGX_SDK").map(PathBuf::from) else {
        return;
    };
    cc::Build::new()
        .cpp(true)
        .flag("/std:c++17")
        .include(path.join("include"))
        .file("src/render/gpu/ngx.cpp")
        .compile("mine_dlss");
    println!("cargo:rustc-cfg=ngx");
    println!(
        "cargo:rustc-link-search=native={}",
        path.join("lib/Windows_x86_64/x64").display()
    );
    for lib in [
        "nvsdk_ngx_d",
        "d3d11",
        "dxgi",
        "opengl32",
        "advapi32",
        "shell32",
        "ole32",
        "oleaut32",
        "wintrust",
        "crypt32",
        "version",
        "shlwapi",
        "gdi32",
        "user32",
    ] {
        println!("cargo:rustc-link-lib={lib}");
    }
}
