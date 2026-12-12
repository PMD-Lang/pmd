<!--
Thanks for contributing to Pmd! Please fill in the sections below.
Keep changes focused: one logical change per pull request.
-->

## Summary

<!-- What does this PR change, and why? Link related issues, e.g. "Fixes #123". -->

## Type of change

- [ ] Bug fix
- [ ] New feature / opcode / stdlib addition
- [ ] Verifier or compiler change
- [ ] Web server / Lambda runtime
- [ ] Tooling (MCP, LSP, formatter, debugger, package manager)
- [ ] Documentation / translation
- [ ] CI / packaging / release
- [ ] Refactor (no behaviour change)

## Testing

<!-- How did you verify this? Paste the relevant commands and results. -->

- [ ] `cargo test` passes
- [ ] `cargo build --release` succeeds with no new warnings
- [ ] New/changed behaviour is covered by a test or example program
- [ ] Tested on: <!-- x86_64 / aarch64, OS/distribution -->

## Spec & compatibility

<!-- Delete this section if it does not apply. -->

- [ ] `.pd` format / opcode semantics unchanged, or `SPEC.md` updated to match
- [ ] Verifier still rejects invalid programs (no new unsoundness)
- [ ] Existing `.pds` programs keep working, or the breaking change is described above

## Documentation

- [ ] README / docs updated where user-visible behaviour changed
- [ ] Translations updated, or noted as pending for the 12 supported languages
      (en, vi, zh, ja, ko, ru, de, fr, es, pt, it, nl)

## Checklist

- [ ] I have read the contribution guidelines, if present
- [ ] My change does not add external crate dependencies (or I explained why it must)
- [ ] No secrets, credentials, or personal data are included in this PR
