# PE32 parser and image-layout validation contract

Status: normative implementation contract for `runtime/v0-bootstrap`.
Scope: PE32/i386 image parsing and mapping. This document does not define execution or API compatibility.

## Boundary and ownership

The parser consumes an immutable byte slice and returns either a fully validated PE32 representation or an error. It performs no guest-memory allocation and no writes.

The mapper consumes only that validated representation. It constructs an image layout and mapped bytes; it does not re-interpret file headers or silently repair malformed metadata.

Guest memory consumes mapped regions and permissions. It does not know about DOS headers, section tables, RVAs, or data-directory formats.

No partially validated object may cross a boundary.

## Address domains

Use distinct types for:
- `FileOffset`: byte position in the input file.
- `Rva`: offset relative to the loaded image base.
- `Va`: 32-bit guest virtual address.

Conversions must be explicit and checked. Never treat a file offset as an RVA, or an RVA as a VA, without a named conversion that validates its domain and range.

All range checks use checked arithmetic and half-open ranges: `[start, end)`. A zero-length range is handled explicitly. No saturating arithmetic is permitted for validation.

## Parser acceptance rules

### DOS, NT, COFF and optional headers

- Require the DOS signature and a complete DOS header.
- Read `e_lfanew` with checked conversion and require the complete NT signature, COFF header, declared optional header, and section table to fit in the file.
- Require the PE signature.
- Require `IMAGE_FILE_MACHINE_I386` (0x014c) and PE32 optional-header magic (0x010b). Reject PE32+ and other machines in this PE32 runtime.
- Require the declared optional-header size to contain every fixed PE32 field the parser reads. Do not substitute a minimum size and then read beyond the declared optional header.
- Validate `NumberOfRvaAndSizes` against the number of directory entries physically present in the declared optional header. Reject a count that cannot fit; do not clamp it.
- Preserve only directories actually declared by the header. Do not synthesize missing entries.

### Alignment and image dimensions

- Require nonzero `SectionAlignment` and `FileAlignment`; validate their relationship and the PE-defined low-alignment exception.
- Validate `SizeOfHeaders` against the complete headers/section-table extent, file length, and file alignment.
- Validate `SizeOfImage` as nonzero, section-aligned, large enough for headers and all virtual section ranges, and within the implementation's explicit allocation cap.
- Validate image-base alignment as required by PE32.
- Validate each nonempty section's virtual address and raw file pointer against their respective alignment rules.
- Reject arithmetic overflow before comparing any end address or allocating memory.

### Sections

- The in-memory section extent is `VirtualSize`; raw bytes copied are `min(VirtualSize, SizeOfRawData)`. The rest of the virtual extent is zero-filled. Raw padding beyond `VirtualSize` is not guest-visible.
- A section with zero virtual extent has no mapped virtual bytes. Its raw file range must still be file-bounded if raw data is declared.
- Validate every raw range against the file.
- Validate every virtual range against `SizeOfImage`.
- Reject overlapping nonempty virtual section ranges and sections that overlap the header mapping.
- Keep raw-file overlap policy explicit. Do not confuse raw-file overlap with virtual-address overlap.
- Preserve section characteristics as metadata; do not infer permissions from section names.

### Data directories

- A directory with both RVA/offset and size zero is absent.
- Reject inconsistent absent/present pairs unless a directory's PE-defined semantics explicitly permit them.
- Validate every declared directory using its correct address domain. Most directories use an RVA; the certificate/security directory (index 4) uses a file offset and must be validated against file bytes, not mapped as an RVA.
- A directory's declared byte range must fit wholly within its valid backing domain. Do not accept a directory merely because its first byte translates.
- Directory-specific parsers must remain inside the directory's declared range, not merely somewhere else in the file or image.

### RVA-to-file translation

- Header RVAs may translate directly only when the requested complete range lies within `SizeOfHeaders` and the file.
- Section-backed translation is valid only for the file-backed prefix of a section: offset within `min(VirtualSize, SizeOfRawData)`.
- A virtual zero-fill tail has no file offset and must return a specific error.
- The complete requested range must remain within one valid mapping span. Reject gaps, overlaps, and cross-boundary reads.
- Use checked addition for RVA, section-relative offset, raw pointer, and requested length.

## Directory parser contracts

### Imports

- The import descriptor array is bounded by the import directory's declared size.
- A complete all-zero descriptor must occur within that range. Missing terminator is an error.
- Each descriptor's name RVA must resolve to a bounded, NUL-terminated string.
- Each thunk walk is bounded by both a hard implementation limit and valid file-backed image data. It must encounter a zero terminator.
- Validate ordinal thunk reserved bits according to PE32 semantics; do not silently truncate malformed ordinal values.
- Validate every name thunk's hint/name record and NUL-terminated name within valid file-backed bytes.
- Validate FirstThunk slot RVAs and their complete 4-byte ranges before exposing import metadata.
- Preserve exact DLL name and name-or-ordinal identity.

### Exports

- Validate the complete export directory header and each declared function/name/ordinal table range before indexing.
- Validate counts and multiplication/addition before allocation or indexing.
- Validate ordinal base subtraction and function-table bounds.
- A zero EAT entry is an empty export slot, not a valid target.
- A forwarder RVA must point to a NUL-terminated string wholly inside the export directory range.
- Do not treat export-table presence as proof of ABI compatibility or provider registration.

## Mapper contract

Given a validated PE:
- Allocate no more than the validated `SizeOfImage` and the implementation cap.
- Copy exactly `SizeOfHeaders` header bytes.
- For each section, copy exactly `min(VirtualSize, SizeOfRawData)` bytes to its RVA.
- Leave the remainder of each virtual section zero-filled.
- Never map raw padding beyond `VirtualSize`.
- Produce non-overlapping mapped section spans and preserve permission metadata.
- Reject an entrypoint outside the image; executable-section membership is a separate explicit validation policy, not an accidental parser side effect.

## Guest-memory contract

Guest memory receives mapped regions, not PE file structures.
- Every access validates the complete range before reading or writing.
- An access must fit wholly inside one permitted region; no cross-region partial access.
- Fetch, read, and write are distinct access kinds.
- Guest writes obey final guest permissions.
- Loader fixups use a separately scoped loader capability and must not weaken guest permissions.
- Failed writes leave memory unchanged.
- Host pointers never escape as guest addresses.

## Error and testing contract

Errors must identify the failing field/domain and reason. No parser panic, unchecked slice indexing, silent clamping, fallback interpretation, or partial success is acceptable.

Test independently:
1. Parser: valid minimal fixtures, every header truncation boundary, overflow values, invalid alignments, impossible directory counts, overlapping sections, malformed directory ranges, unterminated strings/thunks, and zero-fill RVA rejection.
2. Mapper: raw smaller/equal/larger than virtual size, zero virtual size, header copy, zero-fill, exact section extent, and allocation limits.
3. Guest memory: unmapped/permission/cross-region faults, full-range preflight, loader-only fixups, and no mutation after failure.
4. Integration: only validated parser output reaches the mapper; only mapped regions reach guest memory.

Fuzz the parser with arbitrary byte slices. The required invariant is no panic, no unbounded allocation, and deterministic rejection of malformed inputs.

## Advancement gate

Do not add relocations, TLS startup, more CPU instructions, broader provider dispatch, or additional execution functionality until parser, mapper, and guest-memory contracts have independent passing test suites. Retail executable acceptance is a compatibility fixture, not a substitute for malformed-input testing.
