"""Attributes of a class made in Python that say what type their value has."""

import pytest
from forklift import ParseError
from forklift.context import Context
from forklift.dialects.builtin import Builtin, IntegerType, i32, i64
from forklift.dialects.test import Test
from forklift.ir import Dialect, TypedAttribute
from forklift.irdl import irdl_attr_definition
from forklift.parser import Parser


@irdl_attr_definition
class Weight(TypedAttribute):
    """Written `#shop.weight<> : TYPE`."""

    name = "shop.weight"
    type: IntegerType

    @classmethod
    def parse_parameters(cls, parser):
        parser.parse_characters("<")
        parser.parse_characters(">")
        parser.parse_punctuation(":")
        return [parser.parse_type()]

    def print_parameters(self, printer):
        printer.print_string("<> : ")
        printer.print_attribute(self.type)


def parser(text):
    context = Context()
    for dialect in (Builtin, Test, Dialect("shop", [], [Weight])):
        context.load_dialect(dialect)
    return Parser(context, text)


def test_the_type_is_read_and_written():
    attr = parser("#shop.weight<> : i32").parse_attribute()
    assert attr == Weight(i32) != Weight(i64)
    assert str(attr) == "#shop.weight<> : i32"


def test_the_type_stays_in_an_operation():
    text = '"test.op"() {w = [#shop.weight<> : i64, #shop.weight<> : i32]} : () -> ()'
    module = parser(text).parse_module()
    assert text in str(module)
    assert list(module.ops.first.attributes["w"]) == [Weight(i64), Weight(i32)]


def test_the_class_says_whether_it_needs_the_type():
    with pytest.raises(ParseError, match="Expected ':'"):
        parser("#shop.weight<>").parse_attribute()


@pytest.mark.parametrize(
    ("text", "values"),
    [
        ("dense<7> : tensor<3xi32>", (7, 7, 7)),
        ("dense<[7, 8]> : tensor<2xi32>", (7, 8)),
        ("dense<1.5> : vector<2x2xf32>", (1.5, 1.5, 1.5, 1.5)),
        ("dense<7> : tensor<1xi32>", (7,)),
    ],
)
def test_a_value_for_all_elements_counts_for_each(text, values):
    assert parser(text).parse_attribute().get_values() == values
