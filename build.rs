fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=vendor");
    // cubiomes (seed map): plain C, built with whatever C compiler the target uses (MSVC, gcc, clang).
    let mut cc = cc::Build::new();
    cc.include("vendor")
        .include("vendor/cubiomes")
        .file("vendor/lb_seed.c")
        .opt_level(3)
        .warnings(false);
    for f in ["noise", "biomes", "layers", "biomenoise", "generator", "finders", "util"] {
        cc.file(format!("vendor/cubiomes/{f}.c"));
    }
    if cc.get_compiler().is_like_msvc() {
        cc.define("_CRT_SECURE_NO_WARNINGS", None);
    }
    cc.compile("lbcubiomes");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.compile().expect("failed to embed Windows icon");
    }
}
