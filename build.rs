use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=packaging/windows/aksharam.rc");
    println!("cargo:rerun-if-changed=assets/icons/aksharam.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR missing"));
    let ico_abs = fs::canonicalize("assets/icons/aksharam.ico")
        .expect("assets/icons/aksharam.ico missing");
    // Strip Windows extended-length UNC prefix (`\\?\`) and use forward slashes for rc/windres.
    let ico_clean = ico_abs
        .to_string_lossy()
        .strip_prefix(r"\\?\")
        .map(str::to_string)
        .unwrap_or_else(|| ico_abs.to_string_lossy().into_owned())
        .replace('\\', "/");

    let rc_path = out_dir.join("aksharam.rc");
    fs::write(&rc_path, format!("1 ICON \"{ico_clean}\"\n"))
        .expect("failed to write generated aksharam.rc");

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "msvc" {
        let res_path = out_dir.join("aksharam.res");
        let compiled = try_run("rc", &["/nologo", "/fo", res_path.to_str().unwrap(), rc_path.to_str().unwrap()])
            || try_run("llvm-rc", &["/fo", res_path.to_str().unwrap(), rc_path.to_str().unwrap()]);
        if compiled && res_path.exists() {
            println!("cargo:rustc-link-arg-bins={}", res_path.display());
        } else {
            println!("cargo:warning=Windows resource compiler (rc/llvm-rc) not found; .exe will use default icon");
        }
    } else {
        let obj_path = out_dir.join("aksharam_rc.o");
        let compiled = try_run(
            "x86_64-w64-mingw32-windres",
            &[rc_path.to_str().unwrap(), "-O", "coff", "-o", obj_path.to_str().unwrap()],
        ) || try_run(
            "windres",
            &[rc_path.to_str().unwrap(), "-O", "coff", "-o", obj_path.to_str().unwrap()],
        );
        if compiled && obj_path.exists() {
            println!("cargo:rustc-link-arg-bins={}", obj_path.display());
        } else {
            println!("cargo:warning=windres not found; .exe will use default icon");
        }
    }
}

fn try_run(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .status()
        .is_ok_and(|s| s.success())
}
