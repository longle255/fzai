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
