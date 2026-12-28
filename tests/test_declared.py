"""Operations and attributes that are declared in Python."""

import pytest
from forklift import ParseError, VerifyException
from forklift.context import Context
from forklift.dialects.builtin import Builtin, IntAttr, IntegerAttr, StringAttr, i32, i64
from forklift.dialects.test import TestOp
from forklift.ir import Data, Dialect, ParametrizedAttribute, TypeAttribute
from forklift.irdl import (
    IRDLOperation,
    irdl_attr_definition,
    irdl_op_definition,
    operand_def,
    opt_prop_def,
    prop_def,
    result_def,
    traits_def,
    var_operand_def,
)
from forklift.parser import Parser
from forklift.traits import IsTerminator, Pure
from forklift.utils.exceptions import PyRDLOpDefinitionError


@irdl_attr_definition
class Mark(Data[int]):
    """A number written as so many stars."""

    name = "shop.mark"

    @classmethod
    def parse_parameter(cls, parser):
        with parser.in_angle_brackets():
            count = 0
            while parser.parse_optional_punctuation("*"):
                count += 1
        return count

    def print_parameter(self, printer):
        printer.print_string(f"<{'*' * self.data}>")


@irdl_attr_definition
class Box(ParametrizedAttribute, TypeAttribute):
    name = "shop.box"

    size: IntAttr
    of: TypeAttribute


@irdl_op_definition
class Pack(IRDLOperation):
    name = "shop.pack"

    first = operand_def(i32)
    rest = var_operand_def(i32)
    price = prop_def(IntegerAttr)
    note = opt_prop_def(StringAttr)
    box = result_def(Box)
    traits = traits_def(Pure())

    def verify_(self):
        if self.box.type.size.data != 1 + len(self.rest):
            raise VerifyException("the box has another size")


@irdl_op_definition
class Close(IRDLOperation):
    name = "shop.close"

    traits = traits_def(IsTerminator())


Shop = Dialect("shop", [Pack, Close], [Mark, Box])

TEXT = (
    '%0 = "test.op"() : () -> i32\n'
    '%1 = "shop.pack"(%0, %0) <{price = 5 : i32}> {on = #shop.mark<***>} : (i32, i32)'
    " -> !shop.box<#builtin.int<2>, i64>\n"
)


def parser(text):
    context = Context()
    for dialect in (Builtin, Shop):
        context.load_dialect(dialect)
    context.load_op(TestOp)
    return Parser(context, text, "s.mlir")


def test_text_gives_objects_of_the_classes():
    module = parser(TEXT).parse_module()
    pack = module.ops.last
    assert type(pack) is Pack
    assert pack.first is module.ops.first.results[0]
    assert list(pack.rest) == [pack.first]
    assert pack.price == IntegerAttr(5, i32) and pack.note is None
    assert pack.attributes["on"] == Mark(3)
    assert pack.box.type == Box(IntAttr(2), i64)
    assert "{on = #shop.mark<***>} : (i32, i32) -> !shop.box<#builtin.int<2>, i64>" in str(module)
    pack.note = StringAttr("new")
    assert pack.properties["note"] == StringAttr("new")
    module.verify()


def test_what_python_checks():
    with pytest.raises(VerifyException, match=r"(?s)s.mlir:2:6: error: .*the box has another size"):
        parser(TEXT.replace("int<2>", "int<3>")).parse_module().verify()
    with pytest.raises(VerifyException, match=r"s.mlir:2:6: error: .*property 'price' expected"):
        parser(TEXT.replace("price", "cost")).parse_module().verify()


def test_an_error_in_the_text_of_an_attribute_has_its_place():
    with pytest.raises(ParseError, match=r"s.mlir:2:65: error: '>' expected"):
        parser(TEXT.replace("***", "**3")).parse_module()
    with pytest.raises(ParseError, match=r"s.mlir:2:58: error: .*shop.* unregistered dialect"):
        parser(TEXT.replace("mark", "name")).parse_module()


def test_a_parser_reads_one_thing_at_a_time():
    @irdl_attr_definition
    class Greedy(Data[int]):
        name = "shop.greedy"

        @classmethod
        def parse_parameter(cls, parser):
            return outer.parse_integer()

        def print_parameter(self, printer): ...

    context = Context()
    context.load_attr_or_type(Greedy)
    outer = Parser(context, "#shop.greedy 7")
    with pytest.raises(RuntimeError, match="reading something else"):
        outer.parse_attribute()


def test_two_classes_can_have_one_name():
    @irdl_attr_definition
    class Other(Data[int]):
        name = "shop.mark"

        @classmethod
        def parse_parameter(cls, parser):
            return parser.parse_integer()

        def print_parameter(self, printer):
            printer.print_string(f"<{self.data}>")

    assert str(Other(3)) == "#shop.mark<3>"
    assert Other(3) != Mark(3) and Other(3) == Other(3)
    assert type(TestOp(attributes={"a": Other(3)}).attributes["a"]) is Other
    assert type(TestOp(attributes={"a": Mark(3)}).attributes["a"]) is Mark


def test_a_syntax_of_its_own_is_refused():
    class Fancy(IRDLOperation):
        name = "shop.fancy"

        assembly_format = "attr-dict"

    with pytest.raises(PyRDLOpDefinitionError, match="Fancy: a syntax of its own isn't supported"):
        irdl_op_definition(Fancy)
