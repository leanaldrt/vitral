// A yt-dlp that stays open. Windows needs four seconds to start it, so one is ready
// before it is needed, and answers in about one. libmpv runs `vitral-ask`, which gets
// the answers from here, and starts a yt-dlp of its own when there is none.
// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const PLUGIN: &str = include_str!("plugin.py");
/// The addresses that a site gives work for hours.
const FRESH: Duration = Duration::from_secs(60 * 60);
/// Only for an answer that arrives just before it is asked for.
const FRESH_ERROR: Duration = Duration::from_secs(10);
/// After this, a new yt-dlp is a better bet.
const PATIENCE: Duration = Duration::from_secs(45);
/// Each one may take a megabyte.
const KEPT: usize = 16;

#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Video(Arc<str>),
    Error(Arc<str>),
    /// The service itself failed.
    Nothing,
}

#[derive(Default)]
struct State {
    answers: HashMap<String, (Instant, Answer)>,
    queue: VecDeque<String>,
    working: Option<(String, Instant)>,
    /// Addresses whose video did not play when asked for in the fast way.
    careful: HashSet<String>,
    /// Somebody may need an answer soon.
    wanted: bool,
    /// yt-dlp changed on disk.
    outdated: bool,
    /// This yt-dlp cannot stay open.
    broken: bool,
}

impl State {
    fn answer(&self, url: &str) -> Option<&Answer> {
        let (at, answer) = self.answers.get(url)?;
        let limit = if matches!(answer, Answer::Video(_)) { FRESH } else { FRESH_ERROR };
        (at.elapsed() < limit).then_some(answer)
    }

    fn is_coming(&self, url: &str) -> bool {
        self.working.as_ref().is_some_and(|(working, _)| working == url)
            || self.queue.iter().any(|queued| queued == url)
    }

    fn is_stuck(&self) -> bool {
        self.working.as_ref().is_some_and(|(_, since)| since.elapsed() > PATIENCE)
    }

    fn keep(&mut self, url: String, answer: Answer) {
        self.answers.insert(url, (Instant::now(), answer));
        while self.answers.len() > KEPT {
            let oldest = self.answers.iter().min_by_key(|(_, (at, _))| *at).map(|(url, _)| url.clone());
            oldest.and_then(|oldest| self.answers.remove(&oldest));
        }
    }
}

pub struct Service {
    state: Mutex<State>,
    changed: Condvar,
}

/// An open yt-dlp.
struct Talk {
    _child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Talk {
    fn start(mut command: Command) -> Result<Self, String> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|err| err.to_string())?;
        let (input, output) = (child.stdin.take(), child.stdout.take());
        let (Some(input), Some(output)) = (input, output) else {
            return Err("it has no pipes".into());
        };
        let mut talk = Self { _child: child, input, output: BufReader::new(output) };
        let hello = talk.read()?;
        if hello["ready"] != true {
            return Err(format!("it said {hello}"));
        }
        Ok(talk)
    }

    fn read(&mut self) -> Result<serde_json::Value, String> {
        let mut line = String::new();
        self.output.read_line(&mut line).map_err(|err| err.to_string())?;
        serde_json::from_str(&line).map_err(|err| format!("cannot read what it said: {err}"))
    }

    fn ask(&mut self, url: &str, fast: bool) -> Result<Answer, String> {
        let question = serde_json::json!({ "url": url, "fast": fast });
        writeln!(self.input, "{question}").map_err(|err| err.to_string())?;
        let answer = self.read()?;
        match (answer["video"].as_str(), answer["error"].as_str()) {
            (Some(video), _) => Ok(Answer::Video(video.into())),
            (_, Some(error)) => Ok(Answer::Error(error.into())),
            _ => Err("it said nothing".into()),
        }
    }
}

impl Service {
    /// `command` opens a yt-dlp that answers. It runs once somebody needs it. The second
    /// value is how `vitral-ask` finds the service.
    pub fn start(command: impl Fn() -> Result<Command, String> + Send + 'static) -> std::io::Result<(Arc<Self>, String)> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u32(std::process::id());
        let token = format!("{:016x}", hasher.finish());
        let place = format!("{} {token}", listener.local_addr()?.port());
        let service = Arc::new(Self { state: Mutex::default(), changed: Condvar::new() });
        let this = service.clone();
        std::thread::Builder::new().name("sites".into()).spawn(move || this.work(command))?;
        let this = service.clone();
        std::thread::Builder::new().name("sites-door".into()).spawn(move || {
            for stream in listener.incoming().flatten() {
                let (this, token) = (this.clone(), token.clone());
                // It fails when there are too many threads, and then vitral-ask goes on alone.
                let _ = std::thread::Builder::new().spawn(move || this.receive(stream, &token));
            }
        })?;
        Ok((service, place))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Opens yt-dlp without asking anything yet.
    pub fn warm_up(&self) {
        self.state().wanted = true;
        self.changed.notify_all();
    }

    /// Asks for an address that will probably be opened next.
    pub fn prepare(&self, url: &str) {
        let mut state = self.state();
        let known = state.answers.get(url).is_some_and(|(at, _)| at.elapsed() < FRESH);
        if !known && !state.broken && !state.is_coming(url) {
            state.queue.push_back(url.into());
            self.changed.notify_all();
        }
    }

    /// The video did not play. Whether it is worth another try, asking in the slow way.
    pub fn try_carefully(&self, url: &str) -> bool {
        let mut state = self.state();
        let played = matches!(state.answers.remove(url), Some((_, Answer::Video(_))));
        played && state.careful.insert(url.into())
    }

    /// yt-dlp changed on disk.
    pub fn restart(&self) {
        let mut state = self.state();
        state.outdated = true;
        state.broken = false;
        state.answers.clear();
        self.changed.notify_all();
    }

    pub fn answer(&self, url: &str) -> Answer {
        let since = Instant::now();
        let mut state = self.state();
        loop {
            if let Some(answer) = state.answer(url).cloned() {
                return answer;
            }
            if state.broken || state.is_stuck() || since.elapsed() > PATIENCE {
                return Answer::Nothing;
            }
            if !state.is_coming(url) {
                // Before the ones that nobody waits for.
                state.queue.push_front(url.into());
                self.changed.notify_all();
            }
            let wait = self.changed.wait_timeout(state, Duration::from_secs(1));
            state = wait.unwrap_or_else(|poisoned| poisoned.into_inner()).0;
        }
    }

    fn work(&self, command: impl Fn() -> Result<Command, String>) {
        let mut talk: Option<Talk> = None;
        loop {
            let job = {
                let mut state = self.state();
                loop {
                    if std::mem::take(&mut state.outdated) {
                        // It leaves when its input closes.
                        state.wanted |= talk.take().is_some();
                    }
                    if let Some(url) = state.queue.pop_front() {
                        state.working = Some((url.clone(), Instant::now()));
                        break Some((url.clone(), !state.careful.contains(&url)));
                    }
                    if std::mem::take(&mut state.wanted) && talk.is_none() && !state.broken {
                        break None;
                    }
                    state = self.changed.wait(state).unwrap_or_else(|poisoned| poisoned.into_inner());
                }
            };
            let mut broken = false;
            if talk.is_none() {
                match command().and_then(Talk::start) {
                    Ok(started) => talk = Some(started),
                    Err(err) => {
                        eprintln!("Vitral: yt-dlp cannot stay open: {err}");
                        broken = true;
                    }
                }
            }
            let answer = job.and_then(|(url, fast)| {
                let answer = talk.as_mut()?.ask(&url, fast).unwrap_or_else(|err| {
                    eprintln!("Vitral: yt-dlp stopped answering: {err}");
                    Answer::Nothing
                });
                Some((url, answer))
            });
            if matches!(answer, Some((_, Answer::Nothing))) {
                talk = None;
            }
            let mut state = self.state();
            state.working = None;
            state.broken = broken;
            if let Some((url, answer)) = answer {
                state.keep(url, answer);
            }
            if broken {
                state.queue.clear();
            }
            self.changed.notify_all();
        }
    }

    fn receive(&self, mut stream: TcpStream, token: &str) {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut lines = BufReader::new(&stream).lines();
        let (Some(Ok(said)), Some(Ok(url))) = (lines.next(), lines.next()) else { return };
        if said != token {
            return;
        }
        // Without an answer, the closed connection says it all.
        let _ = match self.answer(&url) {
            Answer::Video(video) => write!(stream, "0 {}\n{video}", video.len()),
            Answer::Error(error) => write!(stream, "1 0\n{error}"),
            Answer::Nothing => Ok(()),
        };
    }
}

/// Writes the part of Vitral that runs inside yt-dlp, and returns the folder to tell it.
pub fn install_plugin() -> Result<PathBuf, String> {
    let root = crate::platform::data_dir().join("yt-dlp");
    let folder = root.join("vitral").join("yt_dlp_plugins").join("extractor");
    let file = folder.join("vitral.py");
    if std::fs::read_to_string(&file).ok().as_deref() != Some(PLUGIN) {
        std::fs::create_dir_all(&folder).map_err(|err| err.to_string())?;
        std::fs::write(&file, PLUGIN).map_err(|err| err.to_string())?;
    }
    Ok(root)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::Read;

    /// Counts its answers, so the tests see which ones are new. Leaves at "crash".
    fn service() -> (Arc<Service>, String) {
        Service::start(|| {
            let mut command = Command::new("sh");
            command.args(["-c", r#"echo '{"ready":true}'; n=0; while read -r line; do n=$((n+1))
                case "$line" in *crash*) exit;; *bad*) echo '{"error":"ERROR: no"}';;
                *true*) echo "{\"video\":\"fast $n\"}";; *) echo "{\"video\":\"slow $n\"}";; esac; done"#]);
            Ok(command)
        })
        .unwrap()
    }

    fn video(text: &str) -> Answer {
        Answer::Video(text.into())
    }

    #[test]
    fn an_answer_is_asked_for_once() {
        let (service, _) = service();
        service.prepare("a");
        assert_eq!(service.answer("a"), video("fast 1"));
        assert_eq!(service.answer("a"), video("fast 1"));
        assert_eq!(service.answer("b"), video("fast 2"));
        assert_eq!(service.answer("bad"), Answer::Error("ERROR: no".into()));
    }

    #[test]
    fn a_video_that_does_not_play_is_asked_for_carefully_once() {
        let (service, _) = service();
        assert!(!service.try_carefully("a"));
        assert_eq!(service.answer("a"), video("fast 1"));
        assert!(service.try_carefully("a"));
        assert_eq!(service.answer("a"), video("slow 2"));
        assert!(!service.try_carefully("a"));
    }

    #[test]
    fn it_opens_again_after_a_crash_or_an_update() {
        let (service, _) = service();
        assert_eq!(service.answer("crash"), Answer::Nothing);
        assert_eq!(service.answer("a"), video("fast 1"));
        service.restart();
        assert_eq!(service.answer("a"), video("fast 1"));
        assert_eq!(service.answer("b"), video("fast 2"));
    }

    #[test]
    fn without_a_yt_dlp_that_stays_open_there_is_no_answer() {
        let (service, _) = Service::start(|| Ok(Command::new("true"))).unwrap();
        assert_eq!(service.answer("a"), Answer::Nothing);
        assert_eq!(service.answer("a"), Answer::Nothing);
    }

    #[test]
    fn only_who_knows_the_token_gets_an_answer() {
        let (_service, place) = service();
        let (port, token) = place.split_once(' ').unwrap();
        let ask = |token: &str, url: &str| {
            let mut stream = TcpStream::connect(format!("127.0.0.1:{port}")).unwrap();
            write!(stream, "{token}\n{url}\n").unwrap();
            let mut said = String::new();
            stream.read_to_string(&mut said).unwrap();
            said
        };
        assert_eq!(ask(token, "a"), "0 6\nfast 1");
        assert_eq!(ask(token, "bad"), "1 0\nERROR: no");
        assert_eq!(ask("other", "a"), "");
    }
}
