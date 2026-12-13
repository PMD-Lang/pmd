//! 1.0.18: versioned memory ownership for buffer/vector kernels.
//! The verifier tracks the live generation token per owned buffer
//! and rejects stale/alias/double mutation statically where
//! provable; the runtime generation check always remains enabled.
//! Snapshots are immutable values and stay valid after mutation.

use std::sync::Arc;

use pmd::{assemble, decompile, ownership_report, run, OwnedVec, Program};

const OWN_PROG: &str = "\
cap stdio
own buf vec_f64 4 gen seq
%snap = own_snapshot buf
%one = const_f64 10.0
%next = add_f %snap %one
%tok2 = own_mutate %snap %next
%sum = reduce_sum %tok2
%p = print_f %sum
%old = reduce_sum %snap
%q = print_f %old
";

fn assemble_err(source: &str) -> String {
    match assemble(source) {
        Ok(_) => panic!("expected assembly/verification to fail:\n{source}"),
        Err(e) => e,
    }
}

#[test]
fn snapshot_mutate_and_snapshot_stays_immutable() {
    let prog = assemble(OWN_PROG).unwrap();
    let out = run(&prog).unwrap();
    // Mutated buffer sums to 46; the pre-mutation snapshot still
    // sums to 6 — a snapshot is an immutable value, not a view.
    assert_eq!(out.lines, vec!["46".to_string(), "6".to_string()]);
    let report = ownership_report(&prog).unwrap();
    assert_eq!(report.buffers, vec![0]);
    assert_eq!(report.snapshots(), 1);
    assert_eq!(report.mutations(), 1);
}

#[test]
fn chained_mutations_advance_generation() {
    let prog = assemble(
        "\
cap stdio
own buf vec_f64 3 gen const 2
%t0 = own_snapshot buf
%one = const_f64 1.0
%a = add_f %t0 %one
%t1 = own_mutate %t0 %a
%b = add_f %t1 %one
%t2 = own_mutate %t1 %b
%sum = reduce_sum %t2
%p = print_f %sum
",
    )
    .unwrap();
    assert_eq!(run(&prog).unwrap().lines, vec!["12".to_string()]);
}

#[test]
fn double_mutation_with_consumed_token_rejected() {
    let err = assemble_err(
        "\
cap stdio
own buf vec_f64 4 gen seq
%snap = own_snapshot buf
%one = const_f64 1.0
%next = add_f %snap %one
%tok2 = own_mutate %snap %next
%tok3 = own_mutate %snap %next
",
    );
    assert!(err.contains("stale ownership token"), "{err}");
}

#[test]
fn alias_conflict_older_snapshot_cannot_mutate() {
    // Two snapshots of one buffer: only the latest token is live.
    let err = assemble_err(
        "\
cap stdio
own buf vec_f64 4 gen seq
%first = own_snapshot buf
%second = own_snapshot buf
%one = const_f64 1.0
%next = add_f %first %one
%tok = own_mutate %first %next
",
    );
    assert!(err.contains("stale ownership token"), "{err}");
    // Mutating through the latest token is fine.
    let ok = assemble(
        "\
cap stdio
own buf vec_f64 4 gen seq
%first = own_snapshot buf
%second = own_snapshot buf
%one = const_f64 1.0
%next = add_f %second %one
%tok = own_mutate %second %next
%sum = reduce_sum %tok
%p = print_f %sum
",
    )
    .unwrap();
    assert_eq!(run(&ok).unwrap().lines, vec!["10".to_string()]);
}

#[test]
fn snapshot_after_mutation_rejected() {
    let err = assemble_err(
        "\
cap stdio
own buf vec_f64 4 gen seq
%snap = own_snapshot buf
%one = const_f64 1.0
%next = add_f %snap %one
%tok2 = own_mutate %snap %next
%again = own_snapshot buf
",
    );
    assert!(err.contains("after mutation"), "{err}");
}

#[test]
fn conditional_mutation_makes_live_token_unknowable() {
    let err = assemble_err(
        "\
cap stdio
own buf vec_f64 4 gen seq
%snap = own_snapshot buf
%one = const_f64 1.0
%next = add_f %snap %one
%yes = const_bool true
%j = jump_if_false %yes skip
%tok2 = own_mutate %snap %next
label skip:
%tok3 = own_mutate %tok2 %next
",
    );
    assert!(
        err.contains("conditional mutation") || err.contains("stale"),
        "{err}"
    );
}

#[test]
fn mutate_inside_loop_rejected_snapshot_in_loop_ok() {
    let err = assemble_err(
        "\
cap stdio
own buf vec_f64 4 gen seq
%snap = own_snapshot buf
%one = const_f64 1.0
%next = add_f %snap %one
%n = const_i64 3
loop %n {
%tok = own_mutate %snap %next
}
",
    );
    assert!(err.contains("inside a loop"), "{err}");
    // Read-only snapshots inside a loop are fine.
    let ok = assemble(
        "\
cap stdio
own buf vec_f64 4 gen seq
%n = const_i64 3
loop %n {
%snap = own_snapshot buf
%sum = reduce_sum %snap
%p = print_f %sum
}
",
    )
    .unwrap();
    assert_eq!(run(&ok).unwrap().lines, vec!["6".to_string(); 3]);
}

#[test]
fn ownership_in_function_and_plain_load_rejected() {
    let err = assemble_err(
        "\
cap stdio
own buf vec_f64 4 gen seq
fn get() -> f64 {
%snap = own_snapshot buf
%sum = reduce_sum %snap
%out = return %sum
}
",
    );
    assert!(err.contains("main code"), "{err}");
    let err = assemble_err(
        "\
cap stdio
own buf vec_f64 4 gen seq
%v = load_arena buf
",
    );
    assert!(err.contains("own_snapshot"), "{err}");
}

#[test]
fn encode_decode_and_decompile_roundtrip() {
    let prog = assemble(OWN_PROG).unwrap();
    let decoded = Program::decode(&prog.encode()).unwrap();
    assert_eq!(decoded, prog);
    assert_eq!(run(&decoded).unwrap().lines, vec!["46", "6"]);
    let listing = decompile(&prog);
    assert!(listing.contains("own a0 vec_f64 4 gen seq"), "{listing}");
    assert!(listing.contains("own_snapshot a0"), "{listing}");
    assert!(listing.contains("own_mutate %0 %2"), "{listing}");
    let reassembled = assemble(&listing).unwrap();
    assert_eq!(run(&reassembled).unwrap().lines, vec!["46", "6"]);
}

#[test]
fn host_owned_vec_stale_alias_and_snapshot() {
    let buf = OwnedVec::new(vec![1.0, 2.0, 3.0]);
    let (snap, token) = buf.snapshot();
    assert_eq!(snap, vec![1.0, 2.0, 3.0]);
    assert_eq!(token.generation, 0);
    let (next, token2) = buf.mutate(token, vec![4.0, 5.0, 6.0]).unwrap();
    assert_eq!(next, vec![4.0, 5.0, 6.0]);
    assert_eq!(token2.generation, 1);
    // Snapshot taken before mutation is untouched.
    assert_eq!(snap, vec![1.0, 2.0, 3.0]);
    // Double mutation with the consumed token: stale.
    let err = buf.mutate(token, vec![9.0]).unwrap_err();
    assert!(err.contains("stale token"), "{err}");
    // Token from another buffer: alias conflict.
    let other = OwnedVec::new(vec![0.0]);
    let (_, foreign) = other.snapshot();
    let err = buf.mutate(foreign, vec![9.0]).unwrap_err();
    assert!(err.contains("alias conflict"), "{err}");
}

#[test]
fn host_owned_vec_concurrent_mutation_exactly_one_winner() {
    let buf = Arc::new(OwnedVec::new(vec![1.0, 2.0]));
    let (_, token) = buf.snapshot();
    let mut handles = Vec::new();
    for i in 0..8 {
        let buf = Arc::clone(&buf);
        handles.push(std::thread::spawn(move || {
            buf.mutate(token, vec![i as f64]).map(|_| i)
        }));
    }
    let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    assert_eq!(results.iter().filter(|r| r.is_err()).count(), 7);
    assert_eq!(buf.generation(), 1);
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn native_aot_ownership_program_matches_interpreter() {
    let prog = assemble(OWN_PROG).unwrap();
    let bytes = pmd::compile_aot(&prog, pmd::AotTarget::X86_64).unwrap();
    let dir = std::env::temp_dir().join(format!("pmd_review118_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("own_bin");
    std::fs::write(&path, bytes).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let out = std::process::Command::new(&path).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "46\n6\n");
    let _ = std::fs::remove_dir_all(&dir);
}
