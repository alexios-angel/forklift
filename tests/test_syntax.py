"""The syntax of an operation, written in Python."""

import pytest
from forklift import ParseError, VerifyException
from forklift.context import Context
from forklift.dialects.builtin import Builtin, IntegerAttr, StringAttr, i32
from forklift.dialects.test import Test, TestOp
from forklift.ir import Block, Dialect, Region
from forklift.irdl import (
    IRDLOperation,
    attr_def,
    irdl_op_definition,
    operand_def,
    opt_prop_def,
    prop_def,
    region_def,
    result_def,
    traits_def,
)
from forklift.parser import Parser
from forklift.printer import Printer
from forklift.traits import NoTerminator
from forklift.utils.exceptions import PyRDLOpDefinitionError

KEPT = []
"""Parsers and printers that a class kept after its time."""


@irdl_op_definition
class Cup(IRDLOperation):
    """Its syntax is `cafe.cup NUMBER of VALUE`."""

    name = "cafe.cup"

    beans = operand_def(i32)
    size = prop_def(IntegerAttr)
    cup = result_def(i32)

    @classmethod
    def parse(cls, parser):
        KEPT.append(parser)
        place = parser.pos
        size = parser.parse_integer()
        if size == 0:
            parser.raise_error("an empty cup", place)
        if size > 9:
            raise VerifyException("too much coffee")
        parser.parse_keyword("of")
        beans = parser.resolve_operand(parser.parse_unresolved_operand(), i32)
        return cls.make(beans, size)

    @classmethod
    def make(cls, beans, size):
        size = IntegerAttr(size, i32)
        return cls.create(operands=[beans], properties={"size": size}, result_types=[i32])

    def print(self, printer):
        KEPT.append(printer)
        printer.print_string(f" {self.size.value.data} of ")
        printer.print_ssa_value(self.beans)


@irdl_op_definition
class Table(IRDLOperation):
    """Its syntax is declared."""

    name = "cafe.table"

    seat = attr_def(IntegerAttr, default_value=IntegerAttr(2, i32))
    sign = opt_prop_def(StringAttr)
    guests = region_def()
    traits = traits_def(NoTerminator())

    assembly_format = "(`with` $sign^)? $guests attr-dict"


@irdl_op_definition
class Counter(IRDLOperation):
    """Like a table, but what is in it has to end with a terminator."""

    name = "cafe.counter"

    guests = region_def()
    assembly_format = "$guests attr-dict"


@pytest.fixture
def ctx():
    KEPT.clear()
    ctx = Context()
    for dialect in (Builtin, Test, Dialect("cafe", [Cup, Table, Counter], [])):
        ctx.load_dialect(dialect)
    return ctx


TEXT = """\
module {
  %beans = "test.op"() : () -> i32
  cafe.table with "corner" {
    %cup = cafe.cup 3 of %beans
    %0 = cafe.cup 4 of %cup
  }
}"""


def test_a_syntax_is_read_and_written(ctx):
    module = Parser(ctx, TEXT, "cafe.mlir").parse_module()
    module.verify()
    table = module.body.block.last_op
    assert isinstance(table, Table)
    cup, other = table.guests.block.ops
    assert isinstance(cup, Cup) and isinstance(other, Cup)
    assert (cup.size, other.beans) == (IntegerAttr(3, i32), cup.cup)
    # The names that the text gave stay, and so does the place that each operation came from.
    assert str(module) == TEXT
    assert [str(op.location) for op in (table, cup)] == [
        'loc("cafe.mlir":3:3)',
        'loc("cafe.mlir":4:12)',
    ]


def test_a_printer_writes_the_syntax_into_a_larger_text(ctx, capsys):
    module = Parser(ctx, TEXT).parse_module()
    printer = Printer()
    printer.print_ssa_value(module.body.block.first_op.results[0])
    printer.print_string("\n")
    table = module.body.block.last_op
    assert isinstance(table, Table)
    printer.print_op(table.guests.block.ops.first)
    assert capsys.readouterr().out == "%beans\n%cup = cafe.cup 3 of %beans"


def test_what_is_missing_gets_its_default(ctx):
    for text in "cafe.table {\n}", '"cafe.table"() ({\n}) : () -> ()':
        table = Parser(ctx, text).parse_operation()
        assert table.attributes == {"seat": IntegerAttr(2, i32)}
        assert table.properties == {}


@pytest.mark.parametrize(
    ("text", "place", "message"),
    [
        ("%c = cafe.cup 0 of %b", (14, 15), "an empty cup"),
        ("%c = cafe.cup 3 in %b", (16, 18), "Expected 'of'"),
        ("cafe.table without {}", (11, 18), "Expected region!"),
    ],
)
def test_an_error_says_which_part_of_the_text_it_is_about(ctx, text, place, message):
    with pytest.raises(ParseError) as caught:
        Parser(ctx, text, "menu.mlir").parse_operation()
    assert (caught.value.span.start, caught.value.span.end) == place
    assert message in caught.value.msg
    assert f"menu.mlir:1:{place[0] + 1}: error: " in str(caught.value)


def test_another_exception_stays_and_says_where_it_was(ctx):
    text = "cafe.table {\n  %c = cafe.cup 12 of %b\n}"
    with pytest.raises(VerifyException) as caught:
        Parser(ctx, text, "menu.mlir").parse_operation()
    assert str(caught.value) == "too much coffee"
    (note,) = caught.value.__notes__
    assert note.startswith("menu.mlir:2:17: error: ")


def test_an_exception_while_writing_comes_out(ctx):
    cup = Cup.make(TestOp(result_types=[i32]).results[0], 3)
    table = Table(regions=[Region(Block([cup]))])
    del cup.properties["size"]
    with pytest.raises(KeyError):
        str(table)


def test_a_parser_or_printer_is_of_no_use_after_its_time(ctx):
    table = Parser(ctx, "cafe.table {\n%c = cafe.cup 3 of %b\n%b = cafe.cup 1 of %c\n}")
    str(table.parse_operation())
    parsers = [kept for kept in KEPT if isinstance(kept, Parser)]
    printers = [kept for kept in KEPT if isinstance(kept, Printer)]
    assert len(parsers) == len(printers) == 2
    with pytest.raises(RuntimeError, match="nothing to read"):
        parsers[0].parse_integer()
    with pytest.raises(RuntimeError, match="has written all"):
        printers[0].print_string("more")


def test_a_wrong_operation_keeps_the_syntax_of_the_others(ctx):
    counter = Counter(regions=[Region(Block([TestOp()]))])
    with pytest.raises(VerifyException, match="block with no terminator"):
        counter.verify()
    assert str(counter) == 'cafe.counter {\n  "test.op"() : () -> ()\n}'


def test_an_operation_that_parse_put_into_a_block_is_refused(ctx):
    class Lost(IRDLOperation):
        name = "cafe.lost"

        @classmethod
        def parse(cls, parser):
            op = cls()
            KEPT.append(Block([op]))
            return op

    ctx.load_op(irdl_op_definition(Lost))
    with pytest.raises(ValueError, match="gave an operation that is in a block"):
        Parser(ctx, "cafe.lost").parse_operation()


def test_a_syntax_can_add_an_operation_to_what_it_read(ctx):
    class Full(IRDLOperation):
        name = "cafe.full"
        guests = region_def()
        traits = traits_def(NoTerminator())

        @classmethod
        def parse(cls, parser):
            region = parser.parse_region()
            region.block.add_op(TestOp())
            return cls(regions=[region])

    ctx.load_op(irdl_op_definition(Full))
    text = 'module {\n  cafe.full {\n    "test.op"() {a} : () -> ()\n  }\n}'
    full = Parser(ctx, text).parse_module().ops.first
    assert isinstance(full, Full)
    first, last = full.guests.block.ops
    assert (len(first.attributes), len(last.attributes)) == (1, 0)
    assert last.parent_op() is full


def test_a_syntax_can_give_an_operation_without_operands(ctx):
    class Plain(IRDLOperation):
        name = "cafe.plain"

        @classmethod
        def parse(cls, parser):
            parser.parse_keyword("please")
            return cls()

        def print(self, printer):
            printer.print_string(" please")

    ctx.load_op(irdl_op_definition(Plain))
    text = "module {\n  cafe.plain please\n  cafe.plain please\n}"
    assert str(Parser(ctx, text).parse_module()).strip() == text


def test_a_mistake_in_a_format_is_shown():
    class Fancy(IRDLOperation):
        name = "cafe.fancy"

        assembly_format = "$nothing attr-dict"

    with pytest.raises(PyRDLOpDefinitionError, match="Error in the assembly format"):
        irdl_op_definition(Fancy)


def test_a_format_and_a_syntax_written_by_hand_exclude_each_other():
    class Both(IRDLOperation):
        name = "cafe.both"

        assembly_format = "attr-dict"

        def print(self, printer):
            pass

    with pytest.raises(PyRDLOpDefinitionError):
        irdl_op_definition(Both)
