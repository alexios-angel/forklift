//! Which names values and blocks can have. The rules are xDSL's: a name is one that a text can use,
//! without the number that a printer puts after it to tell two apart.

use forklift_ir::data::Str;
use pyo3::exceptions::PyValueError;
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

/// The name as it is kept, if a value or a block can have it.
pub fn checked(
    py: Python<'_>,
    name: Option<&str>,
    what: &str,
    is_default: fn(&str) -> bool,
) -> PyResult<Option<Str>> {
    let Some(name) = name else {
        let message = c"Setting name_hint to None is deprecated. Use an empty string instead.";
        let category = py.get_type::<pyo3::exceptions::PyDeprecationWarning>();
        PyErr::warn(py, &category, message, 1)?;
        return Ok(None);
    };
    if !is_hint(name, is_default) {
        return Err(PyValueError::new_err(format!("Invalid {what} name hint `{name}`.")));
    }
    Ok((!name.is_empty()).then(|| cx().str(name)))
}
