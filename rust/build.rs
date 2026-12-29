//! Gives the exe its icon and version, and compiles FreeType 2.14.3, the version inside the Pillow that the Python app draws text with.
//! Other versions hint Geist and Poppins differently.

fn main() {
    let root = "vendor/freetype";
    let files = [
        "autofit/autofit", "base/ftbase", "base/ftbitmap", "base/ftdebug", "base/ftglyph", "base/ftinit", "base/ftmm",
        "base/ftsystem", "psnames/psnames", "raster/raster", "sfnt/sfnt", "smooth/smooth",
        "truetype/truetype",
    ];
    println!("cargo:rerun-if-changed=vendor");
    cc::Build::new()
        .files(files.map(|f| format!("{root}/src/{f}.c")))
        .file("vendor/shim.c")
        .include(format!("{root}/include"))
        .define("FT2_BUILD_LIBRARY", None)
        .opt_level(2)
        .warnings(false)
        .compile("coverglow_freetype");

    println!("cargo:rerun-if-changed=coverglow.rc");
    embed_resource::compile_for("coverglow.rc", ["Coverglow"], embed_resource::NONE)
        .manifest_required()
        .expect("the Windows SDK's rc.exe is needed for the icon");
    embed_resource::compile_for_tests("coverglow.rc", embed_resource::NONE)
        .manifest_required()
        .expect("the Windows SDK's rc.exe is needed for the icon");
}
