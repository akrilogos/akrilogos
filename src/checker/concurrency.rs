use super::{
    bounds_of, implies_copy, scalar, thread_entry_type, traits::Bounds, Formal, Function,
    Functions, Type, TypeName,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum EntryParameter {
    Scalar,
    Owned,
    Reference { mutable: bool },
}

pub(super) struct ThreadEntry {
    pub name: &'static str,
    parameter: EntryParameter,
    target: &'static str,
    effects: &'static [&'static str],
    pub native_functions: &'static [&'static str],
}

const THREAD_ENTRIES: &[ThreadEntry] = &[
    ThreadEntry {
        name: "ThreadEntry",
        parameter: EntryParameter::Scalar,
        target: "u32",
        effects: &[],
        native_functions: &["ak_std_spawn_thread"],
    },
    ThreadEntry {
        name: "BufferThreadEntry",
        parameter: EntryParameter::Owned,
        target: "ByteBuffer",
        effects: &["allocate", "foreign", "release"],
        native_functions: &["ak_std_spawn_buffer_thread"],
    },
    ThreadEntry {
        name: "ScopedThreadEntry",
        parameter: EntryParameter::Reference { mutable: true },
        target: "u32",
        effects: &[],
        native_functions: &["ak_std_parallel_u32", "ak_std_mutex_u32_with"],
    },
    ThreadEntry {
        name: "AtomicThreadEntry",
        parameter: EntryParameter::Reference { mutable: false },
        target: "AtomicU32",
        effects: &["foreign", "nondeterministic", "sync"],
        native_functions: &["ak_std_parallel_atomic_u32"],
    },
    ThreadEntry {
        name: "MutexThreadEntry",
        parameter: EntryParameter::Reference { mutable: false },
        target: "MutexU32",
        effects: &["block", "foreign", "nondeterministic", "sync"],
        native_functions: &["ak_std_parallel_mutex_u32"],
    },
    ThreadEntry {
        name: "ChannelThreadEntry",
        parameter: EntryParameter::Reference { mutable: false },
        target: "ChannelU32",
        effects: &["foreign", "nondeterministic", "sync"],
        native_functions: &["ak_std_parallel_channel_u32"],
    },
];

impl ThreadEntry {
    pub(super) fn named(name: &str) -> Option<&'static Self> {
        THREAD_ENTRIES.iter().find(|entry| entry.name == name)
    }

    pub(super) fn for_function(function: &Function) -> Option<&'static Self> {
        if function.body.is_none() || function.kind.is_task() {
            return None;
        }
        let [param] = function.params.as_slice() else {
            return None;
        };
        if param.comptime {
            return None;
        }
        let (parameter, target) = match (&param.ty, function.formals.as_slice()) {
            (Type::Plain(name), []) if function.result == param.ty => {
                (EntryParameter::Scalar, name.as_str())
            }
            (Type::Own(target), []) if target.args.is_empty() && function.result == param.ty => {
                (EntryParameter::Owned, target.name.as_str())
            }
            (
                Type::Ref {
                    lifetime,
                    mutable,
                    target,
                },
                [Formal::Lifetime(region)],
            ) if region == lifetime
                && target.args.is_empty()
                && function.result == super::plain("unit") =>
            {
                (
                    EntryParameter::Reference { mutable: *mutable },
                    target.name.as_str(),
                )
            }
            _ => return None,
        };
        THREAD_ENTRIES.iter().find(|entry| {
            entry.parameter == parameter
                && entry.target == target
                && function
                    .effects
                    .iter()
                    .all(|effect| entry.effects.contains(&effect.as_str()))
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Capability {
    Send,
    Sync,
}

impl Capability {
    pub(super) fn from_bound(bound: &str) -> Option<Self> {
        match bound {
            "Send" => Some(Self::Send),
            "Sync" => Some(Self::Sync),
            _ => None,
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Send => "Send",
            Self::Sync => "Sync",
        }
    }

    pub(super) fn check_type(
        self,
        functions: &Functions<'_>,
        function: &Function,
        ty: &Type,
    ) -> Result<(), String> {
        self.check(
            &Bounds {
                functions,
                formals: &function.formals,
                file: function.span.file,
            },
            ty,
        )
    }

    pub(super) fn check(self, env: &Bounds<'_>, ty: &Type) -> Result<(), String> {
        self.check_inner(env, ty, 0)
    }

    fn check_inner(self, env: &Bounds<'_>, ty: &Type, depth: usize) -> Result<(), String> {
        if depth > 96 {
            return Err("recursive type in capability check".into());
        }
        let functions = env.functions;
        match ty {
            Type::Plain(name) => self.check_name(env, name),
            Type::Own(target) => self.check_target(env, target),
            Type::Ref {
                mutable,
                target,
                lifetime,
            } => {
                let required = if self == Self::Send && *mutable {
                    Self::Send
                } else {
                    Self::Sync
                };
                required.check_target(env, target).map_err(|reason| {
                    format!(
                        "borrow with lifetime `'{lifetime}` requires {}: {reason}",
                        required.name()
                    )
                })
            }
            Type::Enum { id, .. } => self.check_enum(env, *id),
            Type::Struct { id, args, .. } => {
                let declaration = functions.structs[*id];
                if declaration.formals.len() != args.len() {
                    return Err(format!(
                        "type `{ty}` has an invalid number of type arguments"
                    ));
                }
                for field in &declaration.fields {
                    self.check_inner(env, &functions.field_type(*id, args, field), depth + 1)
                        .map_err(|reason| {
                            format!("`{}::{}`: {reason}", declaration.name, field.name)
                        })?;
                }
                Ok(())
            }
            Type::Array { element, .. } => self.check_inner(env, element, depth + 1),
            Type::Applied { .. } => self.check_target(env, &ty.as_name().unwrap()),
            _ => Err(format!("type `{ty}` has no {} contract", self.name())),
        }
    }

    pub(super) fn check_target(self, env: &Bounds<'_>, target: &TypeName) -> Result<(), String> {
        if target.nominal.is_some() {
            return self.check(env, &target.as_type());
        }
        if target.args.is_empty() {
            return self.check_name(env, &target.name);
        }
        if matches!(
            target.name.as_str(),
            "ArrayList" | "Deque" | "BinaryHeap" | "HashMap" | "StringHashMap" | "HashSet"
        ) {
            for (index, argument) in target.args.iter().enumerate() {
                self.check(env, argument).map_err(|reason| {
                    format!("`{}` type argument {}: {reason}", target.name, index + 1)
                })?;
            }
            return Ok(());
        }
        Err(format!("type `{target}` has no {} contract", self.name()))
    }

    fn check_name(self, env: &Bounds<'_>, name: &str) -> Result<(), String> {
        let functions = env.functions;
        if let Some(bounds) = bounds_of(env.formals, name) {
            return if implies_copy(bounds) || bounds.iter().any(|bound| bound == self.name()) {
                Ok(())
            } else {
                Err(format!(
                    "type parameter `{name}` does not guarantee {}",
                    self.name()
                ))
            };
        }
        if let Some(id) = functions.find_enum(env.file, name) {
            return self.check_enum(env, id);
        }
        if scalar(name)
            || thread_entry_type(name)
            || matches!(
                name,
                "unit"
                    | "Str"
                    | "Allocator"
                    | "ByteBuffer"
                    | "Thread"
                    | "BufferThread"
                    | "AtomicU32"
                    | "MutexU32"
                    | "ChannelU32"
            )
        {
            return Ok(());
        }
        Err(format!("type `{name}` has no {} contract", self.name()))
    }

    fn check_enum(self, env: &Bounds<'_>, id: usize) -> Result<(), String> {
        // Enum payloads are validated separately and currently admit scalars
        // and concrete owned resources. They cannot introduce recursive types.
        let decl = env.functions.enums[id];
        for variant in &decl.variants {
            for (index, ty) in variant.payload.iter().enumerate() {
                let result = match ty {
                    Type::Plain(name) if scalar(name) => Ok(()),
                    Type::Own(target) => self.check_target(env, target),
                    _ => Err(format!("unsupported enum payload type `{ty}`")),
                };
                result.map_err(|reason| {
                    format!(
                        "`{}::{}` payload {}: {reason}",
                        decl.name,
                        variant.name,
                        index + 1
                    )
                })?;
            }
        }
        Ok(())
    }
}
