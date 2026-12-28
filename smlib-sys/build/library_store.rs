// SPDX-License-Identifier: Apache-2.0
//! Keeps the finished library in a folder outside cargo's own, so that every profile and every
//! checkout links it instead of compiling the same C++ again. `SMLIB_SYS_STORE` names the folder;
//! without it nothing is kept.
//!
//! A library is named by a hash of all that it is made of. A change therefore never meets an old
//! one, and the folder can be deleted at any time.

use std::collections::hash_map::DefaultHasher;
use std::env;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{self, Command};

const STORE_VARIABLE: &str = "SMLIB_SYS_STORE";

/// What compilers read from the environment by themselves, beside what cc hands them as arguments.
const COMPILER_VARIABLES: [&str; 7] =
    ["CPATH", "CPLUS_INCLUDE_PATH", "SDKROOT", "INCLUDE", "CL", "_CL_", "EMCC_CFLAGS"];

pub struct LibraryStore {
    folder: PathBuf,
}

impl LibraryStore {
    pub fn from_environment() -> Option<Self> {
        println!("cargo:rerun-if-env-changed={STORE_VARIABLE}");
        let folder = env::var_os(STORE_VARIABLE).filter(|folder| !folder.is_empty())?;
        for variable in COMPILER_VARIABLES {
            println!("cargo:rerun-if-env-changed={variable}");
        }
        Some(LibraryStore { folder: folder.into() })
    }

    /// Puts the library of that name at `library`; false when it is not kept here.
    pub fn fetch(&self, name: &str, library: &Path) -> bool {
        link_or_copy(&self.folder.join(name), library).is_ok()
    }

    /// Two builds may keep the same library at once: it gets its name only when it is complete.
    pub fn keep(&self, name: &str, library: &Path) -> io::Result<()> {
        fs::create_dir_all(&self.folder)?;
        let unfinished = self.folder.join(format!("{name}.unfinished-{}", process::id()));
        let kept = link_or_copy(library, &unfinished)
            .and_then(|()| write_to_disk(&unfinished))
            .and_then(|()| fs::rename(&unfinished, self.folder.join(name)));
        if kept.is_err() {
            let _ = fs::remove_file(&unfinished);
        }
        kept
    }
}

/// A hash of the compiler, its version and flags, and of all files in `inputs`: files, or folders
/// with all that is in them. Each is named from its own parent on, so that a second checkout gets
/// the same hash. The hash may differ between versions of Rust, which costs one more build.
pub fn hash_inputs(compiler: &cc::Tool, inputs: &[PathBuf]) -> String {
    let mut hasher = DefaultHasher::new();
    read_version(compiler).hash(&mut hasher);
    // as it is started: `CXX` may hold a program around the compiler, and flags, which path() and
    // args() leave out
    let command = compiler.to_command();
    command.get_program().hash(&mut hasher);
    for argument in command.get_args() {
        argument.hash(&mut hasher);
    }
    for (name, value) in compiler.get_envs() {
        // the search path says nothing about the result, and differs from shell to shell
        if !name.eq_ignore_ascii_case("PATH") {
            (name, value).hash(&mut hasher);
        }
    }
    for variable in COMPILER_VARIABLES {
        env::var_os(variable).hash(&mut hasher);
    }
    for input in inputs {
        let parent = input.parent().expect("an input lies in a folder");
        for file in list_files(input) {
            file.strip_prefix(parent).expect("a file below its input").hash(&mut hasher);
            // a file that cannot be read, such as an editor's lock, is the compiler's to complain about
            fs::read(&file).ok().hash(&mut hasher);
        }
    }
    format!("{:016x}", hasher.finish())
}

fn read_version(compiler: &cc::Tool) -> Vec<u8> {
    let mut command = if compiler.is_like_msvc() && !compiler.is_like_clang_cl() {
        // cl.exe has no option for it: it says its version when it is started with nothing to do
        let mut command = Command::new(compiler.path());
        command.envs(compiler.get_envs());
        command
    } else {
        let mut command = compiler.to_command();
        command.arg("--version");
        command
    };
    let output = command
        .output()
        .unwrap_or_else(|error| panic!("cannot run {}: {error}", compiler.path().display()));
    [output.stdout, output.stderr].concat()
}

fn list_files(path: &Path) -> Vec<PathBuf> {
    if !path.is_dir() {
        return vec![path.to_path_buf()];
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
        .map(|entry| entry.expect("a readable folder entry").path())
        .collect();
    entries.sort();
    entries.iter().flat_map(|entry| list_files(entry)).collect()
}

/// A link takes no space, but does not reach another disk.
fn link_or_copy(from: &Path, to: &Path) -> io::Result<()> {
    // never written through: `to` may be a link to a library that is kept
    match fs::remove_file(to) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    fs::hard_link(from, to).or_else(|_| fs::copy(from, to).map(|_| ()))
}

/// Else a computer that goes down may be left with the name of a library and nothing in it.
fn write_to_disk(file: &Path) -> io::Result<()> {
    // Windows writes only what is open for writing
    fs::OpenOptions::new().write(true).open(file)?.sync_all()
}
