use std::{
    collections::BTreeSet,
    env,
    fmt::Write,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    thread,
};

#[path = "src/native_adapter.rs"]
mod native_adapter;

use native_adapter::{adapter_clang, fingerprint, Fingerprint, COMPILER_ENV};

fn main() {
    let mut compiler = DefaultHasher::new();
    env::var("TARGET").unwrap().hash(&mut compiler);
    hash_sources(Path::new("src"), &["rs", "ll"], &mut compiler);
    hash_sources(Path::new("stdlib"), &["ak", "c", "h"], &mut compiler);
    fs::read("Cargo.lock").unwrap().hash(&mut compiler);
    println!("cargo:rerun-if-changed=Cargo.lock");
    println!(
        "cargo:rustc-env=AK_COMPILER_FINGERPRINT={:016x}",
        compiler.finish()
    );

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/native_adapter.rs");
    println!("cargo:rerun-if-env-changed=PATH");
    for name in COMPILER_ENV {
        println!("cargo:rerun-if-env-changed={name}");
    }

    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let target = env::var("TARGET").unwrap();
    let mut generated = String::from("&[\n");
    if target == "x86_64-unknown-linux-gnu" && env::var("HOST").unwrap() == target {
        let directory = out.join("native-adapters");
        fs::create_dir_all(&directory).unwrap();
        fs::copy("stdlib/net.h", directory.join("net.h")).unwrap();
        fs::copy("stdlib/http.h", directory.join("http.h")).unwrap();
        let entries = thread::scope(|scope| {
            let jobs = [
                ("runtime", "std-runtime.c"),
                ("http", "std-http.c"),
                ("http_client", "std-http-client.c"),
                ("net", "std-net.c"),
                ("crypto", "std-crypto.c"),
                ("compress", "std-compress.c"),
                ("math", "std-math.c"),
                ("thread", "std-thread.c"),
                ("task", "std-task.c"),
            ]
            .map(|(adapter, source)| {
                let directory = &directory;
                scope.spawn(move || build_adapter(directory, adapter, source))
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

fn build_adapter(
    directory: &Path,
    adapter: &str,
    source: &str,
) -> (Vec<String>, BTreeSet<PathBuf>) {
    fs::copy(format!("stdlib/{adapter}.c"), directory.join(source)).unwrap();
    let mut dependencies = BTreeSet::new();
    let mut objects = Vec::new();

    // Thread and HTTP client support pass -pthread to every C input.
    let variants: &[bool] = if matches!(adapter, "thread" | "http_client") {
        &[true]
    } else {
        &[false, true]
    };
    for (release, pthread) in [false, true]
        .into_iter()
        .flat_map(|release| variants.iter().map(move |&pthread| (release, pthread)))
    {
        let Some(Fingerprint(key)) = fingerprint(directory, source, release, pthread, |path| {
            dependencies.insert(path.to_owned());
        }) else {
            continue;
        };
        let object = format!("{}-{release}-{pthread}.o", source.trim_end_matches(".c"));
        let result = adapter_clang(directory, release, pthread)
            .args(["-c", source, "-o", &object])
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

fn hash_sources(directory: &Path, extensions: &[&str], digest: &mut DefaultHasher) {
    println!("cargo:rerun-if-changed={}", directory.display());
    let mut paths = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect::<Vec<_>>();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            hash_sources(&path, extensions, digest);
        } else if path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extensions.contains(&extension))
        {
            path.hash(digest);
            fs::read(path).unwrap().hash(digest);
        }
    }
}
