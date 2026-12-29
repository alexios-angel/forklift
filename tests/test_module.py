"""Reading and writing modules, types and attributes."""

import re
from io import StringIO
from pathlib import Path

import pytest
from forklift import Module, ParseError
from forklift.context import Context
from forklift.dialects.builtin import (
    ArrayAttr,
    Builtin,
    DenseIntElementsAttr,
    FloatAttr,
    FunctionType,
    IndexType,
    IntegerAttr,
    IntegerType,
    Signedness,
    StringAttr,
    TensorType,
    VectorType,
    f16,
    f64,
    i1,
    i8,
    i32,
)
from forklift.dialects.test import Test, TestOp
from forklift.ir import Block, Region
from forklift.parser import Parser
from forklift.printer import Printer


def parser(text: str, name: str = "t.mlir") -> Parser:
    context = Context(allow_unregistered=True)
    context.load_dialect(Builtin)
    context.load_dialect(Test)
    return Parser(context, text, name)


def test_reads_and_prints():
    module = Module.from_text('%0 = "my.op"() : () -> i32', allow_unregistered=True)
    assert str(module) == 'module {\n  %0 = "my.op"() : () -> i32\n}'
    out = StringIO()
    Printer(out, print_generic_format=True, print_debuginfo=True).print_op(module)
    assert out.getvalue() == (
        '"builtin.module"() ({\n'
        '  %0 = "my.op"() : () -> i32 loc(#loc1)\n'
        "}) : () -> () loc(#loc)\n"
        '#loc = loc("<unknown>":0:0)\n'
        '#loc1 = loc("<unknown>":1:6)'
    )


def test_a_file(tmp_path):
    path = tmp_path / "a.mlir"
    path.write_text('"test.op"() : () -> ()\n"my.op"() : () -> ()\n')
    with pytest.raises(ParseError, match=r"a.mlir:2:8: error: .*unregistered dialect"):
        Module.from_file(path)
    module = Module.from_file(path, allow_unregistered=True)
    assert type(module.ops.first) is TestOp


def test_a_file_is_utf_8_on_every_system(tmp_path):
    path = tmp_path / "a.mlir"
    path.write_bytes('"test.op"() {name = "café 🚜"} : () -> ()\n'.encode())
    module = Module.from_file(path)
    assert module.ops.first.attributes["name"] == StringAttr("café 🚜")


def test_an_error_shows_the_line():
    with pytest.raises(ParseError) as error:
        Module.from_text('"my.op"(%a) : (i32) -> ()', name="a.mlir", allow_unregistered=True)
    assert str(error.value) == (
        "a.mlir:1:9: error: use of undeclared SSA value name\n"
        '"my.op"(%a) : (i32) -> ()\n'
        "        ^\n"
    )
    assert error.value.msg == "use of undeclared SSA value name"


TYPES = {
    "i32": i32,
    "si8": IntegerType(8, Signedness.SIGNED),
    "index": IndexType(),
    "vector<4x[2]xf64>": VectorType(
        f64, [4, 2], ArrayAttr([IntegerAttr(0, i1), IntegerAttr(1, i1)])
    ),
    "tensor<?x3xi8>": TensorType(i8, [-(2**63), 3]),
    "(i1, index) -> f64": FunctionType.from_lists([i1, IndexType()], [f64]),
}
ATTRIBUTES = {
    "true": IntegerAttr(1, i1),
    "-5 : i8": IntegerAttr(-5, i8),
    "1.500000e+00 : f16": FloatAttr(1.5, f16),
    '"a\\0Ab"': StringAttr("a\nb"),
    "dense<[1, -2]> : tensor<2xi32>": DenseIntElementsAttr.from_list(TensorType(i32, [2]), [1, -2]),
}


@pytest.mark.parametrize("text", TYPES)
def test_types(text):
    assert parser(text).parse_type() == TYPES[text]
    assert str(TYPES[text]) == text


@pytest.mark.parametrize("text", ATTRIBUTES)
def test_attributes(text):
    assert parser(text).parse_attribute() == ATTRIBUTES[text]
    assert str(ATTRIBUTES[text]) == text


def test_reading_piece_by_piece():
    pieces = parser(
        'ab [1, 2] {a = 3 : i8} %x : i32 ({\n^bb0(%y: i8):\n  "my.op"(%x, %y) : (i32, i8) -> ()\n})'
    )
    assert pieces.parse_identifier() == "ab"
    numbers = pieces.parse_comma_separated_list(pieces.Delimiter.SQUARE, pieces.parse_integer)
    assert numbers == [1, 2]
    assert pieces.parse_optional_attr_dict() == {"a": IntegerAttr(3, i8)}
    name = pieces.parse_unresolved_operand()
    pieces.parse_punctuation(":")
    value = pieces.resolve_operand(name, pieces.parse_type())
    pieces.parse_punctuation("(")
    region = pieces.parse_region()
    pieces.parse_punctuation(")")
    # Something that comes later in the text can still say what %x is.
    user = region.block.first_op
    assert user.operands[0] is value and user.operands[1] is region.block.args[0]
    maker = TestOp(result_types=[i32])
    value.replace_all_uses_with(maker.results[0])
    assert user.operands[0].owner is maker
    with pytest.raises(ParseError, match=r"t.mlir:4:3: error: Expected integer literal"):
        pieces.parse_integer()


def test_names_and_blocks_come_back():
    text = (
        '"test.op"() ({\n'
        '  %one = "test.op"() : () -> i32\n'
        '  "test.termop"(%one)[^next] : (i32) -> ()\n'
        "^next:  // pred: ^bb0\n"
        '  "test.termop"() : () -> ()\n'
        "}) : () -> ()"
    )
    assert str(parser(text).parse_op()) == text
    block = Block([TestOp()], arg_types=[i32])
    block.args[0].name_hint = "n"
    assert "^bb0(%n: i32):" in str(TestOp(regions=[Region(block)]))


def test_the_examples_in_the_readme(capsys):
    readme = (Path(__file__).parent.parent / "README.md").read_text(encoding="utf-8")
    # What an example prints stands below it.
    example = "```python\n(.*?)```\n(?:[^`#]*```(?:mlir|text)\n(.*?)```)?"
    examples = re.findall(example, readme, re.DOTALL)
    assert examples
    for example, output in examples:
        exec(example, {})
        assert capsys.readouterr().out == output
