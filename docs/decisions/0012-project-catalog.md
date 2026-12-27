# 0012 — Reading the local project catalog

> **Implementation status:** Integrated in the catalog of that engine. Decoder isolation and save contracts are in [0013](0013-import-isolation.md) and in the [MCP reference](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/mcp.md).

Original proposal of 2026-12-20.

## Context

The project manifest may point to files. A relative name inside the root may share a physical file with a name in another directory. Path normalization does not determine the number of hard links.

## Decision

The operator chooses a trusted local root. The schema 1 manifest stays valid. Schema 2 requires a list of up to 256 assets, unique IDs, distinct relative paths under assets/ and positive versions. Initial input limits are 64 KiB for the manifest, 16 MiB per asset and 64 MiB for the sum of catalog files. These are input byte limits. Decoded formats need their own budget.

Open relative to the directory, reject ambiguous components and symbolic links, check the regular file and count links on the same open file before and after reading. Require exactly one link, including for the manifest. A query failure or size change interrupts the operation. Publish the complete catalog only at the end. Listing exposes ID, version and size.

## Alternatives and limits

Canonicalization alone leaves a window between checking and opening. cap-std 4.0.3 (MIT option) provides directory relative opening on Windows and Linux at the cost of transitive dependencies. On Windows, winapi-util 0.1.11 (MIT option) allows querying the open identifier without local unsafe code. On Unix the standard library provides nlink. Both queries add work on load, outside drawing. Replacing these dependencies stays localized in project.rs.

A folder that uses hard links to deduplicate data needs independent copies. The count does not prove the origin of the bytes nor prevent concurrent modifications of the same size. For untrusted content it is necessary to isolate import with its own permissions. Do not grant concurrent write to untrusted processes. The read policy does not automatically cover future save operations.

## Verification

The session tests catalog_rejects_files_with_multiple_links and manifest_rejects_shared_file_before_opening_project require refusal before publication and success after removing the second name. Repeat on Windows and Linux.
