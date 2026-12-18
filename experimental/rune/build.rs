use std::{env, io, path::PathBuf, process::Command};

fn main() {
    println!("cargo::rerun-if-changed=app.rc");
    println!("cargo::rerun-if-changed=../../src/AltPane/Assets/app.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    println!("cargo::rerun-if-env-changed=PATH");

    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let (compiler, options, resource) = match env::var("CARGO_CFG_TARGET_ENV").as_deref() {
        Ok("msvc") => ("rc.exe", &["/nologo", "/fo"][..], out.join("app.res")),
        Ok("gnu") if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64") => (
            "x86_64-w64-mingw32-windres",
            &["-O", "coff", "-o"][..],
            out.join("app.o"),
        ),
        _ => return,
    };
    match Command::new(compiler)
        .args(options)
        .arg(&resource)
        .arg("app.rc")
        .status()
    {
        Ok(status) if status.success() => {
            println!("cargo::rustc-link-arg-bins={}", resource.display());
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            println!("cargo::warning={compiler} unavailable, skipping the executable icon");
        }
        Ok(status) => panic!("{compiler} failed to compile app.rc ({status})"),
        Err(err) => panic!("Failed to run {compiler}: {err}"),
    }
}
