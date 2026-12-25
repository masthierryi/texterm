//! A Typst that stays open between one compilation and the next.
//!
//! The simple way is to call `typst compile` each time: the program reads the fonts,
//! reads the document and typesets everything again. `typst watch` keeps in memory what
//! it already typeset and does again only what changed. In a text of 200 sections, from
//! 750 ms to about 125 ms, of which 100 are a fixed wait of Typst itself, and without
//! reading fonts from the disk.
//!
//! The idea: the process compiles by itself when a file changes; here only the
//! compilation that started after the requested save is waited for. In: the command and
//! the moment of the save; out: the messages, as the ones of `typst compile`. If the
//! process does not notice the change (a network folder, for example), who calls compiles
//! in the simple way and this one is no longer used.
//!
//! The process lives while somebody has a `Live`: dropping it ends Typst.
use super::Control;
use std::{
    ffi::OsString,
    io::{self, BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering::Relaxed},
        mpsc::{Receiver, RecvTimeoutError, channel},
    },
    time::{Duration, Instant},
};

/// How long to wait for Typst to notice a saved file, and to open the first time.
const NOTICE: Duration = Duration::from_millis(900);
const OPENING: Duration = Duration::from_secs(10);
/// The messages come right after the line that says how it ended.
const SILENCE: Duration = Duration::from_millis(40);

#[derive(Clone, Default)]
pub struct Live {
    state: Arc<Mutex<State>>,
    /// How long the last composition took, in milliseconds. Apart, because the screen reads
    /// it while the state waits for Typst.
    took: Arc<AtomicU64>,
}

#[derive(Default)]
struct State {
    watch: Option<Watch>,
    /// A command that did not notice a change.
    deaf: Option<Vec<OsString>>,
}

struct Watch {
    command: Vec<OsString>,
    child: Child,
    #[cfg(windows)]
    _job: std::os::windows::io::OwnedHandle,
    lines: Receiver<(Instant, String)>,
}

/// `compiled successfully in 24.83 ms`, or in seconds.
fn duration(state: &str) -> Option<u64> {
    let (_, time) = state.rsplit_once(" in ")?;
    let (number, unit) = time.trim().split_once(' ')?;
    let scale = match unit {
        "ms" => 1.,
        "s" => 1000.,
        _ => return (unit == "µs").then_some(1),
    };
    Some((number.parse::<f64>().ok()? * scale) as u64)
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Watch {
    fn open(mut cmd: Command, command: Vec<OsString>) -> io::Result<Self> {
        crate::network::confine(&mut cmd);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        let (mut child, _job) = super::process_tree::spawn(&mut cmd)?;
        #[cfg(not(windows))]
        let mut child = cmd.spawn()?;
        let output = child.stderr.take().expect("A pipe was asked for");
        let (send, lines) = channel();
        std::thread::spawn(move || {
            for bytes in BufReader::new(output).split(b'\n').map_while(Result::ok) {
                let line = String::from_utf8_lossy(&bytes);
                let line = line.trim_end_matches('\r').to_owned();
                if send.send((Instant::now(), line)).is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            command,
            child,
            #[cfg(windows)]
            _job,
            lines,
        })
    }

    /// Waits for the compilation that started after `since`.
    fn wait(
        &self,
        since: Instant,
        patience: Duration,
        control: &Control,
        took: &AtomicU64,
    ) -> io::Result<Option<(bool, String)>> {
        let asked = Instant::now();
        let mut started = None;
        // How it ended, the messages and until when to wait for one more.
        let mut end: Option<(bool, String, Instant)> = None;
        loop {
            if control.cancelled() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            match self.lines.recv_timeout(Duration::from_millis(5)) {
                Ok((at, line)) => {
                    // `[17:15:59] compiled with errors`
                    let state = line.split_once("] ").map_or("", |(_, state)| state);
                    if state.starts_with("compiling") {
                        (started, end) = (Some(at), None);
                    } else if state.starts_with("compiled") {
                        if let Some(time) = duration(state) {
                            took.store(time, Relaxed);
                        }
                        let has_more = !state.contains("successfully");
                        let until = if has_more { at + SILENCE } else { at };
                        end = Some((!state.contains("error"), String::new(), until));
                    } else if let Some((_, text, last)) = &mut end
                        && !line.is_empty()
                        && !line.starts_with("watching ")
                        && !line.starts_with("writing to ")
                    {
                        text.push_str(&line);
                        text.push('\n');
                        *last = at + SILENCE;
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return Ok(None),
                Err(RecvTimeoutError::Timeout) => {}
            }
            let is_ours = started.is_some_and(|at| at >= since);
            if is_ours && end.as_ref().is_some_and(|end| end.2 <= Instant::now()) {
                let (is_good, text, _) = end.expect("Just seen");
                return Ok(Some((is_good, text)));
            }
            if !is_ours && asked.elapsed() > patience {
                return Ok(None);
            }
        }
    }
}

impl Live {
    /// How long typing has to rest before showing the result: about what it costs, so that a
    /// short document follows the fingers and a long one does not run behind them.
    pub fn pause(&self) -> Duration {
        Duration::from_millis((2 * self.took.load(Relaxed)).clamp(60, 250))
    }

    /// Nothing when it is necessary to compile in the simple way.
    pub fn compile(
        &self,
        cmd: Command,
        since: Instant,
        control: &Control,
    ) -> io::Result<Option<(bool, String)>> {
        let mut state = self.state.lock().unwrap();
        let mut command = vec![cmd.get_program().to_owned()];
        command.extend(cmd.get_args().map(ToOwned::to_owned));
        if state.deaf.as_ref() == Some(&command) {
            return Ok(None);
        }
        let is_same = state.watch.as_mut().is_some_and(|watch| {
            watch.command == command && matches!(watch.child.try_wait(), Ok(None))
        });
        if !is_same {
            // The old one writes to the same file: it leaves before the new one enters.
            state.watch = None;
            state.watch = Some(Watch::open(cmd, command.clone())?);
        }
        let watch = state.watch.as_ref().expect("Just opened");
        let patience = if is_same { NOTICE } else { OPENING };
        let found = watch.wait(since, patience, control, &self.took);
        if matches!(found, Ok(None)) {
            state.watch = None;
            // A save in the instant between two compilations may be missed. Only a new
            // process that notices nothing is in a folder where none ever will.
            state.deaf = (!is_same).then_some(command);
        }
        found
    }
}

#[test]
#[ignore = "Requires Typst"]
fn only_what_changed_is_compiled_again() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("ação 🙂.typ");
    let pdf = dir.path().join("saida.pdf");
    let program = crate::programs::find("typst", "").expect("Typst on PATH");
    let live = Live::default();
    let compile = |since: Instant| {
        let mut cmd = Command::new(&program);
        cmd.args(["watch", "--diagnostic-format", "short"]);
        cmd.arg(&source).arg(&pdf);
        live.compile(cmd, since, &Control::default()).unwrap()
    };
    let text = "#set heading(numbering: \"1.\")\n".to_owned() + &"= Seção\nUm texto.\n".repeat(200);
    let save = |text: &str| {
        let since = Instant::now();
        std::fs::write(&source, text).unwrap();
        since
    };
    let since = save(&text);
    assert_eq!(compile(since), Some((true, String::new())));
    for number in 0..3 {
        // Typst watches the files again only after it says that it finished.
        std::thread::sleep(Duration::from_millis(100));
        let since = save(&format!("{text}\nmais {number}"));
        let found = compile(since);
        println!("{:?}", since.elapsed());
        assert_eq!(found, Some((true, String::new())));
    }
    println!("pause of {:?}", live.pause());
    std::thread::sleep(Duration::from_millis(100));
    let since = save(&format!("{text}\n#naoexiste\n"));
    let (is_good, problems) = compile(since).unwrap();
    assert!(
        !is_good && problems.contains(":403:1: error: unknown variable"),
        "{problems}"
    );
    let since = save(&text);
    assert!(compile(since).unwrap().0 && pdf.is_file());
    // Nobody saved: this process has nothing to say, and the next one starts again.
    assert_eq!(compile(Instant::now()), None);
    assert_eq!(compile(Instant::now()), Some((true, String::new())));
}

#[test]
fn the_pause_follows_the_time_it_takes() {
    assert_eq!(duration("compiled successfully in 24.83 ms"), Some(24));
    assert_eq!(duration("compiled with warnings in 1.5 s"), Some(1500));
    assert_eq!(duration("compiled with errors"), None);
    let live = Live::default();
    assert_eq!(live.pause(), Duration::from_millis(60));
    live.took.store(80, Relaxed);
    assert_eq!(live.pause(), Duration::from_millis(160));
    live.took.store(1500, Relaxed);
    assert_eq!(live.pause(), Duration::from_millis(250));
}
