# 0013 — Import and session boundaries

> **Implementation status:** Integrated. The original fuel and output limits were raised for PNG in [0025](0025-base-color-texture.md). The WASM boundary remained valid until [0063](0063-rewrite-for-agents.md).

Original proposal of 2026-12-20.

The process owner chooses the trusted working directory, the capture directory and the role. The protocol neither receives these paths nor chooses permissions. Untrusted clients must receive only the channel of the restricted session. A user with a shell and access to the executable can start another session with their own permissions. The evaluator must keep the oracle outside the folder writable by the author.

## Decoding

The session delivers an in memory copy of the authorized asset by ID. The helper process receives these bytes on stdin, without inherited environment variables. It runs only the WebAssembly module compiled with the engine. The engine does not load modules supplied by the project. The module imports no functions, WASI included, and receives no path, network access, credentials or handles. The native application hosting the interpreter keeps the operator's identity. Capability isolation applies to the module and does not replace operating system isolation if the interpreter fails.

The input limit is 16 MiB, linear memory has a ceiling of 96 MiB, the interpreter budget is 200 million execution units and the reply has a ceiling of 4 MiB. The supervisor ends the process after 8 seconds. A failure refuses the operation with a generic diagnostic. The first proof processes the header and length of PPM P6 images produced by the engine. The output is metadata, without pixels.

The wasmi 2.0.6 interpreter (MIT or Apache-2.0) allows metering execution and limiting memory on Windows and Linux. Running the native parser in a plain child keeps the process authority. A native sandbox would require per system implementations. The chosen cost is starting a process and interpreting the module on each inspection. Assess latency before adopting batches. The replacement interface uses input and output bytes. Building requires the wasm32-unknown-unknown target, but the distribution embeds the module. The internal build uses the same lockfile, offline mode and its own target directory.

## Concurrency

The reader checks identity and link count per decision 0012, takes a shared read lock and compares the content in two passes over the same file. It also compares size and modification date. The catalog uses the validated copy even after the original is removed. Unix locks are cooperative. The check detects changes observed between reads, without guaranteeing atomicity of the whole file tree.

In capture, publication requires an exclusive temporary file, lock, stable identity and a single link before publishing without overwrite. The destination directory must be exclusive to the operator. Checks by name and publication are distinct operations. Do not offer concurrent write in that directory to third parties. Saving scenes uses the open root, requires the current revision, revalidates project data before publishing and preserves the last intact file through versions without overwrite.

## Verification

The security_ tests exercise isolation, concurrency and authorization. The CI matrix runs the Rust and MCP tests on both systems. Regression cases must refuse the operation without disclosing paths, without changing the revision and without bringing down the session.

### Static models

The GLB implementation keeps reading of chunks, buffer views and accessors inside the isolated module. The host validates mesh and indices again, composes the hierarchy and only then installs the scene. The interpreter uses portable-dispatch so as not to depend on tail call optimization on the native stack. The host uses glam 0.34.3 under MIT or Apache-2.0 for matrices, decomposition and quaternions, without its own graphics backend. Composing Euler by sum would fail with parent rotation and scale. The dependency stays in model conversion. The acceptance test must compare world bounds, shared instances and colors under two backends.
