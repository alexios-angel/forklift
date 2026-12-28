//! Which names values and blocks can have. The rules are xDSL's: a name is one that a text can use,
//! without the number that a printer puts after it to tell two apart.

use std::ffi::CStr;

use forklift_ir::data::Str;
use pyo3::exceptions::{PyDeprecationWarning, PyValueError};
use pyo3::prelude::*;

use crate::state::cx;

/// Whether a text can use it as a name: a number, or letters, digits and `$._-` that don't begin
/// with a digit.
pub fn is_spelling(name: &str) -> bool {
    let is_letter = |b: u8| b.is_ascii_alphabetic() || b"$._-".contains(&b);
    match name.as_bytes() {
        [] => false,
        [first, rest @ ..] if is_letter(*first) => {
            rest.iter().all(|&b| is_letter(b) || b.is_ascii_digit())
        }
        digits => digits.iter().all(u8::is_ascii_digit),
    }
}

/// The name without the numbers at its end that are set off by `_`.
fn without_number(name: &str) -> &str {
    let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
    match stem.strip_suffix('_') {
        Some(shorter) if stem.len() < name.len() => without_number(shorter),
        _ => name,
    }
}

pub fn is_hint(name: &str, is_default: fn(&str) -> bool) -> bool {
    let is_number = |name: &str| name.bytes().all(|b| b.is_ascii_digit());
    name.is_empty()
        || is_spelling(name)
            && !is_number(name)
            && !is_default(name)
            && without_number(name) == name
}

pub fn hint_in(name: &str, is_default: fn(&str) -> bool) -> &str {
    let stem = without_number(name);
    if is_hint(stem, is_default) { stem } else { "" }
}

/// What is kept of a name in a text.
pub fn kept(name: &str, is_block: bool) -> &str {
    hint_in(name, if is_block { is_default_block } else { |_| false })
}

/// Whether it is a name that blocks get without having one.
pub fn is_default_block(name: &str) -> bool {
    let number = name.strip_prefix("bb").unwrap_or("");
    !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
}

/// Says that something is only there for code that was written for an older xDSL.
pub fn warn(py: Python<'_>, message: &CStr) -> PyResult<()> {
    PyErr::warn(py, &py.get_type::<PyDeprecationWarning>(), message, 1)
}

/// The part of a name that can be kept, or nothing for nothing, which older code asks for.
pub fn maybe_hint<'a>(
    py: Python<'_>,
    name: Option<&'a str>,
    is_default: fn(&str) -> bool,
) -> PyResult<Option<&'a str>> {
    if name.is_none() {
        warn(
            py,
            c"Passing None to extract_valid_name_hint is deprecated. Use an empty string instead.",
        )?;
    }
    Ok(name.map(|name| hint_in(name, is_default)))
}

/// The name as it is kept, if a value or a block can have it.
pub fn checked(
    py: Python<'_>,
    name: Option<&str>,
    what: &str,
    is_default: fn(&str) -> bool,
) -> PyResult<Option<Str>> {
    let Some(name) = name else {
        warn(py, c"Setting name_hint to None is deprecated. Use an empty string instead.")?;
        return Ok(None);
    };
    if !is_hint(name, is_default) {
        return Err(PyValueError::new_err(format!("Invalid {what} name hint `{name}`.")));
    }
    Ok((!name.is_empty()).then(|| cx().str(name)))
}
