use akrilogos::{CompileMode, IncrementalCache, Project, Target};
use std::{fs, path::Path};

#[test]
fn plain_http_and_sockets_have_no_c_adapters_on_any_target() {
    let source = Path::new("tests/stdlib_http/codec.ak");
    for triple in [
        "x86_64-unknown-linux-gnu",
        "x86_64-unknown-linux-musl",
        "aarch64-unknown-linux-gnu",
        "aarch64-unknown-linux-musl",
        "x86_64-apple-darwin",
        "aarch64-apple-darwin",
        "x86_64-pc-windows-gnu",
    ] {
        let target = Target::parse(triple).unwrap();
        for file in [source, Path::new("tests/stdlib_net/main.ak")] {
            let project = Project::load_for_target(file, &[], None, target).unwrap();
            assert!(project.native_sources().next().is_none());
            assert!(project.native_headers().next().is_none());
            assert!(!project.has_c_imports());
            let ir = project.compile(CompileMode::Module).unwrap();
            assert!(!project.needs_libcurl(&ir));
            assert_eq!(project.needs_winsock(&ir), target.windows());
            if target.windows() {
                let executable = project.compile(CompileMode::Executable).unwrap();
                assert_eq!(project.needs_winsock(&executable), file != source);
            }
            for name in ["@ak_std_", "@ak_net_", "@curl_", "declare ccc "] {
                assert!(
                    !ir.contains(name),
                    "{file:?} with {triple} depends on {name}"
                );
            }
            assert_eq!(ir.contains("@WSAStartup("), target.windows());
            assert_eq!(ir.contains("@getaddrinfo("), !target.linux());
            assert_eq!(ir.contains("@recvmsg("), triple.ends_with("darwin"));
            assert_eq!(
                ir.contains("call ccc i32 (i32, i32, ...) @fcntl("),
                triple.ends_with("darwin")
            );
        }
    }
}

#[test]
fn https_callbacks_survive_incremental_compilation_and_curl_is_optional() {
    let dir = std::env::temp_dir().join(format!("ak-native-http-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("main.ak");
    let program = include_str!("stdlib_http_client/main.ak")
        .replace("PROTOCOL", "Http2")
        .replace("TEST_PORT", "443");
    let target = Target::parse("aarch64-apple-darwin").unwrap();
    for round in 0..2 {
        fs::write(&path, format!("// revision {round}\n{program}")).unwrap();
        let mut cache = IncrementalCache::open(Some(&dir), &path);
        let project = Project::load_for_target(&path, &[], Some(&mut cache), target).unwrap();
        let ir = project
            .compile_incremental(CompileMode::Executable, &mut cache)
            .unwrap();
        assert!(project.needs_libcurl(&ir));
        assert!(project.native_sources().next().is_none());
        assert!(!project.has_c_imports());
        assert!(ir.contains("call ccc i32 (i64, i32, ...) @curl_easy_setopt("));
        assert!(ir.contains("ptrtoint (ptr @ak."));
        assert!(ir == project.compile(CompileMode::Executable).unwrap());
        cache.save();
    }
    fs::write(
        &path,
        "use std::http::open_client;\nfn main() -> u32 { return 0; }",
    )
    .unwrap();
    let project = Project::load_for_target(&path, &[], None, target).unwrap();
    let ir = project.compile(CompileMode::Executable).unwrap();
    assert!(!project.needs_libcurl(&ir));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn system_varargs_and_network_internal_modules_are_private() {
    let diagnostics = akrilogos::compile_source(
        "extern \"system-vararg\" fn f(a: u64, b: u32) -> u32 effects(foreign);",
        CompileMode::Module,
    )
    .unwrap_err();
    assert!(diagnostics.items.iter().any(|d| d.code == "C002"));
    let root = std::env::temp_dir().join(format!("ak-private-http-{}.ak", std::process::id()));
    fs::write(
        &root,
        "use std::_http_fields::head_bytes;\nuse std::_socket::try_address;",
    )
    .unwrap();
    let diagnostics = Project::load(&root).unwrap().check();
    fs::remove_file(root).unwrap();
    assert_eq!(
        diagnostics
            .items
            .iter()
            .filter(|d| d.code == "N001" && d.message.contains("private"))
            .count(),
        2
    );
}
