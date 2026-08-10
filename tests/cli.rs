use assert_cmd::Command;
use predicates::prelude::*;

#[test]
fn protocol_is_machine_readable() {
    Command::cargo_bin("fzai")
        .unwrap()
        .arg("protocol")
        .assert()
        .success()
        .stdout(predicate::str::contains("fzai-shell-protocol=1"))
        .stdout(predicate::str::contains("execute=10"));
}

#[test]
fn legacy_shell_widget_flag_remains_accepted() {
    Command::cargo_bin("fzai")
        .unwrap()
        .args(["--shell-widget", "protocol"])
        .assert()
        .success()
        .stdout(predicate::str::contains("fzai-shell-protocol=1"));
}

#[test]
fn doctor_does_not_print_credentials() {
    Command::cargo_bin("fzai")
        .unwrap()
        .env("OPENAI_API_KEY", "sk-super-secret-value")
        .arg("doctor")
        .assert()
        .success()
        .stdout(predicate::str::contains("credential: available"))
        .stdout(predicate::str::contains("super-secret").not());
}

#[test]
fn context_preview_is_allowlisted_by_default() {
    Command::cargo_bin("fzai")
        .unwrap()
        .env("OPENAI_API_KEY", "sk-super-secret-value")
        .arg("context")
        .assert()
        .success()
        .stdout(predicate::str::contains("platform"))
        .stdout(predicate::str::contains("visible_entries").not())
        .stdout(predicate::str::contains("super-secret").not());
}

#[test]
fn invalid_openai_base_url_is_rejected_at_startup() {
    Command::cargo_bin("fzai")
        .unwrap()
        .env("OPENAI_API_KEY", "test-key")
        .env("OPENAI_BASE_URL", "not-an-absolute-url")
        .args(["--shell", "zsh"])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "OPENAI_BASE_URL must be an absolute HTTP(S) URL",
        ));
}

#[test]
fn help_explains_global_options() {
    Command::cargo_bin("fzai")
        .unwrap()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Load configuration from this TOML file",
        ))
        .stdout(predicate::str::contains(
            "Generate commands for this shell instead of auto-detecting it",
        ));
}
