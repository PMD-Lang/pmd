# Pmd Trademark Policy

The names **Pmd** and **Pmd Language**, the `.pd` / `.pds` identity of the
language, and the official Pmd logo are trademarks of
**Pham Van Thuong** (&lt;thuong@pmdlang.com&gt;). The official website is
<https://pmdlang.com> and the official repository is
<https://github.com/PMD-Lang/pmd>.

The source code is dual-licensed under MIT OR Apache-2.0 (see
`LICENSE-MIT` and `LICENSE-APACHE`). Those licenses grant rights to the
code; they do **not** grant rights to the Pmd name or logo. This policy
explains how the name and logo may and may not be used, so that users can
always tell whether a program, binary, or service is really Pmd.

## The official logo

The official Pmd mark is a sky-blue letter **P** with a square dot beside
it — the `.pd` dot — on a dark navy background. The canonical artwork
lives in this repository under `assets/` (for example `assets/pmd-mark.svg`
and `assets/pmd-favicon.svg`). Do not redraw, recolor, stretch, or combine
the mark with other logos in a way that suggests a different product is
the official Pmd.

## Uses that are fine without asking

- Referring to the language by name in articles, talks, documentation,
  benchmarks, and comparisons, as long as the reference is truthful and
  does not imply endorsement by the Pmd project.
- Saying that your software "works with Pmd", "supports `.pd` files", or
  "is written in Pmd", when that is accurate.
- Redistributing unmodified official Pmd releases, keeping the name, logo,
  `LICENSE-MIT`, `LICENSE-APACHE`, and `NOTICE` intact.
- Using the logo to link to <https://pmdlang.com> or to the official
  repository, without altering the artwork.

## Uses that need permission first

- Naming a product, service, company, domain, or social account "Pmd" (or
  a confusingly similar name) in a way that could make people think it is
  the official project.
- Using the Pmd logo as the logo of your own product or service.
- Selling merchandise bearing the Pmd name or logo.
- Implying that the Pmd project endorses, certifies, or supports your
  product when it has not said so.

To ask for permission, email <thuong@pmdlang.com> describing the intended
use.

## Forks and modified versions

You are free to fork the code under the MIT OR Apache-2.0 license. To
protect users from incompatible binaries that look like official ones:

- A fork that changes the **binary format**, the **opcode set or opcode
  numbering**, or the **verifier rules** must be distributed under a
  **different name** and must **change the file magic** — it must not keep
  the official `PMDC` magic bytes, because `PMDC` identifies programs that
  follow the official Pmd specification (`SPEC.md`). A modified format
  that still claims the `PMDC` magic would silently break the promise
  that a verified `.pd` program means the same thing everywhere.
- Such a fork must also remove or replace the Pmd logo and must not
  present itself as Pmd, Pmd Language, or an official release. A clear
  statement such as "based on Pmd, not affiliated with the Pmd project"
  is welcome and encouraged.
- A fork that only fixes bugs or adds compatible tooling, without
  changing the format, opcodes, or verifier semantics, may keep referring
  to Pmd compatibility truthfully, but still may not use the logo as its
  own product mark or imply official status.

## Reporting misuse

If you see a product or site that appears to misuse the Pmd name or logo,
please let us know at <thuong@pmdlang.com>.

This policy is a plain-language summary of how the marks may be used; it
does not change the terms of `LICENSE-MIT` or `LICENSE-APACHE`.
