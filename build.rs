use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=packaging/windows/aksharam.rc");
    println!("cargo:rerun-if-changed=packaging/windows/aksharam.manifest");
    println!("cargo:rerun-if-changed=assets/icons/aksharam.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR missing"));
    let ico_clean = normalize_rc_path(Path::new("assets/icons/aksharam.ico"));
    let manifest_clean = normalize_rc_path(Path::new("packaging/windows/aksharam.manifest"));

    let pkg_version = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".to_string());
    let pkg_major = env::var("CARGO_PKG_VERSION_MAJOR").unwrap_or_else(|_| "0".to_string());
    let pkg_minor = env::var("CARGO_PKG_VERSION_MINOR").unwrap_or_else(|_| "0".to_string());
    let pkg_patch = env::var("CARGO_PKG_VERSION_PATCH").unwrap_or_else(|_| "0".to_string());
    let pkg_desc = env::var("CARGO_PKG_DESCRIPTION")
        .unwrap_or_else(|_| "Aksharam Text Editor".to_string());

    let rc_content = format!(
        r#"1 ICON "{ico_clean}"
1 24 "{manifest_clean}"

1 VERSIONINFO
FILEVERSION {pkg_major},{pkg_minor},{pkg_patch},0
PRODUCTVERSION {pkg_major},{pkg_minor},{pkg_patch},0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x00040004L
FILETYPE 0x00000001L
FILESUBTYPE 0x0L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "Aksharam\0"
      VALUE "FileDescription", "{desc}\0"
      VALUE "FileVersion", "{pkg_version}\0"
      VALUE "InternalName", "aksharam\0"
      VALUE "LegalCopyright", "MIT License\0"
      VALUE "OriginalFilename", "aksharam.exe\0"
      VALUE "ProductName", "Aksharam\0"
      VALUE "ProductVersion", "{pkg_version}\0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0409, 1200
  END
END
"#,
        desc = escape_rc_string(&pkg_desc),
    );

    let rc_path = out_dir.join("aksharam.rc");
    fs::write(&rc_path, rc_content).expect("failed to write generated aksharam.rc");

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "msvc" {
        let res_path = out_dir.join("aksharam.res");
        let compiled = try_run(
            "rc",
            &[
                "/nologo",
                "/fo",
                res_path.to_str().unwrap(),
                rc_path.to_str().unwrap(),
            ],
        ) || try_run(
            "llvm-rc",
            &["/fo", res_path.to_str().unwrap(), rc_path.to_str().unwrap()],
        );
        if compiled && res_path.exists() {
            println!("cargo:rustc-link-arg-bins={}", res_path.display());
        } else {
            println!(
                "cargo:warning=Windows resource compiler (rc/llvm-rc) not found; .exe will use default icon and manifest"
            );
        }
    } else {
        let obj_path = out_dir.join("aksharam_rc.o");
        let compiled = try_run(
            "x86_64-w64-mingw32-windres",
            &[
                rc_path.to_str().unwrap(),
                "-O",
                "coff",
                "-o",
                obj_path.to_str().unwrap(),
            ],
        ) || try_run(
            "windres",
            &[
                rc_path.to_str().unwrap(),
                "-O",
                "coff",
                "-o",
                obj_path.to_str().unwrap(),
            ],
        );
        if compiled && obj_path.exists() {
            println!("cargo:rustc-link-arg-bins={}", obj_path.display());
        } else {
            println!(
                "cargo:warning=windres not found; .exe will use default icon and manifest"
            );
        }
    }
}

fn normalize_rc_path(path: &Path) -> String {
    let abs = fs::canonicalize(path)
        .unwrap_or_else(|e| panic!("{} missing: {e}", path.display()));
    // Strip Windows extended-length UNC prefix (`\\?\`) and use forward slashes for rc/windres.
    abs.to_string_lossy()
        .strip_prefix(r"\\?\")
        .map(str::to_string)
        .unwrap_or_else(|| abs.to_string_lossy().into_owned())
        .replace('\\', "/")
}

fn escape_rc_string(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\"\"")
}

fn try_run(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .status()
        .is_ok_and(|s| s.success())
}
