use std::{
    collections::BTreeSet,
    env,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    thread,
};

#[path = "src/native_adapter.rs"]
mod native_adapter;

use native_adapter::{adapter_clang, fingerprint, Fingerprint, COMPILER_ENV};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/native_adapter.rs");
    println!("cargo:rerun-if-env-changed=PATH");
    for name in COMPILER_ENV {
        println!("cargo:rerun-if-env-changed={name}");
    }

    let adapters = ["io", "http", "math", "thread"];
    for adapter in adapters {
        println!("cargo:rerun-if-changed=stdlib/{adapter}.c");
    }

    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let target = env::var("TARGET").unwrap();
    let mut generated = String::from("&[\n");
    if target == "x86_64-unknown-linux-gnu" && env::var("HOST").unwrap() == target {
        let directory = out.join("native-adapters");
        fs::create_dir_all(&directory).unwrap();
        let entries = thread::scope(|scope| {
            let jobs = adapters.map(|adapter| {
                let directory = &directory;
                scope.spawn(move || build_adapter(directory, adapter))
            });
            jobs.map(|job| job.join().unwrap())
        });
        let mut dependencies = BTreeSet::new();
        for (objects, paths) in entries {
            dependencies.extend(paths);
            for object in objects {
                generated.push_str(&object);
            }
        }
        for path in dependencies {
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }
    generated.push_str("]\n");
    fs::write(out.join("native_adapters.rs"), generated).unwrap();
}

fn build_adapter(directory: &Path, adapter: &str) -> (Vec<String>, BTreeSet<PathBuf>) {
    let source = format!("std-{adapter}.c");
    fs::copy(format!("stdlib/{adapter}.c"), directory.join(&source)).unwrap();
    let mut dependencies = BTreeSet::new();
    let mut objects = Vec::new();

    // A project importing std::thread passes -pthread to every C input.
    let variants: &[bool] = if adapter == "thread" {
        &[true]
    } else {
        &[false, true]
    };
    for (release, pthread) in [false, true]
        .into_iter()
        .flat_map(|release| variants.iter().map(move |&pthread| (release, pthread)))
    {
        let Some(Fingerprint(key)) = fingerprint(directory, &source, release, pthread, |path| {
            dependencies.insert(path.to_owned());
        }) else {
            continue;
        };
        let object = format!("std-{adapter}-{release}-{pthread}.o");
        let result = adapter_clang(directory, release, pthread)
            .args(["-c", &source, "-o", &object])
            .output();
        if result.is_ok_and(|output| output.status.success() && output.stderr.is_empty()) {
            let mut entry = String::new();
            writeln!(
                entry,
                "    ({source:?}, {release}, {pthread}, Fingerprint({key}), include_bytes!(\"native-adapters/{object}\")),"
            )
            .unwrap();
            objects.push(entry);
        }
    }
    (objects, dependencies)
}
