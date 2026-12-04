use std::{env, path::PathBuf};
fn main() {
    println!("cargo:rustc-check-cfg=cfg(ffx)");
    println!("cargo:rerun-if-env-changed=MINE_NGX_SDK");
    println!("cargo:rerun-if-changed=src/render/gpu/ngx.cpp");
    if env::var("TARGET").as_deref() != Ok("x86_64-pc-windows-msvc") {
        return;
    }
    println!("cargo:rerun-if-changed=src/render/gpu/fsr_dx12.cpp");
    println!("cargo:rerun-if-changed=src/render/vendor/fidelityfx");
    cc::Build::new()
        .cpp(true)
        .flag("/std:c++17")
        .file("src/render/gpu/fsr_dx12.cpp")
        .compile("mine_fsr");
    println!("cargo:rustc-cfg=ffx");
    for lib in ["d3d12", "dxgi", "opengl32"] {
        println!("cargo:rustc-link-lib={lib}");
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let profile = out.ancestors().nth(3).unwrap();
    std::fs::copy(
        "src/render/vendor/fidelityfx/amd_fidelityfx_dx12.dll",
        profile.join("amd_fidelityfx_dx12.dll"),
    )
    .unwrap();
    let ngx = PathBuf::from("src/render/vendor/ngx");
    println!("cargo:rerun-if-changed=src/render/vendor/ngx");
    for (source, name) in [
        ("nvngx_dlss.dll", "nvngx_dlss.dll"),
        ("LICENSE.txt", "NVIDIA-LICENSE.txt"),
    ] {
        std::fs::copy(ngx.join(source), profile.join(name)).expect("package NVIDIA runtime");
    }
    std::fs::copy(
        "src/render/vendor/fidelityfx/LICENSE.txt",
        profile.join("FidelityFX-LICENSE.txt"),
    )
    .unwrap();
    let Some(path) = env::var_os("MINE_NGX_SDK").map(PathBuf::from) else {
        std::fs::copy(ngx.join("mine_ngx.dll"), profile.join("mine_ngx.dll"))
            .expect("package NGX bridge");
        return;
    };
    // Build the optional NGX module alongside the standard game executable.
    let compiler = cc::Build::new().cpp(true).get_compiler();
    let source =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("src/render/gpu/ngx.cpp");
    let status = compiler
        .to_command()
        .current_dir(&out)
        .args(["/LD", "/O2", "/MD", "/EHsc", "/std:c++17"])
        .arg(format!("/I{}", path.join("include").display()))
        .arg(source)
        .arg("/link")
        .arg(format!("/OUT:{}", profile.join("mine_ngx.dll").display()))
        .arg(format!(
            "/LIBPATH:{}",
            path.join("lib/Windows_x86_64/x64").display()
        ))
        .args([
            "nvsdk_ngx_d.lib",
            "d3d11.lib",
            "dxgi.lib",
            "opengl32.lib",
            "advapi32.lib",
            "shell32.lib",
            "ole32.lib",
            "oleaut32.lib",
            "wintrust.lib",
            "crypt32.lib",
            "version.lib",
            "shlwapi.lib",
            "gdi32.lib",
            "user32.lib",
        ])
        .status()
        .expect("compile NGX module");
    assert!(status.success(), "NGX module link failed");
}
