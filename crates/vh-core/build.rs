fn main() {
    println!("cargo:rustc-check-cfg=cfg(vh_has_libsecret)");
    println!("cargo:rerun-if-changed=src/libsecret_shim.c");
    println!("cargo:rerun-if-env-changed=PKG_CONFIG_PATH");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "linux" {
        return;
    }

    let Ok(probe_includes) = pkg_config::Config::new()
        .cargo_metadata(false)
        .probe("libsecret-1")
    else {
        return;
    };

    let mut build = cc::Build::new();
    build.file("src/libsecret_shim.c");
    build.warnings(false);
    for inc in &probe_includes.include_paths {
        build.include(inc);
    }
    build.compile("vh_libsecret_shim");

    // Emit -lsecret-1 -lgio-2.0 -lgobject-2.0 -lglib-2.0 AFTER libvh_libsecret_shim.a
    if pkg_config::Config::new().probe("libsecret-1").is_ok() {
        println!("cargo:rustc-cfg=vh_has_libsecret");
    }
}
