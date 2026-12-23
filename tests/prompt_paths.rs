use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Fixture {
    root: PathBuf,
    prompts: PathBuf,
    cwd: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "fastpick-prompt-paths-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let prompts = root.join("prompts");
        let cwd = root.join("cwd");
        fs::create_dir_all(&prompts).unwrap();
        fs::create_dir_all(&cwd).unwrap();
        fs::write(cwd.join("notes.md"), "Working directory prompt").unwrap();
        let prompt_dir = prompts.display().to_string().replace('\\', "/");
        fs::write(
            root.join("config.toml"),
            format!(
                r#"
system_prompts_dir = "{prompt_dir}"

[[harness]]
id = "claude-code"
name = "Claude Code"
kind = "claude-code"
bin = "fastpick-test-claude"

[[provider]]
id = "builtin"
name = "Built in"

[provider.harness.claude-code]

[[provider.model]]
id = "test-model"
"#
            ),
        )
        .unwrap();
        Self { root, prompts, cwd }
    }

    fn run(&self, prompt: &str) -> Output {
        Command::new(env!("CARGO_BIN_EXE_fastpick"))
            .current_dir(&self.cwd)
            .env("XDG_CONFIG_HOME", self.root.join("xdg"))
            .env("APPDATA", self.root.join("appdata"))
            .arg("--config")
            .arg(self.root.join("config.toml"))
            .args([
                "--harness",
                "claude-code",
                "--provider",
                "builtin",
                "--model",
                "test-model",
                "--md",
                prompt,
                "--dry-run",
                "--json",
            ])
            .output()
            .unwrap()
    }

    fn resolved_prompt(&self, prompt: &str) -> PathBuf {
        let output = self.run(prompt);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        self.cwd
            .join(Path::new(result["prompts"][0].as_str().unwrap()))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn bare_name_prefers_configured_prompt_folder() {
    let f = Fixture::new();
    let expected = f.prompts.join("notes.md");
    fs::write(&expected, "Configured prompt").unwrap();
    assert_eq!(f.resolved_prompt("notes.md"), expected);
}

#[test]
fn bare_name_missing_from_prompt_folder_is_an_error() {
    let f = Fixture::new();
    let output = f.run("notes.md");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("notes.md"));
}

#[test]
fn explicit_relative_name_uses_working_directory() {
    let f = Fixture::new();
    fs::write(f.prompts.join("notes.md"), "Configured prompt").unwrap();
    assert_eq!(
        f.resolved_prompt("./notes.md").canonicalize().unwrap(),
        f.cwd.join("notes.md").canonicalize().unwrap()
    );
}
