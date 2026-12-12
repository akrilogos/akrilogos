use akrilogos::{CompileMode, IncrementalCache, Project, Target};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

struct Workspace(PathBuf);

impl Workspace {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ak-native-{name}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    fn build(&self, name: &str, release: bool) -> PathBuf {
        let program = self
            .0
            .join(format!("program{}", std::env::consts::EXE_SUFFIX));
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ak"));
        cmd.arg("build").arg(fixture(name)).arg("-o").arg(&program);
        if release {
            cmd.arg("--release");
        }
        let build = cmd.output().unwrap();
        assert!(build.status.success(), "{build:?}");
        #[cfg(target_os = "linux")]
        {
            let bytes = fs::read(&program).unwrap();
            assert_eq!(&bytes[..4], b"\x7fELF");
            // All supported Linux targets are ELF64 little endian. Reject
            // both PT_INTERP and PT_DYNAMIC, even when readelf isn't installed.
            let off = u64::from_le_bytes(bytes[32..40].try_into().unwrap()) as usize;
            let stride = u16::from_le_bytes(bytes[54..56].try_into().unwrap()) as usize;
            let count = u16::from_le_bytes(bytes[56..58].try_into().unwrap()) as usize;
            for i in 0..count {
                let start = off + i * stride;
                let ty = u32::from_le_bytes(bytes[start..start + 4].try_into().unwrap());
                assert!(!matches!(ty, 2 | 3), "{name} has a dynamic dependency");
            }
        }
        program
    }
}

#[cfg(target_os = "linux")]
#[test]
fn failed_flush_keeps_pending_bytes_and_return_status() {
    use std::{
        io::{ErrorKind, Read, Write},
        os::{fd::OwnedFd, unix::net::UnixStream},
        process::Stdio,
    };

    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let work = Workspace::new("retry");
    for release in [false, true] {
        let (mut reader, mut writer) = UnixStream::pair().unwrap();
        writer.set_nonblocking(true).unwrap();
        let mut queued = 0;
        loop {
            match writer.write(&[0; 8192]) {
                Ok(0) => panic!("socket closed"),
                Ok(n) => queued += n,
                Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                Err(err) => panic!("{err}"),
            }
        }
        let mut child = Command::new(work.build("retry", release))
            .stdin(Stdio::piped())
            .stdout(OwnedFd::from(writer))
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut signal = [0; 8];
        child
            .stderr
            .take()
            .unwrap()
            .read_exact(&mut signal)
            .unwrap();
        assert_eq!(&signal, b"blocked\n");
        reader.read_exact(&mut vec![0; queued]).unwrap();
        child.stdin.take().unwrap().write_all(&[1]).unwrap();
        let mut output = vec![];
        reader.read_to_end(&mut output).unwrap();
        assert_eq!(child.wait().unwrap().code(), Some(23));
        assert_eq!(output.len(), 8193);
        assert_eq!(output[0], b'A');
        assert!(output[1..].iter().all(|&byte| byte == b'B'));
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/native_io")
        .join(format!("{name}.ak"))
}

#[test]
fn emits_target_specific_native_io_without_adapters() {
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
        let project = Project::load_for_target(&fixture("files"), &[], None, target).unwrap();
        assert!(project.native_sources().next().is_none());
        assert!(!project.has_c_imports());
        let exe = project.compile(CompileMode::Executable).unwrap();
        assert!(
            !exe.contains("@__akrt.stdout"),
            "file-only program references stdout"
        );
        let ir = project.compile(CompileMode::Module).unwrap();
        assert!(ir.contains(&format!("target triple = \"{triple}\"")));
        assert!(!ir.contains("@ak_std_"));
        assert!(!ir.contains("declare ccc "));
        assert_eq!(
            ir.contains("asm sideeffect \"svc #0\""),
            target.linux() && target.arm64()
        );
        assert_eq!(
            ir.contains("asm sideeffect \"syscall\""),
            target.linux() && !target.arm64()
        );
        assert_eq!(ir.contains("@ReadFile("), target.windows());
        assert_eq!(
            ir.contains("declare i32 @open(i64, i32, ...)"),
            triple.ends_with("darwin")
        );
        assert_eq!(
            ir.contains("@stat$INODE64("),
            triple == "x86_64-apple-darwin"
        );
    }
}

#[test]
fn shared_cache_keeps_target_specific_ir_separate() {
    let work = Workspace::new("target-cache");
    let source = fixture("files");
    let mode = CompileMode::Module;
    for triple in [
        "x86_64-unknown-linux-gnu",
        "aarch64-unknown-linux-gnu",
        "x86_64-pc-windows-gnu",
        "x86_64-apple-darwin",
        "aarch64-apple-darwin",
        Target::host().triple,
    ] {
        let target = Target::parse(triple).unwrap();
        let clean = Project::load_for_target(&source, &[], None, target)
            .unwrap()
            .compile(mode)
            .unwrap();
        for repeated in [false, true] {
            let mut cache = IncrementalCache::open(Some(&work.0), &source);
            let project = Project::load_for_target(&source, &[], Some(&mut cache), target).unwrap();
            let ir = project.compile_incremental(mode, &mut cache).unwrap();
            assert!(
                ir == clean,
                "incremental IR differs from full build for {triple}"
            );
            if repeated {
                assert_eq!(
                    cache.stats().generated_instances,
                    0,
                    "no cache hit for {triple}"
                );
            }
            cache.save();
        }
        let cache = IncrementalCache::open(Some(&work.0), &source);
        let host_ir = Project::cached_ir(&source, &work.0.join("main.ll"), mode, &cache);
        if target == Target::host() {
            assert!(host_ir.as_ref() == Some(&clean));
        } else {
            assert!(host_ir.is_none());
        }
    }
}

#[test]
fn native_buffer_growth_and_overlapping_moves() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let work = Workspace::new("storage");
    for release in [false, true] {
        let result = Command::new(work.build("storage", release))
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
    }
}

#[test]
fn stream_limits_and_binary_copy_survive_read_ahead() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let work = Workspace::new("streams");
    let tail: Vec<_> = (0..20000).map(|i| i as u8).collect();
    let input = work.0.join("stdin");
    fs::write(&input, [b"abc\n\0\xff".as_slice(), &tail].concat()).unwrap();
    for release in [false, true] {
        let result = Command::new(work.build("streams", release))
            .stdin(fs::File::open(&input).unwrap())
            .output()
            .unwrap();
        assert!(result.status.success(), "{}", result.status);
        assert_eq!(result.stderr, b"err\0or\n");
        assert_eq!(
            result.stdout,
            [b"ab\n\0\xff0 18446744073709551615".as_slice(), &tail].concat()
        );
    }
}

#[test]
fn buffered_files_and_directory_operations_use_native_storage() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let work = Workspace::new("files");
    let bytes = b"abcde\nf\0some more bytes\xff";
    fs::write(work.0.join("input.bin"), bytes).unwrap();
    for release in [false, true] {
        for (name, path, expected) in [
            ("buffered", "output.bin", bytes.as_slice()),
            ("files", "renamed.bin", b"atestes".as_slice()),
        ] {
            let result = Command::new(work.build(name, release))
                .current_dir(&work.0)
                .output()
                .unwrap();
            assert!(result.status.success(), "{name} {result:?}");
            assert_eq!(fs::read(work.0.join("input.bin")).unwrap(), bytes);
            assert_eq!(fs::read(work.0.join(path)).unwrap(), expected);
            fs::remove_file(work.0.join(path)).unwrap();
        }
    }
}
