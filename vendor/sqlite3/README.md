# Vendored SQLite amalgamation

`sqlite3.c` / `sqlite3.h` are the official SQLite amalgamation,
version 3.55.0 (sqlite-amalgamation-3550000.zip from
https://www.sqlite.org/2026/sqlite-amalgamation-3550000.zip,
sha256 c3408626159420e3096ff78825648787eb92e3e1250ecbae1ea096cfeb1fd782).

SQLite is in the public domain: "The author disclaims copyright
to this source code" (see the header of sqlite3.h). No license
obligations apply; this note records provenance only.

Used only when building with `PMD_STATIC_SQLITE=1` (release
packaging): `build.rs` compiles the amalgamation and links it
statically so `cap db` works in musl static binaries that cannot
dlopen the system libsqlite3. Default builds do not compile this
code and keep loading the system library at run time.
