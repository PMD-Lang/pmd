use pmd::{assemble, cap, decompile, run, verify, Frame, Op, Program, Value};

const HELLO: &str = include_str!("../examples/hello.pds");

#[test]
fn hello_computes_expected_sum_of_squares() {
    let prog = assemble(HELLO).expect("assemble hello");
    let out = run(&prog).expect("run hello");
    // Independent expectation: arena[i] = i % 200 for i in 0..4096,
    // keep squares where value > 100, then sum.
    let expected: f64 = (0..4096u64)
        .map(|i| (i % 200) as f64)
        .filter(|&v| v > 100.0)
        .map(|v| v * v)
        .sum();
    assert_eq!(out.lines.len(), 1);
    let got: f64 = out.lines[0].parse().expect("numeric output");
    assert_eq!(got, expected);
    assert_eq!(out.last, Some(Value::F64(expected)));
}

#[test]
fn binary_roundtrip_preserves_program() {
    let prog = assemble(HELLO).expect("assemble");
    let bytes = prog.encode();
    assert_eq!(&bytes[0..4], b"PMDC");
    let back = Program::decode(&bytes).expect("decode");
    assert_eq!(back, prog);
    let out = run(&back).expect("run decoded");
    assert_eq!(out.lines.len(), 1);
}

#[test]
fn decompile_lists_frames() {
    let prog = assemble(HELLO).expect("assemble");
    let text = decompile(&prog);
    assert!(text.contains("load_arena"));
    assert!(text.contains("reduce_sum"));
    assert!(text.contains("print_f"));
}

#[test]
fn verifier_accepts_valid_program() {
    let prog = assemble(HELLO).expect("assemble");
    let lanes = verify(&prog).expect("verify");
    assert_eq!(lanes.len(), prog.frames.len());
}

#[test]
fn verifier_rejects_forward_reference() {
    // Frame 0 references frame 1, which does not exist yet (SSA order).
    let mut prog = Program::default();
    prog.consts.push(1.0f64.to_bits());
    prog.frames.push(Frame::new(Op::AddF, 1, 1, -1));
    prog.frames.push(Frame::new(Op::ConstF64, -1, -1, 0));
    let err = verify(&prog).expect_err("must reject forward reference");
    assert!(err.contains("SSA order"), "unexpected error: {err}");
}

#[test]
fn verifier_rejects_const_out_of_bounds() {
    let mut prog = Program::default();
    prog.frames.push(Frame::new(Op::ConstF64, -1, -1, 7));
    let err = verify(&prog).expect_err("must reject bad const index");
    assert!(err.contains("out of bounds"), "unexpected error: {err}");
}

#[test]
fn verifier_rejects_missing_capability() {
    // print_f without granting stdio in the header.
    let src = "%x = const_f64 1.5\n%y = print_f %x\n";
    let err = assemble(src).expect_err("must reject missing stdio capability");
    assert!(err.contains("capability"), "unexpected error: {err}");

    // Same program with the capability granted verifies and runs.
    let src_ok = "cap stdio\n%x = const_f64 1.5\n%y = print_f %x\n";
    let prog = assemble(src_ok).expect("assemble with cap");
    assert_eq!(prog.caps & cap::STDIO, cap::STDIO);
    assert_eq!(run(&prog).unwrap().lines, vec!["1.5".to_string()]);
}

#[test]
fn verifier_rejects_type_mismatch() {
    let src = "%a = const_i64 3\n%b = const_f64 2.0\n%c = add_f %a %b\n";
    let err = assemble(src).expect_err("must reject i64 + f64");
    assert!(err.contains("f64 operands"), "unexpected error: {err}");
}

#[test]
fn verifier_rejects_backward_jump() {
    let src = "\
%a = const_f64 1.0
%b = const_f64 2.0
%c = cmp_gt %a %b
label top:
%d = jump_if_false %c top
";
    let err = assemble(src).expect_err("must reject backward jump");
    assert!(
        err.contains("forward jumps only"),
        "unexpected error: {err}"
    );
}

#[test]
fn loop_prints_indices() {
    let prog = assemble(include_str!("../examples/loop.pds")).expect("assemble loop");
    let out = run(&prog).expect("run loop");
    assert_eq!(out.lines, vec!["0", "1", "2", "3", "4"]);
}

#[test]
fn forward_jump_skips_block() {
    let src = "\
cap stdio
%a = const_i64 1
%b = const_i64 2
%c = cmp_gt_i %a %b
%d = jump_if_false %c skip
%e = print_i %a
label skip:
%f = print_i %b
";
    let prog = assemble(src).expect("assemble jump");
    let out = run(&prog).expect("run jump");
    assert_eq!(out.lines, vec!["2"]);
}

#[test]
fn select_and_reduce_count() {
    let src = "\
cap stdio
arena a0 f64 10 gen seq
%data = load_arena a0
%limit = const_f64 4.0
%mask = cmp_gt %data %limit
%count = reduce_count %mask
%out = print_i %count
";
    let prog = assemble(src).expect("assemble count");
    let out = run(&prog).expect("run count");
    // Values 0..9, greater than 4: 5,6,7,8,9 -> 5 values.
    assert_eq!(out.lines, vec!["5"]);
}

#[test]
fn assert_finite_contract_is_enforced() {
    let src = "\
%a = const_f64 1.0
%z = const_f64 0.0
%q = div_f %a %z
%ok = assert_finite %q
";
    let prog = assemble(src).expect("assemble");
    let err = run(&prog).expect_err("infinity must violate the contract");
    assert!(err.contains("assert_finite"), "unexpected error: {err}");
}

#[test]
fn corrupted_binary_is_rejected() {
    let prog = assemble(HELLO).expect("assemble");
    let mut bytes = prog.encode();
    let last = bytes.len() - 1;
    bytes[last] ^= 0xff;
    let err = Program::decode(&bytes).expect_err("checksum must catch tampering");
    assert!(err.contains("checksum"), "unexpected error: {err}");
}
