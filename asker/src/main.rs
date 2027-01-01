// What libmpv runs in place of yt-dlp. It asks the yt-dlp that Vitral keeps open (see
// src/sites/service.rs), and runs a new one if that does not answer.
// SPDX-License-Identifier: GPL-3.0-or-later

#![cfg_attr(windows, windows_subsystem = "windows")]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{exit, Command};

struct Answer {
    status: i32,
    out: Vec<u8>,
    err: Vec<u8>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let place = std::env::var("VITRAL_SITES").unwrap_or_default();
    if let Some(answer) = args.last().and_then(|url| ask(&place, url)) {
        let _ = std::io::stdout().write_all(&answer.out);
        let _ = std::io::stderr().write_all(&answer.err);
        exit(answer.status);
    }
    let name = if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" };
    let program = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join(name)));
    let mut command = Command::new(program.unwrap_or_else(|| name.into()));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    match command.args(&args).status() {
        Ok(status) => exit(status.code().unwrap_or(1)),
        Err(err) => {
            eprintln!("yt-dlp is missing: {err}");
            exit(1);
        }
    }
}

/// `place` is "port token". The answer is "status length", a line break, the output
/// with that length, and the errors.
fn ask(place: &str, url: &str) -> Option<Answer> {
    let (port, token) = place.split_once(' ')?;
    let mut stream = TcpStream::connect(("127.0.0.1", port.parse().ok()?)).ok()?;
    stream.write_all(format!("{token}\n{url}\n").as_bytes()).ok()?;
    let mut said = Vec::new();
    stream.read_to_end(&mut said).ok()?;
    read(&said)
}

fn read(said: &[u8]) -> Option<Answer> {
    let end = said.iter().position(|byte| *byte == b'\n')?;
    let (status, length) = std::str::from_utf8(&said[..end]).ok()?.split_once(' ')?;
    let (status, length): (i32, usize) = (status.parse().ok()?, length.parse().ok()?);
    let rest = &said[end + 1..];
    if length > rest.len() {
        return None;
    }
    let (out, err) = rest.split_at(length);
    Some(Answer { status, out: out.into(), err: err.into() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_has_its_output_and_its_errors() {
        let answer = read(b"1 3\na\nbERROR").unwrap();
        assert_eq!((answer.status, &answer.out[..], &answer.err[..]), (1, &b"a\nb"[..], &b"ERROR"[..]));
        assert!(read(b"").is_none());
        assert!(read(b"0 9\ncut").is_none());
    }
}
