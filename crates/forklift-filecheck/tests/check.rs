//! Whole checks. What the messages should say was recorded from FileCheck 23.1.4.

use forklift_filecheck::{Ending, Output, Request, When};

fn run(request: &Request, check: &str, input: &str) -> (Ending, String) {
    let mut out = Output::default();
    let text = || Ok(input.as_bytes().to_vec());
    let ending = request.run(("check", check.as_bytes()), "<stdin>", text, &mut out);
    (ending, String::from_utf8(out.bytes).unwrap())
}

#[test]
fn directives() {
    let check = "CHECK-LABEL: @f\nCHECK-DAG: %[[A:.*]] = one\nCHECK-DAG: %[[B:.*]] = two\n\
                 CHECK-NOT: three\nCHECK: use %[[A]], %[[B]]\nCHECK-SAME: end\nCHECK-NEXT: next\n\
                 CHECK-EMPTY:\nCHECK-COUNT-2: x\n";
    let input = "@f\n%1 = two\n%0  = one\nuse %0, %1 end\nnext\n\nx x\n";
    assert_eq!(run(&Request::default(), check, input), (Ending::Good, String::new()));
    let swapped = input.replace("use %0, %1", "use %1, %0");
    assert_eq!(run(&Request::default(), check, &swapped).0, Ending::Bad);
    let unwanted = input.replace("use", "three\nuse");
    assert_eq!(run(&Request::default(), check, &unwanted).0, Ending::Bad);
}

#[test]
fn refers_to_a_variable_after_other_groups() {
    let check = "CHECK: {{a|b}} {{c|d}} [[V:e+]] [[V]]!\n";
    assert_eq!(run(&Request::default(), check, "b c ee ee!\n").0, Ending::Good);
    assert_eq!(run(&Request::default(), check, "b c ee e!\n").0, Ending::Bad);
}

#[test]
fn numbers() {
    let check =
        "CHECK: at [[#%x,AT:]]\nCHECK: next [[#%X,AT+1]] line [[#@LINE]] max [[#max(AT,3)]]\n";
    let input = "at 9\nnext A line 2 max 9\n";
    assert_eq!(run(&Request::default(), check, input).0, Ending::Good);
}

#[test]
fn shows_the_input() {
    let request = Request { dump: When::Fail, context: 5, ..Request::default() };
    let (ending, text) = run(&request, "CHECK: hello\nCHECK: world\n", "hello\nagain\nwhirled\n");
    assert_eq!(ending, Ending::Bad);
    let expected = "\
check:2:8: error: CHECK: expected string not found in input
CHECK: world
       ^
<stdin>:1:6: note: scanning from here
hello
     ^
<stdin>:3:1: note: possible intended match here
whirled
^

Input file: <stdin>
Check file: check

-dump-input=help explains the following input dump.

Input was:
<<<<<<
           1: hello\x20
check:2'0         {   search range start (exclusive)
check:2'1             error: no match found in search range
           2: again\x20
           3: whirled\x20
check:2'2     ?         possible intended match
check:2'3             } search range end (exclusive)
>>>>>>
";
    assert_eq!(text, expected);
}

#[test]
fn a_check_file_that_makes_no_sense() {
    let (ending, text) = run(&Request::default(), "CHECK-NEXT: a\n", "a\n");
    assert_eq!(ending, Ending::Invalid);
    let expected = "check:1:1: error: found 'CHECK-NEXT' without previous 'CHECK: line\n\
                    CHECK-NEXT: a\n^\n";
    assert_eq!(text, expected);
}

proptest::proptest! {
    #[test]
    fn never_panics(
        check in "(CHECK(-NOT|-DAG|-NEXT|-LABEL|-EMPTY)?:( |a|b|\\{\\{.\\*?\\}\\}|\\[\\[#?X:?\\+?1?\\]\\]){0,5}\n){0,5}",
        input in "[ab1 \n]{0,20}",
    ) {
        let request = Request { dump: When::Always, very_verbose: true, verbose: true, ..Request::default() };
        run(&request, &check, &input);
    }
}
