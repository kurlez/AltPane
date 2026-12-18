use std::{env, io, path::PathBuf, process::Command};

fn main() {
    println!("cargo::rerun-if-changed=Cargo.toml");
    println!("cargo::rerun-if-changed=app.rc");
    println!("cargo::rerun-if-changed=../../src/AltPane/Assets/app.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    println!("cargo::rerun-if-env-changed=PATH");

    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let (compiler, include, options, resource) = match env::var("CARGO_CFG_TARGET_ENV").as_deref() {
        Ok("msvc") => ("rc.exe", "/i", &["/nologo", "/fo"][..], out.join("app.res")),
        Ok("gnu") if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64") => (
            "x86_64-w64-mingw32-windres",
            "-I",
            &["-O", "coff", "-o"][..],
            out.join("app.o"),
        ),
        _ => return,
    };
    let [major, minor, patch] = [
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH"),
    ]
    .map(|v| {
        v.parse::<u16>()
            .expect("Windows version components must fit in 16 bits")
    });
    std::fs::write(
        out.join("altpane-version.h"),
        format!(
            "#define ALTPANE_VERSION {major},{minor},{patch},0\n\
             #define ALTPANE_VERSION_STRING \"{}\"\n",
            env!("CARGO_PKG_VERSION")
        ),
    )
    .expect("Failed to generate Windows version resource header");
    match Command::new(compiler)
        .arg(include)
        .arg(&out)
        .args(options)
        .arg(&resource)
        .arg("app.rc")
        .status()
    {
        Ok(status) if status.success() => {
            println!("cargo::rustc-link-arg-bins={}", resource.display());
        }
        Err(err)
            if err.kind() == io::ErrorKind::NotFound
                && env::var("PROFILE").as_deref() != Ok("release") =>
        {
            println!(
                "cargo::warning={compiler} unavailable, skipping the executable icon and version"
            );
        }
        Ok(status) => panic!("{compiler} failed to compile app.rc ({status})"),
        Err(err) => panic!("Failed to run {compiler}: {err}"),
    }
}
