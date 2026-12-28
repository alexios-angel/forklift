//! `forklift opt`: reads modules, runs passes over them and prints them, with mlir-opt's options.

use std::io::{Read as _, Write as _};
use std::ops::Range;

use forklift_ir::Context;
use forklift_ir::body::{Body, OpRef};
use forklift_ir::dialect::Dialect;
use forklift_ir::location::{Diagnostic, Loc, Severity};
use forklift_ir::text::{PrintOptions, bytes_to_text, parse, parse_file, print_op, text_to_bytes};
use forklift_ir::verify::verify;

use crate::expected::Expected;
use crate::options::{Given, Options};

const TOOL: &str = "mlir-opt";
const SPLIT_MARKER: &str = "// -----";

#[derive(Default)]
struct Config {
    input: Option<String>,
    output: Option<String>,
    split: Option<String>,
    output_marker: Option<String>,
    verify_diagnostics: Option<bool>,
    allow_unregistered: bool,
    explicit_module: bool,
    verify_roundtrip: bool,
    skip_verify_on_parsing: bool,
    show_dialects: bool,
    hide_ops_in_errors: bool,
    print: PrintOptions,
}

fn read_options(args: impl IntoIterator<Item = String>) -> Result<Config, String> {
    let mut config = Config::default();
    let mut options = Options::new(TOOL, args);
    while let Some(given) = options.next() {
        if !read_print_option(&mut config.print, &mut options, &given)? {
            read_option(&mut config, &mut options, given)?;
        }
    }
    Ok(config)
}

/// Reads an option about printing. The result says whether it was one.
fn read_print_option(
    print: &mut PrintOptions,
    options: &mut Options,
    given: &Given,
) -> Result<bool, String> {
    let flag = match given.name.as_str() {
        "mlir-print-op-generic" => &mut print.generic,
        "mlir-print-debuginfo" => &mut print.locations,
        "mlir-pretty-debuginfo" => &mut print.pretty_locations,
        "mlir-print-local-scope" => &mut print.local_scope,
        "mlir-print-skip-regions" => &mut print.skip_regions,
        "mlir-print-value-users" => &mut print.value_users,
        "mlir-print-unique-ssa-ids" => &mut print.unique_ids,
        "mlir-use-nameloc-as-prefix" => &mut print.names_from_locations,
        "mlir-print-assume-verified" => &mut print.assume_verified,
        "mlir-elide-elementsattrs-if-larger" => {
            print.elide_elements_over = Some(options.number(given)?);
            return Ok(true);
        }
        "mlir-print-elementsattrs-with-hex-if-larger" => {
            let limit: i64 = options.number(given)?;
            print.hex_elements_over = usize::try_from(limit).ok();
            return Ok(true);
        }
        _ => return Ok(false),
    };
    *flag = options.flag(given)?;
    Ok(true)
}

fn read_option(config: &mut Config, options: &mut Options, given: Given) -> Result<(), String> {
    let flag = match given.name.as_str() {
        "" if config.input.is_some() => {
            return Err(format!("{TOOL}: Too many positional arguments specified!"));
        }
        "" => {
            config.input = given.value;
            return Ok(());
        }
        "o" => return options.value(&given).map(|path| config.output = Some(path)),
        "output-split-marker" => {
            return options.value(&given).map(|marker| config.output_marker = Some(marker));
        }
        "split-input-file" => {
            let marker = given.value.filter(|marker| !marker.is_empty());
            config.split = Some(marker.unwrap_or_else(|| SPLIT_MARKER.into()));
            return Ok(());
        }
        "verify-diagnostics" => {
            config.verify_diagnostics = Some(only_expected(&given)?);
            return Ok(());
        }
        "allow-unregistered-dialect" => &mut config.allow_unregistered,
        "no-implicit-module" => &mut config.explicit_module,
        "verify-roundtrip" => &mut config.verify_roundtrip,
        "mlir-very-unsafe-disable-verifier-on-parsing" => &mut config.skip_verify_on_parsing,
        "show-dialects" => &mut config.show_dialects,
        "mlir-print-op-on-diagnostic" => {
            config.hide_ops_in_errors = !options.flag(&given)?;
            return Ok(());
        }
        // The output doesn't depend on the number of threads, and there are no passes yet.
        "mlir-disable-threading" | "verify-each" => return options.flag(&given).map(drop),
        _ => return Err(options.unknown(&given)),
    };
    *flag = options.flag(&given)?;
    Ok(())
}

/// Reads whether `-verify-diagnostics` lets messages through that aren't expected.
fn only_expected(given: &Given) -> Result<bool, String> {
    match given.value.as_deref() {
        None | Some("" | "all") => Ok(false),
        Some("only-expected") => Ok(true),
        Some(value) => Err(format!(
            "{TOOL}: for the --verify-diagnostics option: Cannot find option named '{value}'!"
        )),
    }
}

/// The dialects that the tool knows.
fn dialects() -> Vec<Dialect> {
    vec![forklift_cf::dialect(), forklift_func::dialect(), forklift_ub::dialect()]
}

/// Runs the tool. The result says whether all went well.
pub fn run(args: impl IntoIterator<Item = String>) -> Result<bool, String> {
    let config = read_options(args)?;
    if config.show_dialects {
        let cx = Context::new(dialects());
        let mut names: Vec<_> = cx.dialects().iter().map(|d| d.name.as_str()).collect();
        names.sort_unstable();
        println!("Available Dialects: {}", names.join(","));
        return Ok(true);
    }
    let name = config.input.as_deref().unwrap_or("-");
    let bytes = read_input(name)?;
    let file = Tool {
        config: &config,
        name: if name == "-" { "<stdin>" } else { name },
        text: bytes_to_text(&bytes),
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
}

impl Tool<'_> {
    fn run(&self) -> (Vec<u8>, bool) {
        let mut expected = self.config.verify_diagnostics.map(|only_expected| {
            let mut expected = Expected::new(self.name, &self.text);
            expected.only_expected = only_expected;
            expected
        });
        let mut output = String::new();
        let mut good = true;
        let parts = match &self.config.split {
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
        }
        if let Some(mut expected) = expected {
            expected.finish(self.name, &self.text);
            eprint!("{}", expected.failures);
            good &= expected.failures.is_empty();
        }
        (text_to_bytes(&output), good)
    }
    /// Does all there is to do for one module of the file.
    fn part(&self, at: Range<usize>, out: &mut String, expected: Option<&mut Expected>) -> bool {
        let show_ops = expected.is_none() && !self.config.hide_ops_in_errors;
        let cx = Context::new(dialects())
            .with_unregistered(self.config.allow_unregistered)
            .with_ops_in_errors(show_ops, self.config.print.clone());
        match self.module(&cx, at) {
            Ok(text) => {
                *out += &text;
                true
            }
            Err(errors) => report(&cx, &errors, expected),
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
    /// Reads one module, checks it and prints it.
    fn module(&self, cx: &Context, part: Range<usize>) -> Result<String, Vec<Diagnostic>> {
        let config = self.config;
        let source = cx.add_source(self.name, &self.text);
        let body;
        let root = if config.explicit_module {
            let start = part.start;
            body = parse_file(cx, source, part)?;
            only_op(&body, Loc::place(source, start))?
        } else {
            body = parse(cx, source, part)?;
            body.op(body.root())
        };
        if !config.skip_verify_on_parsing {
            verify(cx, root).map_err(|error| vec![*error])?;
        }
        if config.verify_roundtrip {
            roundtrip(cx, root)?;
        }
        Ok(print_op(cx, root, &config.print) + "\n")
    }
}

/// Without the module that the reader puts around a file, there has to be one operation.
fn only_op(file: &Body, start: Loc) -> Result<OpRef<'_>, Vec<Diagnostic>> {
    let root = file.op(file.root());
    let block = file.single_block(root.regions()[0]);
    let ops: Vec<_> = block.iter().flat_map(|&block| file.block_ops(block)).collect();
    if let [only] = ops[..] {
        return Ok(file.op(only));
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

/// Shows errors, or compares them with those that were expected. The result says if all is well.
fn report(cx: &Context, errors: &[Diagnostic], expected: Option<&mut Expected>) -> bool {
    let Some(expected) = expected else {
        errors.iter().for_each(|error| eprint!("{}", error.render(cx)));
        return false;
    };
    let mut good = true;
    for error in errors {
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
