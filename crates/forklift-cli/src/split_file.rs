//! `forklift split-file`: writes the parts of a file, which lines such as `//--- name` begin, to
//! files of their own.
//!
//! Follows `llvm/utils/split-file/split-file.cpp` of LLVM 23.1.4.

use std::collections::BTreeMap;
use std::path::{Component, Path};

use crate::options::Options;

const TOOL: &str = "split-file";

struct Part<'a> {
    lines: Vec<&'a str>,
    /// How many empty lines keep the numbers of the lines as they were.
    leading: usize,
}

/// Runs the tool. The result is its exit code.
pub fn run(args: impl IntoIterator<Item = String>) -> Result<u8, String> {
    let mut paths = Vec::new();
    let mut leading = false;
    let mut options = Options::new(TOOL, args);
    while let Some(given) = options.next() {
        match given.name.as_str() {
            "" => paths.extend(given.value),
            "leading-lines" => leading = options.flag(&given)?,
            "no-leading-lines" => leading = !options.flag(&given)?,
            _ => return Err(options.unknown(&given)),
        }
    }
    let [input, folder] = &paths[..] else {
        return Err(format!("usage: {TOOL} [-leading-lines] <file> <folder>"));
    };
    let text = std::fs::read_to_string(input).map_err(|error| failed(input, &error))?;
    for (name, part) in split(input, &text)? {
        let empty = if leading { part.leading } else { 0 };
        write(&Path::new(folder).join(name), &("\n".repeat(empty) + &part.lines.concat()))
            .map_err(|error| failed(name, &error))?;
    }
    Ok(0)
}

fn failed(path: &str, error: &std::io::Error) -> String {
    format!("{TOOL}: error: {path}: {error}")
}

fn write(path: &Path, content: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(path.parent().unwrap_or(path))?;
    std::fs::write(path, content)
}

fn split<'a>(input: &str, text: &'a str) -> Result<BTreeMap<&'a str, Part<'a>>, String> {
    let mut parts: BTreeMap<&str, Part<'_>> = BTreeMap::new();
    let mut current = None;
    for (number, line) in (1..).zip(text.split_inclusive('\n')) {
        let Some(name) = part_name(line.trim_end_matches(['\r', '\n'])) else {
            let part = current.and_then(|name| parts.get_mut(name));
            part.into_iter().for_each(|part| part.lines.push(line));
            continue;
        };
        let inside = Path::new(name).components().all(|part| matches!(part, Component::Normal(_)));
        let wrong = if name.is_empty() {
            "empty part name".to_owned()
        } else if name.trim() != name {
            "part name cannot have leading or trailing space".to_owned()
        } else if !inside {
            format!("'{name}' isn't inside the folder")
        } else if parts.contains_key(name) {
            format!("'{}' occurs more than once", line.trim_end())
        } else {
            parts.insert(name, Part { lines: Vec::new(), leading: number });
            current = Some(name);
            continue;
        };
        return Err(format!("{input}:{number}: error: {wrong}"));
    }
    if parts.is_empty() {
        return Err(format!("{TOOL}: error: {input}: no part separator was found"));
    }
    Ok(parts)
}

/// The name in a line such as `//--- name` or `#--- name`.
fn part_name(line: &str) -> Option<&str> {
    let mark = line.strip_prefix("//").or_else(|| line.get(line.chars().next()?.len_utf8()..))?;
    mark.strip_prefix("--- ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_parts() {
        let parts = split("in", "before\n;--- a\n1\n2\n//--- b/c\n3").unwrap();
        assert_eq!(parts["a"].lines.concat(), "1\n2\n");
        assert_eq!(parts["b/c"].lines.concat(), "3");
        assert_eq!(parts["b/c"].leading, 5);
        assert!(split("in", "nothing").is_err());
        assert!(split("in", "#--- ../a\n").is_err());
        assert!(split("in", "#--- a\n#--- a\n").is_err());
    }
}
