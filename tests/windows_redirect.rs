// The Windows build has no console of its own: output that a caller sends to a
// file or a pipe must still get there.
// SPDX-License-Identifier: GPL-3.0-or-later

use std::process::Command;

const VITRAL: &str = env!("CARGO_BIN_EXE_vitral");
const USAGE: &str = "usage: vitral --generate-subtitles";

#[test]
fn cmd_redirection_receives_command_line_output() {
    let dir = std::env::temp_dir().join(format!("vitral-redirect-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (script, err) = (dir.join("run.cmd"), dir.join("err.txt"));
    let line = format!(
        "@\"{VITRAL}\" --generate-subtitles 2> \"{}\"\r\n",
        err.display()
    );
    std::fs::write(&script, line).unwrap();
    let status = Command::new("cmd").arg("/c").arg(&script).status().unwrap();
    let text = std::fs::read_to_string(&err).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!status.success());
    assert!(text.contains(USAGE), "got {text:?}");
}

#[test]
fn a_pipe_receives_command_line_output() {
    let output = Command::new(VITRAL)
        .arg("--generate-subtitles")
        .output()
        .unwrap();
    assert!(!output.status.success());
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(text.contains(USAGE), "got {text:?}");
}

#[test]
fn translating_a_file_that_does_not_open_says_so() {
    let output = Command::new(VITRAL)
        .args(["--translate-subtitles", "no such video.mkv", "es"])
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(error.contains("the engine did not open the file"), "{error}");
}
