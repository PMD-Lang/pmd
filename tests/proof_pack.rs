//! Proof pack (1.0.13): the example API in examples/proof_pack/api.pds
//! verifies with exactly the net+stdio+db capabilities, all of them
//! used. The live HTTP/SQLite/load run is benchmarks/proof_pack.py
//! (recorded in docs/PROOF_PACK.md); it is not part of cargo test
//! because it binds a port and measures timing.

#[test]
fn proof_pack_api_verifies_with_least_capabilities() {
    let src = include_str!("../examples/proof_pack/api.pds");
    let prog = pmd::assemble(src).expect("proof-pack API assembles and verifies");
    let report = pmd::agent::audit_program(&prog, &pmd::agent::AuditPolicy::default());
    let mut declared = report.declared.clone();
    declared.sort();
    assert_eq!(declared, vec!["db", "net", "stdio"]);
    assert!(
        report.unused_declared.is_empty(),
        "unused capabilities: {:?}",
        report.unused_declared
    );
}
