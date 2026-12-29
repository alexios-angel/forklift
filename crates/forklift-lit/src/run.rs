//! Runs the commands of a test.

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{PipeReader, PipeWriter, Read as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ExitStatus, Stdio};
use std::thread::{JoinHandle, spawn};
use std::time::{Duration, Instant};

use crate::shell::{Command, Join, Redirect, Stream, parse};

/// Programs of the system that a test may use.
const SYSTEM: [&str; 14] = [
    "awk", "cat", "cmp", "cp", "diff", "echo", "mkdir", "printf", "python3", "rm", "sed", "test",
    "tr", "true",
];
/// The most of each output that is kept.
const MAX_OUTPUT: u64 = 1 << 24;

/// How a test finds its programs, and how long it may take.
pub struct Tools {
    /// The words that stand for the name of a tool, such as `forklift opt` for `mlir-opt`.
    pub commands: BTreeMap<String, Vec<String>>,
    /// The most time for all commands of a test.
    pub timeout: Duration,
}

/// The shell of one test.
pub struct Shell<'a> {
    pub tools: &'a Tools,
    pub folder: &'a Path,
    pub environment: BTreeMap<String, String>,
    pub end: Instant,
    /// What the commands printed, for the report.
    pub log: String,
}

/// A program that runs, with what is needed once it ends.
struct Running {
    child: Child,
    words: String,
    /// Whether `not` stands before it.
    not: bool,
    /// The pipe that it reads. It stays open here, because the program before it would be killed
    /// for writing to a closed pipe if this one ends without reading everything.
    input: Option<PipeReader>,
    output: Option<JoinHandle<String>>,
    errors: JoinHandle<String>,
}

/// The file or pipe that a stream of a program is connected to.
enum Sink {
    Pipe(PipeWriter),
    File(File),
}

impl Sink {
    fn copy(&self) -> std::io::Result<Self> {
        Ok(match self {
            Self::Pipe(pipe) => Self::Pipe(pipe.try_clone()?),
            Self::File(file) => Self::File(file.try_clone()?),
        })
    }
}

impl From<Sink> for Stdio {
    fn from(sink: Sink) -> Self {
        match sink {
            Sink::Pipe(pipe) => pipe.into(),
            Sink::File(file) => file.into(),
        }
    }
}

/// Reads a pipe to its end, so that the program behind it never has to wait.
fn drain(pipe: PipeReader) -> JoinHandle<String> {
    spawn(move || {
        let mut text = Vec::new();
        let mut kept = pipe.take(MAX_OUTPUT);
        // What was read before a problem is all that there is to show.
        let _ = kept.read_to_end(&mut text);
        let _ = std::io::copy(kept.get_mut(), &mut std::io::sink());
        String::from_utf8_lossy(&text).into_owned()
    })
}

impl Shell<'_> {
    /// Runs a line. The result says whether it did what it should.
    pub fn run(&mut self, text: &str) -> Result<bool, String> {
        let line = parse(text)?;
        let mut good = self.pipeline(&line.first)?;
        for (join, commands) in &line.rest {
            if *join == Join::Always || good == (*join == Join::IfGood) {
                good = self.pipeline(commands)?;
            }
        }
        Ok(good)
    }
    fn pipeline(&mut self, commands: &[Command]) -> Result<bool, String> {
        if let [Command { words, .. }] = commands
            && words[0] == "export"
        {
            let (name, value) = words[1..]
                .first()
                .and_then(|word| word.split_once('='))
                .ok_or("'export' needs a name and a value")?;
            self.environment.insert(name.to_owned(), value.to_owned());
            return Ok(true);
        }
        let mut running = Vec::new();
        let result = self.start(commands, &mut running);
        let mut good = result.is_ok();
        let mut logs = Vec::new();
        // From last to first: once a program ended, the rest of its input can be thrown away.
        for program in running.into_iter().rev() {
            let (as_expected, log) = self.finish(program, result.is_err());
            good &= as_expected;
            logs.push(log);
        }
        self.log.extend(logs.into_iter().rev());
        result.map(|()| good)
    }
    /// Starts all programs of a pipeline.
    fn start(&self, commands: &[Command], running: &mut Vec<Running>) -> Result<(), String> {
        let mut input = None;
        for (number, command) in commands.iter().enumerate() {
            let (reader, writer) = std::io::pipe().map_err(|error| error.to_string())?;
            let mut program = self.launch(command, input, writer)?;
            if number + 1 == commands.len() {
                program.output = Some(drain(reader));
                input = None;
            } else {
                input = Some(reader);
            }
            running.push(program);
        }
        Ok(())
    }
    fn launch(
        &self,
        command: &Command,
        input: Option<PipeReader>,
        output: PipeWriter,
    ) -> Result<Running, String> {
        let failed = |error: std::io::Error| format!("{}: {error}", command.words.join(" "));
        let (mut process, not) = self.process(&command.words)?;
        let (reader, errors) = std::io::pipe().map_err(failed)?;
        let copy = input.as_ref().map(PipeReader::try_clone).transpose().map_err(failed)?;
        let stdin = copy.map_or_else(Stdio::null, Stdio::from);
        self.connect(&mut process, command, stdin, (output, errors)).map_err(failed)?;
        let child = process.spawn().map_err(failed)?;
        let words = command.words.join(" ");
        Ok(Running { child, words, not, input, output: None, errors: drain(reader) })
    }
    /// Reads the words of a command. The second result says whether `not` stands before it.
    fn process(&self, mut words: &[String]) -> Result<(std::process::Command, bool), String> {
        let mut environment = self.environment.clone();
        let mut not = false;
        while let Some(first) = words.first() {
            words = match first.as_str() {
                "env" => change_environment(&words[1..], &mut environment),
                "not" | "!" => {
                    not = !not;
                    &words[1..]
                }
                _ => break,
            };
        }
        let (name, arguments) = words.split_first().ok_or("a command is missing")?;
        let known = self.tools.commands.get(name);
        if name == "--crash" {
            return Err("'not --crash' isn't supported".to_owned());
        }
        if known.is_none() && !SYSTEM.contains(&name.as_str()) {
            return Err(format!("'{name}' isn't a program that tests may use"));
        }
        let single = std::slice::from_ref(name);
        let command = known.map_or(single, Vec::as_slice);
        let (program, first) = command.split_first().ok_or("a tool has no command")?;
        let mut process = std::process::Command::new(program);
        process.args(first).args(arguments);
        process.env_clear().envs(&environment).current_dir(self.folder);
        Ok((process, not))
    }
    /// Connects the streams of a program to pipes and files.
    fn connect(
        &self,
        process: &mut std::process::Command,
        command: &Command,
        mut input: Stdio,
        (output, errors): (PipeWriter, PipeWriter),
    ) -> std::io::Result<()> {
        let (mut output, mut errors) = (Sink::Pipe(output), Sink::Pipe(errors));
        for redirect in &command.redirects {
            match redirect {
                Redirect::Input(path) => input = File::open(self.folder.join(path))?.into(),
                Redirect::ErrorsToOutput => errors = output.copy()?,
                Redirect::Output { stream, path, append } => {
                    let mut options = OpenOptions::new();
                    options.create(true).write(true).append(*append).truncate(!append);
                    let file = Sink::File(options.open(self.folder.join(path))?);
                    match stream {
                        Stream::Output => output = file,
                        Stream::Errors => errors = file,
                        Stream::Both => (output, errors) = (file.copy()?, file),
                    }
                }
            }
        }
        process.stdin(input).stdout(output).stderr(errors);
        Ok(())
    }
    /// Waits for a program and notes what it did. The result says whether it did what it should.
    fn finish(&self, mut program: Running, stop: bool) -> (bool, String) {
        let status = wait(&mut program.child, if stop { Instant::now() } else { self.end });
        if let Some(mut input) = program.input {
            // The program before it may never close the pipe, so nothing waits for this.
            spawn(move || std::io::copy(&mut input, &mut std::io::sink()));
        }
        let output = program.output.map(|output| output.join().unwrap_or_default());
        let errors = program.errors.join().unwrap_or_default();
        let mut log = format!("$ {}\n{}{errors}", program.words, output.unwrap_or_default());
        let (good, ending) = match status {
            None => (false, "it took too long".to_owned()),
            Some(status) => match status.code() {
                Some(code) => ((code == 0) != program.not, format!("exit code {code}")),
                None => (false, status.to_string()),
            },
        };
        if !good {
            log += &format!("# failed: {ending}\n");
        }
        (good, log)
    }
}

/// Waits until a program ends, or stops it if it takes too long.
fn wait(child: &mut Child, end: Instant) -> Option<ExitStatus> {
    let mut pause = Duration::from_micros(200);
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return Some(status);
        }
        if Instant::now() >= end {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(5));
    }
}

/// Reads the words of `env` up to the command that it runs.
fn change_environment<'a>(
    mut words: &'a [String],
    environment: &mut BTreeMap<String, String>,
) -> &'a [String] {
    loop {
        words = match words {
            [option, rest @ ..] if option == "-i" => {
                environment.clear();
                rest
            }
            [option, name, rest @ ..] if option == "-u" => {
                environment.remove(name);
                rest
            }
            [word, rest @ ..] if let Some((name, value)) = word.split_once('=') => {
                environment.insert(name.to_owned(), value.to_owned());
                rest
            }
            _ => return words,
        }
    }
}

/// The folder in which a test runs, and the start of the names of its temporary files.
pub fn places(work: &Path, name: &str) -> std::io::Result<(PathBuf, PathBuf)> {
    let path = work.join(name);
    let folder = path.parent().unwrap_or(work).to_owned();
    let output = folder.join("Output");
    std::fs::create_dir_all(&output)?;
    let file = path.file_name().unwrap_or_default();
    Ok((folder, output.join(file)))
}

#[cfg(all(test, unix))] // The command refuses to run tests on Windows.
mod tests {
    use super::*;

    #[test]
    fn runs_lines() {
        let folder = std::env::temp_dir().join(format!("forklift-lit-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("large"), "0123456789\n".repeat(100_000)).unwrap();
        let tools = Tools { commands: BTreeMap::new(), timeout: Duration::from_secs(30) };
        let run = |text: &str| {
            let environment = std::env::vars().collect();
            let end = Instant::now() + tools.timeout;
            let mut shell =
                Shell { tools: &tools, folder: &folder, environment, end, log: String::new() };
            shell.run(text)
        };
        // A program that doesn't read its input is no problem for the one that writes it.
        assert_eq!(run("cat large | true"), Ok(true));
        assert_eq!(run("not cat missing 2>&1 | tr a-z A-Z > out && cmp out out"), Ok(true));
        assert_eq!(run("cat missing | true"), Ok(false));
        assert_eq!(run("not true || env A=b printf x >> out"), Ok(true));
        assert_eq!(run("true && test a = b"), Ok(false));
        assert_eq!(run("true ; test a = b"), Ok(false));
        assert_eq!(run("test a = b ; true"), Ok(true));
        assert!(run("curl x").is_err());
        assert!(std::fs::read_to_string(folder.join("out")).unwrap().ends_with("\nx"));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
