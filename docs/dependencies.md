# Dependencies and licensing

The project's own source uses the [Apache License 2.0](../LICENSE), chosen on 2026-12-17.

Direct third-party dependencies (from `cargo metadata`, 2026-12-17):

| Crate | Version | Licence | Used for |
|---|---|---|---|
| serde_json | 1.0 | MIT OR Apache-2.0 | World representation |
| rusqlite (bundles SQLite, public domain) | 0.43 | MIT | Storage |
| calamine, csv, zip | 0.38, 1.4, 9.8 | MIT; Unlicense OR MIT; MIT | Spreadsheets, CSV and packed files |
| kurbo | 0.13 | Apache-2.0 OR MIT | Geometry |
| skrifa | 0.49 | MIT OR Apache-2.0 | Glyph outlines |
| vello_cpu | 0.4 | Apache-2.0 OR MIT | Drawing without a window |
| vello (with wgpu) | 0.12 | Apache-2.0 OR MIT | Drawing in the window |
| winit | 0.30 | Apache-2.0 | Window and input |
| wasmi, wat | 2.0, 1.263 | MIT OR Apache-2.0; Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Sandboxed native functions |
| tokio | 1.54 | MIT | Running agents side by side |
| ring | 0.17 | Apache-2.0 AND ISC | Password hashing and checksums in the window |
| objc2, objc2-foundation, objc2-app-kit | 0.5, 0.2, 0.2 | MIT | macOS files and clipboard |
| libc, pollster, png | 0.2, 1.0, 0.18 | MIT OR Apache-2.0 | System calls, start-up, pictures |

A build for a Mac with Apple silicon uses 194 third-party crates, almost all brought in by wgpu and winit. Their licences are MIT, Apache-2.0, Zlib, Unicode-3.0, ISC, BSD, Unlicense, CC0 or combinations of those; none is copyleft according to their metadata. This was read from metadata, not audited.

Most of these licences ask that their notice travels with a copy of the program. The source repository does not need more than this page, but a downloadable app must include the notices of everything built into it. `packaging/macos/package` does not do that yet.

**Bundled icons.** `crates/kernel/src/icons.txt` holds 178 icons from Lucide (lucide-static 1.82.0, ISC licence, https://lucide.dev), fetched on 2026-11-27 as individual SVG files from the npm package through cdn.jsdelivr.net and reduced to path data (22 KB). The licence notice is in `crates/kernel/src/icons.LICENSE`. Parts of Lucide derive from Feather (MIT).

**Bundled fonts.** Instrument Sans and Newsreader, under the SIL Open Font License 1.1, are built into the engine and the browser page. The notices are in `crates/render/fonts/`. Monospaced text and missing signs use the operating system's own fonts, in place, and never copy them. Only macOS has been run.
