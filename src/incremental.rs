use std::{
    cell::OnceCell,
    collections::{BTreeMap, VecDeque},
    fs::{self, File, FileTimes, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

use bincode::Options;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{ast::Function, diagnostics::Span, project::Functions};

pub(crate) type Key = [u8; 32];

const MAX_BYTES: u64 = 64 * 1024 * 1024;
const MAX_ENTRIES: usize = 2048;
const MIN_FUNCTION_TOKENS: usize = 128;
const MIN_FUNCTION_TOKEN_BYTES: usize = 4096;
const TEMP_FILE: &str = ".ak-cache-tmp";
const LOCK_FILE: &str = ".ak-cache-lock";

pub(crate) fn function_key<'a>(
    tokens: impl ExactSizeIterator<Item = &'a [u8]> + Clone,
) -> Option<Key> {
    // Token count is a deterministic estimate of checking and lowering cost.
    let token_count = tokens.len();
    if token_count < MIN_FUNCTION_TOKENS {
        let token_bytes = tokens.clone().map(<[u8]>::len).sum::<usize>();
        if token_bytes < MIN_FUNCTION_TOKEN_BYTES {
            return None;
        }
    }

    // Hash one packed buffer instead of making two SHA updates per token.
    let estimated_bytes_per_token = 16;
    let mut encoded = Vec::with_capacity(token_count.saturating_mul(estimated_bytes_per_token));
    for token in tokens {
        encoded.extend_from_slice(&(token.len() as u64).to_le_bytes());
        encoded.extend_from_slice(token);
    }
    Some(Sha256::digest(encoded).into())
}

pub(crate) fn digest(parts: impl IntoIterator<Item = impl AsRef<[u8]>>) -> Key {
    let mut hash = Sha256::new();
    for part in parts {
        let part = part.as_ref();
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part);
    }
    hash.finalize().into()
}

pub(crate) fn key(input: impl Serialize) -> Key {
    digest([bincode::serialize(&input).expect("cache key is serializable")])
}

/// Counts work actually performed, excluding cache hits.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct IncrementalStats {
    pub parsed_files: usize,
    pub checked_functions: usize,
    pub generated_instances: usize,
}

/// A cache decision observed while checking a project.
pub enum CheckTrace {
    ReusedProject,
    Function {
        span: Span,
        name: String,
        reused: bool,
        reason: String,
    },
}

/// A single compiler invocation's access to the persistent cache.
pub struct IncrementalCache {
    directory: Option<PathBuf>,
    project: Key,
    pending: VecDeque<(String, Vec<u8>)>,
    pending_bytes: u64,
    stats: IncrementalStats,
    check_trace: Option<Vec<CheckTrace>>,
}

#[derive(Clone, Copy)]
pub(crate) enum TaskKind {
    Check(usize),
    Generate,
}

#[derive(Serialize, Deserialize)]
struct Entry<T> {
    dependencies: Vec<(Lookup, Option<Key>)>,
    result: T,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) enum Lookup {
    Function(Key, String),
    Enum(Key, String),
    Struct(Key, String),
    Trait(Key, String),
    EnumArgument(Key, String),
    ByteLoad,
}

pub(crate) struct Interfaces {
    functions: Vec<OnceCell<Key>>,
    enums: Vec<OnceCell<Key>>,
    structs: Vec<OnceCell<Key>>,
    traits: Vec<OnceCell<Key>>,
}

impl Interfaces {
    pub fn new(functions: &Functions<'_>) -> Self {
        Self {
            functions: vec![OnceCell::new(); functions.definitions.len()],
            enums: vec![OnceCell::new(); functions.enums.len()],
            structs: vec![OnceCell::new(); functions.structs.len()],
            traits: vec![OnceCell::new(); functions.traits.len()],
        }
    }

    fn fingerprint(&self, functions: &Functions<'_>, lookup: &Lookup) -> Option<Key> {
        let index = match lookup {
            Lookup::Function(file, name) => {
                let index = functions.lookup_function(functions.file_for_key(file)?, name)?;
                let function = functions.definitions[index];
                let fingerprint = self.functions[index].get_or_init(|| {
                    key((
                        functions.module_key(function.span.file),
                        function.public,
                        &function.name,
                        &function.formals,
                        function
                            .params
                            .iter()
                            .map(|param| (&param.name, &param.ty, param.comptime))
                            .collect::<Vec<_>>(),
                        &function.result,
                        &function.kind,
                        function.abi,
                        &function.origins,
                        &function.effects,
                        function.body.is_some(),
                        functions
                            .inferred_types
                            .get(index)
                            .map(|info| &info.runtime_parameters),
                    ))
                });
                return Some(*fingerprint);
            }
            Lookup::EnumArgument(file, name) => {
                let index = functions.lookup_enum(functions.file_for_key(file)?, name)?;
                return Some(key((
                    index,
                    functions.module_key(functions.enums[index].span.file),
                )));
            }
            Lookup::Enum(file, name) => {
                functions.lookup_enum(functions.file_for_key(file)?, name)?
            }
            Lookup::Struct(file, name) => {
                let index = functions.lookup_struct(functions.file_for_key(file)?, name)?;
                let decl = functions.structs[index];
                let fingerprint = self.structs[index].get_or_init(|| {
                    key((
                        functions.module_key(decl.span.file),
                        decl.public,
                        &decl.name,
                        &decl.formals,
                        index, // Named LLVM struct types include the layout index.
                        decl.fields
                            .iter()
                            .map(|field| (&field.name, &field.ty))
                            .collect::<Vec<_>>(),
                    ))
                });
                return Some(*fingerprint);
            }
            Lookup::Trait(file, name) => {
                let index = functions.lookup_trait(functions.file_for_key(file)?, name)?;
                let decl = functions.traits[index];
                let fingerprint = self.traits[index].get_or_init(|| {
                    key((
                        functions.module_key(decl.span.file),
                        decl.public,
                        &decl.name,
                        decl.methods
                            .iter()
                            .map(|method| {
                                (
                                    &method.name,
                                    &method.signature.formals,
                                    method
                                        .signature
                                        .params
                                        .iter()
                                        .map(|p| (&p.name, &p.ty, p.comptime))
                                        .collect::<Vec<_>>(),
                                    &method.signature.result,
                                    &method.signature.origins,
                                    &method.signature.effects,
                                    &method.dispatch_function,
                                )
                            })
                            .collect::<Vec<_>>(),
                        // A change to the set of eligible implementations must also
                        // invalidate callers which only depend on a trait bound.
                        functions
                            .trait_impls
                            .iter()
                            .filter(|(imp, file)| {
                                functions.lookup_trait(*file, &imp.trait_name) == Some(index)
                            })
                            .map(|(imp, file)| {
                                (
                                    functions.module_key(*file),
                                    functions.resolve_type(*file, &imp.for_type),
                                    &imp.formals,
                                    imp.methods
                                        .iter()
                                        .map(|m| (&m.name, &m.function_name))
                                        .collect::<Vec<_>>(),
                                )
                            })
                            .collect::<Vec<_>>(),
                    ))
                });
                return Some(*fingerprint);
            }
            Lookup::ByteLoad => functions.byte_load_index()?,
        };
        let decl = functions.enums[index];
        let fingerprint = self.enums[index].get_or_init(|| {
            key((
                functions.module_key(decl.span.file),
                decl.public,
                &decl.name,
                decl.variants
                    .iter()
                    .map(|variant| (&variant.name, &variant.payload))
                    .collect::<Vec<_>>(),
            ))
        });
        Some(*fingerprint)
    }
}

impl IncrementalCache {
    /// Open an optional on-disk cache scoped to this logical project root.
    pub fn open(directory: Option<&Path>, root: &Path) -> Self {
        let root = std::path::absolute(root);
        Self {
            directory: directory.filter(|_| root.is_ok()).map(Path::to_owned),
            project: root.map_or(Key::default(), |root| {
                digest([root.as_os_str().as_encoded_bytes()])
            }),
            pending: VecDeque::new(),
            pending_bytes: 0,
            stats: IncrementalStats::default(),
            check_trace: None,
        }
    }

    pub fn stats(&self) -> &IncrementalStats {
        &self.stats
    }

    pub fn enable_check_trace(&mut self) {
        self.check_trace = Some(Vec::new());
    }

    pub fn check_trace(&self) -> &[CheckTrace] {
        self.check_trace.as_deref().unwrap_or_default()
    }

    pub(crate) fn reused_project_check(&mut self) {
        if let Some(trace) = &mut self.check_trace {
            trace.push(CheckTrace::ReusedProject);
        }
    }

    pub(crate) fn trace_function_check(
        &mut self,
        function: &Function,
        reused: bool,
        reason: impl FnOnce() -> String,
    ) {
        if let Some(trace) = &mut self.check_trace {
            trace.push(CheckTrace::Function {
                span: function.span,
                name: function.name.clone(),
                reused,
                reason: reason(),
            });
        }
    }

    pub(crate) fn parsed(&mut self) {
        self.stats.parsed_files += 1;
    }

    pub(crate) fn recomputed(&mut self, kind: TaskKind) {
        match kind {
            TaskKind::Check(_) => self.stats.checked_functions += 1,
            TaskKind::Generate => self.stats.generated_instances += 1,
        }
    }

    pub(crate) fn task<T: DeserializeOwned + Serialize>(
        &mut self,
        kind: TaskKind,
        inputs: impl Serialize,
        functions: &Functions<'_>,
        interfaces: &Interfaces,
        compute: impl FnOnce() -> (T, bool),
    ) -> T {
        let checked = match kind {
            TaskKind::Check(index) => Some(functions.definitions[index]),
            TaskKind::Generate => None,
        };
        let Some(directory) = self.directory.as_ref() else {
            if let Some(function) = checked {
                self.trace_function_check(function, false, || "cache unavailable".into());
            }
            self.recomputed(kind);
            return compute().0;
        };
        let category = match kind {
            TaskKind::Check(_) => "check",
            TaskKind::Generate => "ir",
        };
        let name = self.entry_name(category, &key(inputs));
        let mut changed = None;
        if let Some((file, payload)) = read_entry(&directory.join(&name), None) {
            let decoded: Result<Entry<T>, _> = bincode::options()
                .with_limit(payload.len() as u64)
                .deserialize(&payload);
            if let Ok(entry) = decoded {
                if let Some((lookup, _)) =
                    entry
                        .dependencies
                        .into_iter()
                        .find(|(lookup, fingerprint)| {
                            interfaces.fingerprint(functions, lookup) != *fingerprint
                        })
                {
                    changed = Some(lookup);
                } else {
                    if let Some(function) = checked {
                        self.trace_function_check(function, true, || {
                            "inputs and dependencies match".into()
                        });
                    }
                    touch(&file);
                    return entry.result;
                }
            }
        }

        if let Some(function) = checked {
            self.trace_function_check(function, false, || match changed {
                Some(Lookup::Function(_, name)) => format!("function dependency `{name}` changed"),
                Some(Lookup::Enum(_, name) | Lookup::EnumArgument(_, name)) => {
                    format!("enum dependency `{name}` changed")
                }
                Some(Lookup::Struct(_, name)) => format!("struct dependency `{name}` changed"),
                Some(Lookup::Trait(_, name)) => format!("trait dependency `{name}` changed"),
                Some(Lookup::ByteLoad) => "enum dependency `ByteLoad` changed".into(),
                None => "no matching cached check".into(),
            });
        }
        self.recomputed(kind);
        let ((result, success), lookups) = functions.trace(compute);
        if success {
            let dependencies = lookups
                .into_iter()
                .map(|lookup| {
                    let fingerprint = interfaces.fingerprint(functions, &lookup);
                    (lookup, fingerprint)
                })
                .collect();
            if let Ok(bytes) = bincode::options()
                .with_limit(MAX_BYTES - 32)
                .serialize(&Entry {
                    dependencies,
                    result: &result,
                })
            {
                self.queue(name, bytes);
            }
        }
        result
    }

    pub(crate) fn read<T: DeserializeOwned>(
        &self,
        kind: &str,
        slot: &Key,
        input: &Key,
    ) -> Option<T> {
        let name = self.entry_name(kind, slot);
        let (file, payload) = read_entry(&self.directory.as_ref()?.join(name), Some(input))?;
        let result = bincode::options()
            .with_limit(payload.len() as u64)
            .deserialize(&payload[input.len()..])
            .ok()?;
        touch(&file);
        Some(result)
    }

    pub(crate) fn store(&mut self, kind: &str, slot: &Key, input: &Key, result: impl Serialize) {
        if self.directory.is_some() {
            let mut payload = input.to_vec();
            if bincode::options()
                .with_limit(MAX_BYTES - 32 - input.len() as u64)
                .serialize_into(&mut payload, &result)
                .is_ok()
            {
                self.queue(self.entry_name(kind, slot), payload);
            }
        }
    }

    #[doc(hidden)]
    pub fn read_object(&self, fingerprint: &[u8]) -> Option<Vec<u8>> {
        let name = self.entry_name("object", fingerprint);
        let (file, payload) = read_entry(&self.directory.as_ref()?.join(name), None)?;
        touch(&file);
        Some(payload)
    }

    #[doc(hidden)]
    pub fn save_object(&mut self, fingerprint: &[u8], object: Vec<u8>) {
        let name = self.entry_name("object", fingerprint);
        self.queue(name, object);
    }

    #[doc(hidden)]
    pub fn read_build<T: DeserializeOwned>(&self, options: &[u8; 32]) -> Option<T> {
        self.read("build", options, options)
    }

    #[doc(hidden)]
    pub fn save_build(&mut self, options: &[u8; 32], result: impl Serialize) {
        self.store("build", options, options, result);
    }

    fn entry_name(&self, kind: &str, fingerprint: &[u8]) -> String {
        let id = digest([
            env!("AK_COMPILER_FINGERPRINT").as_bytes(),
            self.project.as_slice(),
            kind.as_bytes(),
            fingerprint,
        ]);
        format!("task-{}.cache", hex(id))
    }

    fn queue(&mut self, name: String, bytes: Vec<u8>) {
        let size = record_size(&bytes);
        if size > MAX_BYTES {
            return;
        }
        while self.pending.len() >= MAX_ENTRIES || self.pending_bytes + size > MAX_BYTES {
            let (_, oldest) = self.pending.pop_front().unwrap();
            self.pending_bytes -= record_size(&oldest);
        }
        self.pending_bytes += size;
        self.pending.push_back((name, bytes));
    }

    /// Publish the results of a successful invocation. All cache I/O is best effort.
    pub fn save(self) {
        let _ = self.save_with_limits(MAX_BYTES, MAX_ENTRIES);
    }

    fn save_with_limits(self, max_bytes: u64, max_entries: usize) -> io::Result<()> {
        let Some(directory) = self.directory else {
            return Ok(());
        };
        if self.pending.is_empty() {
            // Pay for migration once. Cheap builds with no cache skip directory creation.
            if !directory
                .join(format!("{}.bin", hex(self.project)))
                .is_file()
            {
                return Ok(());
            }
        }
        fs::create_dir_all(&directory)?;
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(directory.join(LOCK_FILE))?;
        lock.try_lock().map_err(io::Error::from)?;
        let temporary = directory.join(TEMP_FILE);
        remove_if_present(&temporary)?;

        let mut entries = BTreeMap::new();
        let mut order = Vec::new();
        let mut bytes = 0u64;
        for entry in fs::read_dir(&directory)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if !entry.file_type()?.is_file() {
                continue;
            }
            if legacy_entry(name) {
                remove_if_present(&entry.path())?;
            } else if task_entry(name) {
                let metadata = entry.metadata()?;
                let size = metadata.len();
                bytes = bytes.saturating_add(size);
                entries.insert(name.to_owned(), size);
                order.push((
                    metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                    name.to_owned(),
                ));
            }
        }
        order.sort_unstable();
        let mut oldest: VecDeque<_> = order.into_iter().map(|(_, name)| name).collect();
        for (name, payload) in self.pending {
            let size = record_size(&payload);
            if size > max_bytes || max_entries == 0 {
                continue;
            }
            if let Some(previous) = entries.remove(&name) {
                bytes -= previous;
                oldest.retain(|entry| entry != &name);
            }
            while bytes > max_bytes - size || entries.len() >= max_entries {
                let victim = oldest.pop_front().unwrap();
                remove_if_present(&directory.join(&victim))?;
                bytes -= entries.remove(&victim).unwrap();
            }
            publish(&directory.join(&name), &temporary, &payload)?;
            bytes += size;
            entries.insert(name.clone(), size);
            oldest.push_back(name);
        }
        Ok(())
    }
}

fn record_size(payload: &[u8]) -> u64 {
    payload.len() as u64 + 32
}

fn read_entry(path: &Path, input: Option<&Key>) -> Option<(File, Vec<u8>)> {
    if !fs::symlink_metadata(path).ok()?.is_file() {
        return None;
    }
    // A writable handle also permits timestamp updates on Windows.
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .or_else(|_| File::open(path))
        .ok()?;
    let size = file.metadata().ok()?.len().checked_sub(32)?;
    if size > MAX_BYTES - 32 {
        return None;
    }
    let mut checksum = [0; 32];
    file.read_exact(&mut checksum).ok()?;
    let mut prefix = Key::default();
    let prefix = if let Some(input) = input {
        file.read_exact(&mut prefix).ok()?;
        if size < prefix.len() as u64 || prefix != *input {
            return None;
        }
        &prefix[..]
    } else {
        &[][..]
    };
    let mut payload = Vec::with_capacity(size as usize);
    payload.extend_from_slice(prefix);
    (&mut file)
        .take(size - prefix.len() as u64 + 1)
        .read_to_end(&mut payload)
        .ok()?;
    let name = path.file_name()?.as_encoded_bytes();
    if payload.len() as u64 != size || digest([name, payload.as_slice()]) != checksum {
        return None;
    }
    Some((file, payload))
}

fn touch(file: &File) {
    let _ = file.set_times(FileTimes::new().set_modified(SystemTime::now()));
}

fn hex(key: Key) -> String {
    use std::fmt::Write;
    let mut result = String::with_capacity(64);
    for byte in key {
        write!(result, "{byte:02x}").unwrap();
    }
    result
}

fn is_hex_key(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn task_entry(name: &str) -> bool {
    name.strip_prefix("task-")
        .and_then(|name| name.strip_suffix(".cache"))
        .is_some_and(is_hex_key)
}

fn legacy_entry(name: &str) -> bool {
    [".bin", ".debug.o", ".release.o"]
        .iter()
        .any(|suffix| name.strip_suffix(suffix).is_some_and(is_hex_key))
}

fn remove_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn publish(path: &Path, temporary: &Path, payload: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(temporary)?;
    let result = (|| {
        let name = path.file_name().unwrap().as_encoded_bytes();
        file.write_all(&digest([name, payload]))?;
        file.write_all(payload)?;
        drop(file);
        crate::platform::replace_file(temporary, path)
    })();
    if result.is_err() {
        let _ = remove_if_present(temporary);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn eviction_keeps_recently_used_entries_under_both_limits() {
        let directory =
            std::env::temp_dir().join(format!("ak-cache-limits-{}", std::process::id()));
        fs::create_dir(&directory).unwrap();
        let root = directory.join("main.ak");
        let old_snapshot = directory.join(format!(
            "{}.bin",
            hex(digest([root.as_os_str().as_encoded_bytes()]))
        ));
        fs::write(&old_snapshot, b"old snapshot").unwrap();

        let open = || IncrementalCache::open(Some(&directory), &root);
        let mut cache = open();
        for fingerprint in [b"a", b"b", b"c"] {
            cache.save_object(fingerprint, vec![0; 16]);
        }
        cache.save_with_limits(144, 3).unwrap();
        assert!(!old_snapshot.exists());

        let mut cache = open();
        let now = SystemTime::now();
        for (fingerprint, seconds) in [(b"a", 30), (b"b", 20), (b"c", 10)] {
            let path = directory.join(cache.entry_name("object", fingerprint));
            // Windows rejects timestamp updates on a read-only handle.
            OpenOptions::new()
                .read(true)
                .write(true)
                .open(&path)
                .unwrap()
                .set_times(FileTimes::new().set_modified(now - Duration::from_secs(seconds)))
                .unwrap();
        }
        assert!(cache.read_object(b"a").is_some());
        cache.save_object(b"d", vec![0; 64]);
        cache.save_with_limits(144, 3).unwrap();

        let mut cache = open();
        assert!(cache.read_object(b"a").is_some());
        assert!(cache.read_object(b"b").is_none());
        assert!(cache.read_object(b"c").is_none());
        assert!(cache.read_object(b"d").is_some());

        cache.save_object(b"e", vec![0; 16]);
        cache.save_with_limits(1024, 2).unwrap();
        let entries = fs::read_dir(&directory)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .filter(|name| task_entry(name.to_str().unwrap()))
            .count();
        assert_eq!(entries, 2);
        fs::remove_dir_all(directory).unwrap();
    }
}
