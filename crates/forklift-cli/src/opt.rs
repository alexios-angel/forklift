//! `forklift opt`: reads modules, runs passes over them and prints them, with mlir-opt's options.

use std::io::{Read as _, Write as _};
use std::ops::Range;

use clap::{Args, ValueEnum};
use forklift_ir::Context;
use forklift_ir::body::{Body, OpId, OpRef};
use forklift_ir::dialect::Dialect;
use forklift_ir::location::{Diagnostic, Loc, Severity};
use forklift_ir::text::{PrintOptions, bytes_to_text, parse, parse_file, print_op, text_to_bytes};
use forklift_ir::verify::verify;
use forklift_passes::pipeline::Registry;
use forklift_passes::run::Settings;

use crate::expected::Expected;
use crate::options::number;
use crate::passes::PassArgs;

const TOOL: &str = "mlir-opt";
const SPLIT_MARKER: &str = "// -----";

/// The options of the tool.
#[derive(Args)]
pub struct Config {
    /// The file to read; standard input if it is `-` or left out
    #[arg(value_name = "FILE")]
    input: Option<String>,
    /// The file to write, instead of standard output
    #[arg(short, value_name = "FILE")]
    output: Option<String>,
    /// Take the input apart at such lines, and treat each part as a file of its own
    #[arg(long = "split-input-file", value_name = "LINE", num_args = 0..=1, require_equals = true)]
    #[arg(default_missing_value = SPLIT_MARKER)]
    split: Option<String>,
    /// The line to write between the parts of the output
    #[arg(long = "output-split-marker", value_name = "LINE")]
    output_marker: Option<String>,
    /// Compare the messages with those that comments in the input expect
    #[arg(long, value_name = "WHICH", num_args = 0..=1, require_equals = true)]
    #[arg(default_missing_value = "all")]
    verify_diagnostics: Option<Expect>,
    /// Let operations, types and attributes of unknown dialects in
    #[arg(long = "allow-unregistered-dialect")]
    allow_unregistered: bool,
    /// Don't put a module around the input; it has to be one operation
    #[arg(long = "no-implicit-module")]
    explicit_module: bool,
    /// Print the module, read it again, and check that it is still the same
    #[arg(long)]
    verify_roundtrip: bool,
    /// Don't check the module after it is read
    #[arg(long = "mlir-very-unsafe-disable-verifier-on-parsing")]
    skip_verify_on_parsing: bool,
    /// Print the names of all dialects, and do nothing else
    #[arg(long)]
    show_dialects: bool,
    /// Show the operation that a message is about
    #[arg(long = "mlir-print-op-on-diagnostic", default_value = "true")]
    ops_in_errors: bool,
    /// Use one thread. The output is the same with any number of them
    #[arg(long = "mlir-disable-threading")]
    one_thread: bool,
    /// Check the module after each pass
    #[arg(long = "verify-each", default_value = "true")]
    verify_each: bool,
    #[command(flatten)]
    print: Print,
    #[command(flatten)]
    passes: PassArgs,
}

/// Which messages `--verify-diagnostics` is about.
#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Expect {
    /// Every message has to be expected
    All,
    /// Others may come too
    OnlyExpected,
}

/// How to print.
#[derive(Args)]
struct Print {
    /// Print every operation in the generic form, `"name"(...)`
    #[arg(long = "mlir-print-op-generic")]
    generic: bool,
    /// Print where things came from
    #[arg(long = "mlir-print-debuginfo")]
    locations: bool,
    /// Print where things came from in a form for people, which can't be read again
    #[arg(long = "mlir-pretty-debuginfo")]
    pretty_locations: bool,
    /// Print all attributes and types in place, without short names for them
    #[arg(long = "mlir-print-local-scope")]
    local_scope: bool,
    /// Print `{...}` for each region
    #[arg(long = "mlir-print-skip-regions")]
    skip_regions: bool,
    /// Add comments that tell who uses each value
    #[arg(long = "mlir-print-value-users")]
    value_users: bool,
    /// Use each number for one value only in the whole module
    #[arg(long = "mlir-print-unique-ssa-ids")]
    unique_ids: bool,
    /// Name values after their locations
    #[arg(long = "mlir-use-nameloc-as-prefix")]
    names_from_locations: bool,
    /// Print the dialects' own syntax without a check first
    #[arg(long = "mlir-print-assume-verified")]
    assume_verified: bool,
    /// Leave out the numbers of `dense` attributes with more elements than this
    #[arg(long = "mlir-elide-elementsattrs-if-larger", value_name = "N")]
    #[arg(value_parser = number::<usize>)]
    elide_elements_over: Option<usize>,
    /// Print `dense` attributes with more elements than this in hexadecimal; -1 for none
    #[arg(long = "mlir-print-elementsattrs-with-hex-if-larger", value_name = "N")]
    #[arg(default_value = "100", value_parser = number::<i64>)]
    hex_elements_over: i64,
}

impl Print {
    fn options(&self) -> PrintOptions {
        PrintOptions {
            generic: self.generic,
            locations: self.locations,
            pretty_locations: self.pretty_locations,
            local_scope: self.local_scope,
            skip_regions: self.skip_regions,
            value_users: self.value_users,
            unique_ids: self.unique_ids,
            names_from_locations: self.names_from_locations,
            assume_verified: self.assume_verified,
            elide_elements_over: self.elide_elements_over,
            hex_elements_over: usize::try_from(self.hex_elements_over).ok(),
            ..PrintOptions::default()
        }
    }
}

/// All dialects, and in a build for MLIR's own test files their `test` dialect too.
fn dialects() -> Vec<Dialect> {
    #[allow(unused_mut)] // Only the feature adds to it.
    let mut all = forklift_all::dialects();
    #[cfg(feature = "mlir-test")]
    all.extend([forklift_test::dialect(), forklift_test::second_dialect()]);
    all
}

/// All passes, and in a build for MLIR's own test files the test passes too.
pub fn passes() -> Registry {
    #[allow(unused_mut)] // Only the other build adds to it.
    let mut all = forklift_all::passes();
    #[cfg(feature = "mlir-test")]
    all.passes.extend(forklift_test::passes().into_iter().map(Into::into));
    all
}

/// Runs the tool. The result says whether all went well.
pub fn run(config: &Config) -> Result<bool, String> {
    if config.show_dialects {
        let cx = Context::new(dialects());
        let mut names: Vec<_> = cx.dialects().map(|d| d.name.as_str()).collect();
        names.sort_unstable();
        println!("Available Dialects: {}", names.join(","));
        return Ok(true);
    }
    let name = config.input.as_deref().unwrap_or("-");
    let bytes = read_input(name)?;
    let file = Tool {
        config,
        name: if name == "-" { "<stdin>" } else { name },
        text: bytes_to_text(&bytes),
        print: config.print.options(),
        dialects: dialects(),
        registry: passes(),
    };
    let (output, good) = file.run();
    let failed = |error| format!("{TOOL}: can't write the output: {error}");
    match config.output.as_deref() {
        None | Some("-") => std::io::stdout().write_all(&output).map_err(failed)?,
        Some(path) if good => std::fs::write(path, &output).map_err(failed)?,
        Some(_) => {}
    }
    Ok(good)
}

fn read_input(name: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let read = if name == "-" {
        std::io::stdin().read_to_end(&mut bytes).map(|_| bytes)
    } else {
        std::fs::read(name)
    };
    read.map_err(|error| {
        let reason = match error.kind() {
            std::io::ErrorKind::NotFound => "No such file or directory".to_owned(),
            _ => error.to_string(),
        };
        format!("cannot open input file '{name}': {reason}")
    })
}

struct Tool<'a> {
    config: &'a Config,
    name: &'a str,
    text: String,
    print: PrintOptions,
    /// They are read once, since a file can have hundreds of modules.
    dialects: Vec<Dialect>,
    registry: Registry,
}

impl Tool<'_> {
    fn run(&self) -> (Vec<u8>, bool) {
        let mut expected = self.config.verify_diagnostics.map(|which| {
            let mut expected = Expected::new(self.name, &self.text);
            expected.only_expected = which == Expect::OnlyExpected;
            expected
        });
        let mut output = String::new();
        let mut good = true;
        let parts = match &self.config.split {
            Some(marker) if marker.is_empty() => split(&self.text, SPLIT_MARKER, |_| {}),
            Some(marker) => split(&self.text, marker, |at| self.near_miss(at)),
            None => std::iter::once(0..self.text.len()).collect(),
        };
        let default_marker = self.config.split.as_ref().map_or("", |_| SPLIT_MARKER);
        let marker = self.config.output_marker.as_deref().unwrap_or(default_marker);
        for (number, part) in parts.into_iter().enumerate() {
            if number > 0 {
                output += marker;
                output.push('\n');
            }
            good &= self.part(part, &mut output, expected.as_mut());
            // What passes print themselves goes to the same place, and in the same order.
            if self.config.output.as_deref().is_none_or(|path| path == "-") {
                let _ = std::io::stdout().write_all(&text_to_bytes(&std::mem::take(&mut output)));
            }
        }
        if let Some(mut expected) = expected {
            expected.finish(self.name, &self.text);
            eprint!("{}", expected.failures);
            good &= expected.failures.is_empty();
        }
        (text_to_bytes(&output), good)
    }
    /// Does all there is to do for one module of the file.
    fn part(
        &self,
        at: Range<usize>,
        out: &mut String,
        mut expected: Option<&mut Expected>,
    ) -> bool {
        let show_ops = expected.is_none() && self.config.ops_in_errors;
        let cx = Context::new(self.dialects.clone())
            .with_unregistered(self.config.allow_unregistered)
            .with_ops_in_errors(show_ops, self.print.clone());
        let result = self.module(&cx, at);
        // A pass may complain and still succeed.
        let is_free = expected.is_none();
        let good = report(&cx, &cx.take_remarks(), expected.as_deref_mut()) || is_free;
        match result {
            Ok(text) => {
                *out += &text;
                good
            }
            Err(errors) => report(&cx, &errors, expected) && good && !is_free,
        }
    }
    fn near_miss(&self, at: usize) {
        let before = &self.text[..at];
        let start = before.rfind('\n').map_or(0, |end| end + 1);
        let line = self.text[start..].lines().next().unwrap_or("");
        let (number, column) = (before.matches('\n').count() + 1, at - start + 1);
        eprintln!(
            "{}:{number}:{column}: warning: near miss with file split marker\n{line}\n{:>column$}",
            self.name, "^"
        );
    }
    /// Reads one module, checks it, runs the passes and prints it.
    fn module(&self, cx: &Context, part: Range<usize>) -> Result<String, Vec<Diagnostic>> {
        let config = self.config;
        let source = cx.add_source(self.name, &self.text);
        let (mut body, op);
        if config.explicit_module {
            let start = part.start;
            body = parse_file(cx, source, part)?;
            op = only_op(&body, Loc::place(source, start))?;
        } else {
            body = parse(cx, source, part)?;
            op = body.root();
        }
        if !config.skip_verify_on_parsing {
            verify(cx, body.op(op)).map_err(|error| vec![*error])?;
        }
        if config.verify_roundtrip {
            roundtrip(cx, body.op(op))?;
        }
        let threads = if config.one_thread { 1 } else { Settings::default().threads };
        let settings = Settings { check: config.verify_each, threads, ..Settings::default() };
        config.passes.run(cx, &self.registry, &settings, &mut body, op)?;
        Ok(print_op(cx, body.op(op), &self.print) + "\n")
    }
}

/// Without the module that the reader puts around a file, there has to be one operation.
fn only_op(file: &Body, start: Loc) -> Result<OpId, Vec<Diagnostic>> {
    let root = file.op(file.root());
    let block = file.single_block(root.regions()[0]);
    let ops: Vec<_> = block.iter().flat_map(|&block| file.block_ops(block)).collect();
    if let [only] = ops[..] {
        return Ok(only);
    }
    let count = ops.len();
    let message = format!("source must contain a single top-level operation, found: {count}");
    Err(vec![*Diagnostic::error(start, message)])
}

/// Prints a module, reads it back, and compares the two.
fn roundtrip(cx: &Context, root: OpRef<'_>) -> Result<(), Vec<Diagnostic>> {
    let options = PrintOptions { generic: true, locations: true, ..PrintOptions::default() };
    let first = print_op(cx, root, &options);
    let source = cx.add_source("<roundtrip>", &first);
    let again = parse(cx, source, 0..first.len())?;
    let second = print_op(cx, again.op(again.root()), &options);
    if first == second {
        return Ok(());
    }
    let message = format!(
        "textual roundTrip testing roundtripped module differs from reference:\n<<<<<<Reference\n\
         {first}\n=====\n{second}\n>>>>>roundtripped\n"
    );
    Err(vec![*root.op_error(cx, &message)])
}

/// Shows errors and remarks, or compares them with those that were expected. The result says if all
/// is well.
fn report(cx: &Context, errors: &[Diagnostic], expected: Option<&mut Expected>) -> bool {
    let Some(expected) = expected else {
        for error in errors.iter().filter(|error| !show_text(error)) {
            eprint!("{}", error.render(cx));
        }
        return errors.iter().all(|error| error.severity != Severity::Error);
    };
    let mut good = true;
    for error in errors {
        if show_text(error) {
            continue;
        }
        let main = (error.severity, error.loc, &error.message);
        let notes = error.notes.iter().map(|(loc, text)| (Severity::Note, *loc, text));
        for (severity, loc, text) in std::iter::once(main).chain(notes) {
            let Some(problem) = expected.see(severity, loc.line(cx), text) else { continue };
            eprint!("{}", Diagnostic::error(loc, problem).render(cx));
            good = false;
        }
        good &= report(cx, &error.more, Some(expected));
    }
    good
}

/// Shows what isn't about a place in the module. The result says if it was that.
fn show_text(message: &Diagnostic) -> bool {
    match message.severity {
        Severity::Plain => eprint!("{}", message.message),
        Severity::Output => print!("{}", message.message),
        _ => return false,
    }
    true
}

/// Cuts a file at the lines that consist of a marker, as `splitAndProcessBuffer` does in
/// `mlir/lib/Support/ToolUtilities.cpp` of LLVM 23.1.4.
fn split(text: &str, marker: &str, near_miss: impl Fn(usize)) -> Vec<Range<usize>> {
    // The search leaves out the end of the marker, to find those that are nearly right.
    let cut = marker.len().saturating_sub(2);
    let (search, end) = marker.split_at(if marker.is_char_boundary(cut) { cut } else { 0 });
    let mut parts = Vec::new();
    let mut start = 0;
    for (at, _) in text.match_indices(search) {
        let after = at + search.len();
        // MLIR skips empty parts at the start.
        if at == start && parts.is_empty() && start == 0 {
            start = after;
            continue;
        }
        let rest = &text[after..];
        if rest.starts_with(end) && rest.len() > end.len() && !rest[end.len()..].starts_with('0') {
            parts.push(start..at);
            start = after + end.len();
        } else {
            near_miss(after);
        }
    }
    if start < text.len() {
        parts.push(start..text.len());
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits() {
        let parts = |text: &'static str| -> Vec<_> {
            split(text, SPLIT_MARKER, |_| {}).into_iter().map(|part| &text[part]).collect()
        };
        assert_eq!(parts("a\n// -----\nb\n// -----\n"), ["a\n", "\nb\n", "\n"]);
        assert_eq!(parts("a\n// ----\nb"), ["a\n// ----\nb"]);
        assert_eq!(parts(""), [""; 0]);
        assert_eq!(parts("a\n// -----"), ["a\n// -----"]);
    }
}
