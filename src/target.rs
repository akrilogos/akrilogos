/// Targets supported by the LLVM backend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Target {
    pub triple: &'static str,
}

impl Target {
    pub fn parse(triple: &str) -> Result<Self, String> {
        const SUPPORTED: [&str; 8] = [
            "x86_64-unknown-linux-gnu",
            "x86_64-unknown-linux-musl",
            "aarch64-unknown-linux-gnu",
            "aarch64-unknown-linux-musl",
            "x86_64-apple-darwin",
            "aarch64-apple-darwin",
            "x86_64-pc-windows-gnu",
            "wasm32-unknown-unknown",
        ];
        SUPPORTED
            .into_iter()
            .find(|&name| name == triple)
            .map(|triple| Self { triple })
            .ok_or_else(|| format!("unsupported target `{triple}`"))
    }

    pub fn host() -> Self {
        use std::env::consts::{ARCH, OS};
        let triple = match (OS, ARCH) {
            ("linux", "x86_64") if cfg!(target_env = "musl") => "x86_64-unknown-linux-musl",
            ("linux", "aarch64") if cfg!(target_env = "musl") => "aarch64-unknown-linux-musl",
            ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
            ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
            ("macos", "x86_64") => "x86_64-apple-darwin",
            ("macos", "aarch64") => "aarch64-apple-darwin",
            ("windows", "x86_64") => "x86_64-pc-windows-gnu",
            _ => "unsupported-host",
        };
        Self { triple }
    }

    pub fn linux(self) -> bool {
        self.triple.contains("-linux-")
    }
    pub fn arm64(self) -> bool {
        self.triple.starts_with("aarch64-")
    }
    pub fn windows(self) -> bool {
        self.triple.contains("-windows-")
    }

    pub fn wasm(self) -> bool {
        self.triple == "wasm32-unknown-unknown"
    }

    pub fn pointer_bits(self) -> u32 {
        if self.wasm() {
            32
        } else {
            64
        }
    }
}
