import pytest
from forklift import ForkliftError, Module


def test_reads_and_prints() -> None:
    module = Module.from_text('%0 = "my.op"() : () -> i32', allow_unregistered=True)
    assert str(module) == 'module {\n  %0 = "my.op"() : () -> i32\n}\n'


def test_an_error_shows_the_line() -> None:
    with pytest.raises(ForkliftError) as error:
        Module.from_text('"my.op"(%a) : (i32) -> ()', name="a.mlir", allow_unregistered=True)
    assert str(error.value) == (
        "a.mlir:1:9: error: use of undeclared SSA value name\n"
        '"my.op"(%a) : (i32) -> ()\n'
        "        ^\n"
    )
