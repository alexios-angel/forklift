//! Reads command lines as LLVM's tools do: `-name`, `--name`, `-name=value` and `-name value`.

use std::collections::VecDeque;
use std::str::FromStr;

/// The arguments that are still to be read.
pub struct Options {
    tool: &'static str,
    args: VecDeque<String>,
    /// The option whose value follows its name directly, as in `-DNAME`.
    joined: Option<&'static str>,
}

/// One argument.
pub struct Given {
    /// The name without its dashes; empty for an argument that isn't an option.
    pub name: String,
    /// What stood after `=`, or the whole argument if it isn't an option.
    pub value: Option<String>,
}

impl Options {
    /// The arguments of a tool. The name is for messages.
    pub fn new(tool: &'static str, args: impl IntoIterator<Item = String>) -> Self {
        Self { tool, args: args.into_iter().collect(), joined: None }
    }
    /// Names the option whose value follows its name directly.
    pub fn with_joined(self, name: &'static str) -> Self {
        Self { joined: Some(name), ..self }
    }
    /// The value of an option, which is after `=` or the next argument.
    pub fn value(&mut self, given: &Given) -> Result<String, String> {
        let missing =
            || format!("{}: for the --{} option: requires a value!", self.tool, given.name);
        given.value.clone().or_else(|| self.args.pop_front()).ok_or_else(missing)
    }
    /// The number that an option is given.
    pub fn number<T: FromStr>(&mut self, given: &Given) -> Result<T, String> {
        let name = &given.name;
        let value = self.value(given)?;
        value.parse().map_err(|_| {
            format!(
                "{}: for the --{name} option: '{value}' value invalid for number argument!",
                self.tool
            )
        })
    }
    /// Whether an option is switched on.
    pub fn flag(&self, given: &Given) -> Result<bool, String> {
        match given.value.as_deref() {
            None | Some("" | "true" | "TRUE" | "True" | "1") => Ok(true),
            Some("false" | "FALSE" | "False" | "0") => Ok(false),
            Some(value) => Err(format!(
                "{}: for the --{} option: '{value}' is invalid value for boolean argument! Try 0 \
                 or 1",
                self.tool, given.name
            )),
        }
    }
    /// The message about an option that the tool doesn't have.
    pub fn unknown(&self, given: &Given) -> String {
        let tool = self.tool;
        let name = &given.name;
        format!("{tool}: Unknown command line argument '-{name}'.  Try: '{tool} --help'")
    }
}

impl Iterator for Options {
    type Item = Given;
    fn next(&mut self) -> Option<Given> {
        let arg = self.args.pop_front()?;
        let Some(name) = arg.strip_prefix('-').filter(|name| !name.is_empty()) else {
            return Some(Given { name: String::new(), value: Some(arg) });
        };
        let name = name.strip_prefix('-').unwrap_or(name);
        if let Some(joined) = self.joined
            && let Some(value) = name.strip_prefix(joined)
        {
            let value = (!value.is_empty()).then(|| value.to_owned());
            return Some(Given { name: joined.to_owned(), value });
        }
        let (name, value) = match name.split_once('=') {
            Some((name, value)) => (name, Some(value.to_owned())),
            None => (name, None),
        };
        Some(Given { name: name.to_owned(), value })
    }
}
