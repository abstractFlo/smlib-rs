// SPDX-License-Identifier: Apache-2.0
//! Compiles `source/SMLib` and `source/SM_API` with the release flags of usd-brep's own build
//! (its premake5.lua), and the C interface in `shim/` against them, and links all three as one
//! static library, so there is no link order between them to get right on any linker.
//!
//! Dependent build scripts get `DEP_SMLIB_SOURCE` (the `source/` folder) and `DEP_SMLIB_DEFINES`
//! (the defines below that change what the headers declare), to compile C++ of their own the same
//! way.
//!
//! With `SMLIB_SYS_STORE` set to a folder, the finished library is kept there and linked again
//! wherever nothing of it has changed (`build/library_store.rs`).

#[path = "build/library_store.rs"]
mod library_store;

use library_store::{hash_inputs, LibraryStore};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

struct Target {
    operating_system: String,
    msvc: bool,
    atomics: bool,
}

impl Target {
    fn from_cargo() -> Self {
        let variable = |name: &str| env::var(name).unwrap_or_default();
        Target {
            operating_system: variable("CARGO_CFG_TARGET_OS"),
            msvc: variable("CARGO_CFG_TARGET_ENV") == "msvc",
            atomics: variable("CARGO_CFG_TARGET_FEATURE").split(',').any(|feature| feature == "atomics"),
        }
    }

    fn is(&self, operating_system: &str) -> bool {
        self.operating_system == operating_system
    }

    /// Defines the library and the code calling it must agree on.
    fn shared_defines(&self) -> Vec<&'static str> {
        // SMLIB_STATIC: on Windows the headers otherwise export every class as from a DLL, which has each
        // file compile all their inline members and templates again, which took fifteen times as long as on Linux;
        // elsewhere the headers ignore it.
        let mut defines = vec!["NDEBUG", "NOMINMAX", "SM_GRAPHICS_CALLBACKS=1", "SMLIB_STATIC"];
        if self.msvc {
            // SM_API's file functions take TCHAR strings, wchar_t in usd-brep's Windows build
            defines.extend(["UNICODE", "_UNICODE"]);
        }
        if self.is("linux") {
            defines.push("_GLIBCXX_USE_CXX11_ABI=1");
        }
        defines
    }
}

/// Where the C++ lies.
struct Sources {
    smlib: PathBuf,
    sm_api: PathBuf,
    shim: PathBuf,
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"));
    let source = smlib_source(&manifest);
    let sources = Sources { smlib: source.join("SMLib"), sm_api: source.join("SM_API"), shim: manifest.join("shim") };
    let target = Target::from_cargo();
    let defines = target.shared_defines();

    match LibraryStore::from_environment() {
        Some(store) => {
            let scripts = [manifest.join("build.rs"), manifest.join("build")];
            let inputs = [&sources.smlib, &sources.sm_api, &sources.shim].into_iter().cloned().chain(scripts).collect();
            link_from_store(&store, inputs, &target, || build_library(&sources, &target, &defines));
        }
        None => build_library(&sources, &target, &defines),
    }
    if target.is("emscripten") {
        // Emscripten's own libc++ and libc++abi, built for WebAssembly exceptions as SMLib is
        println!("cargo:rustc-link-arg=-fwasm-exceptions");
        println!("cargo:rustc-link-lib=c++");
        println!("cargo:rustc-link-lib=c++abi");
    }

    println!("cargo:source={}", source.display());
    println!("cargo:defines={}", defines.join(";"));
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=build");
    for folder in [&sources.shim, &sources.smlib, &sources.sm_api] {
        println!("cargo:rerun-if-changed={}", folder.display());
    }
}

/// Links the library that the store keeps for these inputs, or builds it and has it kept.
fn link_from_store(store: &LibraryStore, inputs: Vec<PathBuf>, target: &Target, build: impl Fn()) {
    let output = PathBuf::from(env::var("OUT_DIR").expect("cargo sets OUT_DIR"));
    let file = if target.msvc { "smlib.lib" } else { "libsmlib.a" };
    let library = output.join(file);
    // the folders that differ between the three parts of the library, and the one define, stand in
    // this script, which is an input itself
    let compiler = base_build(target, &target.shared_defines()).get_compiler();
    let triple = env::var("TARGET").expect("cargo sets TARGET");
    let hash = hash_inputs(&compiler, &inputs);
    let name = format!("{triple}-{hash}-{file}");

    if store.fetch(&name, &library) {
        println!("cargo:rustc-link-lib=static=smlib");
        println!("cargo:rustc-link-search=native={}", output.display());
        link_cpp_library(target, &output);
        return;
    }
    build();
    // whoever saved a source meanwhile has a library of neither state
    if hash_inputs(&compiler, &inputs) != hash {
        return;
    }
    if let Err(error) = store.keep(&name, &library) {
        println!("cargo:warning=SMLib is built, but could not be kept for the next build: {error}");
    }
}

/// Links the C++ standard library of the target. Its name is cc's to know, which says it only along
/// with something that it compiles: here a file with nothing in it.
fn link_cpp_library(target: &Target, output: &Path) {
    if target.is("emscripten") {
        return;
    }
    let empty = output.join("cpp_library.cpp");
    fs::write(&empty, "").unwrap_or_else(|error| panic!("cannot write {}: {error}", empty.display()));
    cc::Build::new().cpp(true).cargo_warnings(false).file(empty).compile("smlib_cpp_library");
}

fn build_library(sources: &Sources, target: &Target, defines: &[&str]) {
    let smlib_include = sources.smlib.join("inc");
    let sm_api_include = sources.sm_api.join("inc");

    let mut smlib = base_build(target, defines);
    smlib.include(&smlib_include);
    if target.msvc {
        // usd-brep's premake5.lua sets this for SMLib on Windows only
        smlib.define("NL_DEBUG_CODE", None);
    }
    let mut objects = compile_sources(&mut smlib, &sources.smlib.join("src"));

    let mut sm_api = base_build(target, defines);
    sm_api.include(&sm_api_include).include(&smlib_include);
    objects.extend(compile_sources(&mut sm_api, &sources.sm_api.join("src")));

    let mut interface = base_build(target, defines);
    interface.include(&sources.shim).include(&sm_api_include).include(&smlib_include);
    objects.extend(interface.file(sources.shim.join("shim.cpp")).compile_intermediates());

    let mut library = cc::Build::new();
    library.cpp(true).objects(objects);
    if target.is("emscripten") {
        library.cpp_link_stdlib(None);
    }
    library.compile("smlib");
}

/// The SMLib sources: `source/` inside the crate in a published package, the repository's own
/// `source/` in a checkout.
fn smlib_source(manifest: &Path) -> PathBuf {
    let packaged = manifest.join("source");
    if packaged.join("SMLib").is_dir() {
        return packaged;
    }
    manifest.parent().expect("smlib-sys sits inside the repository").join("source")
}

fn base_build(target: &Target, defines: &[&str]) -> cc::Build {
    let mut build = cc::Build::new();
    build
        .cpp(true)
        .std("c++17")
        // the kernel stays fast in debug builds of whatever links it
        .opt_level(2)
        .warnings(false)
        .cargo_warnings(false);
    for define in defines {
        match define.split_once('=') {
            Some((name, value)) => build.define(name, value),
            None => build.define(define, None),
        };
    }
    if target.msvc {
        build
            .flag("/utf-8")
            .flag("/bigobj")
            .define("_CRT_SECURE_NO_WARNINGS", None)
            .define("_SCL_SECURE_NO_WARNINGS", None);
    } else {
        // as usd-brep builds for Linux aarch64, macOS and Android: no fused multiply-add, which gcc
        // and clang use where the target always has one (aarch64: Apple silicon, iOS, Android), so
        // every platform rounds as x86-64 and MSVC do; marginal geometry could take another branch
        build.flag("-w").flag("-ffp-contract=off");
    }
    if target.is("emscripten") {
        build.flag("-fwasm-exceptions");
        if target.atomics {
            build.flag("-pthread");
        }
    }
    build
}

fn compile_sources(build: &mut cc::Build, folder: &Path) -> Vec<PathBuf> {
    let mut sources: Vec<PathBuf> = fs::read_dir(folder)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", folder.display()))
        .map(|entry| entry.expect("a readable folder entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "cpp"))
        // the Windows DLL entry point and the precompiled header have no place in a static library;
        // SMLib sets up its thread-local storage on first use without them
        .filter(|path| !matches!(path.file_name().and_then(|name| name.to_str()), Some("SmDllMain.cpp" | "StdAfx.cpp")))
        .collect();
    sources.sort();
    build.files(&sources).compile_intermediates()
}
