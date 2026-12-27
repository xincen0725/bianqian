// 资源编译：把 assets/app.rc（图标 + 版本信息）编成 .lib/.o 并链接进 exe。
// 没有可用的资源编译器时静默跳过，不阻断正常构建。
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let rc = manifest.join("assets").join("app.rc");
    let ico = manifest.join("assets").join("app.ico");
    println!("cargo:rerun-if-changed={}", rc.display());
    println!("cargo:rerun-if-changed={}", ico.display());
    if !rc.exists() || !ico.exists() {
        return;
    }
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }
    let out_obj = out_dir.join("app.res.o");

    // 1) GNU windres（mingw 工具链）
    if try_windres(&rc, &out_obj, &manifest) {
        println!("cargo:rustc-link-arg={}", out_obj.display());
        return;
    }
    // 2) llvm-rc（只产出 .res，需要再交给 link 作为资源，这里简单跳过）
    // 3) rc.exe 同样需要额外步骤，保持静默跳过
}

fn try_windres(rc: &std::path::Path, out_obj: &std::path::Path, manifest: &std::path::Path) -> bool {
    let candidates = ["windres", r"C:\msys64\mingw64\bin\windres.exe"];
    for exe in candidates {
        let out = Command::new(exe)
            .current_dir(manifest)
            .arg("--input-format=rc")
            .arg("--output-format=coff")
            .arg("-i")
            .arg(rc)
            .arg("-o")
            .arg(out_obj)
            .output();
        match out {
            Ok(o) if o.status.success() => return true,
            Ok(o) => {
                // 编译失败不阻断构建，只在 stderr 留痕
                eprintln!("windres 失败（{}）: {}", exe, String::from_utf8_lossy(&o.stderr));
                return false;
            }
            Err(_) => continue,
        }
    }
    false
}
