# Secret owners in pages of their own and a zeroing allocator

## Context

RUST-13 and CORE-24 ask for secrets in owner types that wipe them, locked out of swap where their
size allows, redacted in `Debug`. The old Rust attempt gave every secret its own mmap and parsed
all of `/proc/self/smaps` on each allocation, and a refused mlock failed the operation
(`mnemocode-rust/crates/mnemocode-native/src/memory.rs:85-96`, `memory/linux/sys.rs:126-128`;
design/assess, decision 2). Some secrets are large or of unknown size when work starts: a search
keeps up to 2^19 + 1 found entropies (TS `src/core/candidate-list.ts:63,71`, about 16.8 MiB at 32
bytes), a candidate list reaches 155,189,248 bytes (CAP-RECOVERY-CANDIDATE-LIST-FORMAT), both over
RLIMIT_MEMLOCK (8 MiB since Linux 5.16, 64 KiB before). Dependencies make copies no owner reaches:
scrypt 0.12.0 allocates its work area with `vec!` and never wipes it
(`scrypt-0.12.0/src/lib.rs:119,133-134`); wasm-bindgen copies every argument into linear memory
and frees it through the global allocator (`wasm-bindgen-0.2.130/src/rt/mod.rs:813-885`), and its
glue grows and shrinks string buffers with `__wbindgen_realloc`
(`wasm-bindgen-cli-support-0.2.130/src/js/mod.rs:3174-3189`); the TS rewrote the generated glue to
wipe (CAP-SSKR-ENGINE-MEMORY-WIPE).

## Decision

- `SecretVec<T>`: the same fixed typed owner for values implementing `Zeroize`, over
  secret-protection-core's `SecretVec` (ADR 0014). Its room is reserved and locked before any
  value is put in and never grows; a rejected appended element is wiped; on drop each value is
  wiped, then the pages are given back, or kept for the next owner (below). `new` moves the values
  into new pages and wipes the vector's whole allocation, its spare room included; it cannot
  protect the caller's earlier preparation.
  Only the outer allocation is protected. Word indexes and retained embroidery rows and row order
  use this owner, as do retained command dates and the outer card-code arrays; nested card text uses `SecretText`. Other nested allocations remain their element's responsibility.
- `SecretBytes` and `SecretText`: a buffer of secret-protection-core's `Secret`, reserved at its
  final size and locked before it is filled, never grown, wiped on drop; `Debug` is `[<Label>: redacted]`, no `Display`.
  Domain owners wrap them and lend slices. `SecretText::take` copies a prepared string into a protected owner and wipes the string's whole allocation before freeing it; copies made earlier are the caller's. Card codes use these owners for every color, label and QR payload. This supersedes the earlier small retained-card/date exception, not the large rendered-page limit.
- Final sizes not known from the input are fixed when the work is made where they can be: a word
  search's found list is reserved at min(candidates, keep) × entropy length, and a date search's,
  whose count is known only at its end, doubles as it comes (`PhraseList`); the candidate-list writer
  reserves the list owner at its exact size from the count. The CLI editor keeps the question limit separately and starts with no allocation; typing grows storage geometrically from 256 bytes by replacing fixed owners. The new owner is locked before copying; the old owner remains held until it is wiped and released. Growth temporarily holds both capacities, and final extraction also holds its exact-size copy. The search walks one working phrase; a candidate whose checksum fits is copied into an owner of its own for its check.
- Word-index owners are `SecretVec<u16>`, with the same lock and wipe lifetime as byte owners: `new` moves the supplied values into pages locked first; Clone reserves new pages before copying. This does not retroactively protect a caller's earlier preparation of an incoming vector.
- Every owner has pages of its own (secret-protection-core, 2026-12-01): between guard pages, out
  of core dumps and child processes where the system allows, on Linux in the kernel's secret
  memory (`memfd_secret`) where it gives it. This is the platform report's "pages of their own"
  (decision 3), which this ADR first set aside for mhfe's counted page locks
  (`mhfe/src/memory.rs:231-349`), where small secrets shared pages. A page per small owner draws
  more on RLIMIT_MEMLOCK; an owner the budget does not hold is not locked, the refusal is
  recorded, and the lock warning says so. Large buffers (`SecretBytes::large`: a drawn page, a
  card document) take pages of their own too, locked while the budget holds them, first come; the
  lock warning does not speak of them. The largest exports of a release bring no lock warning at
  an 8 MiB budget (`mnemocode-cli/tests/large_exports.rs`). In WebAssembly, whose pages are the
  heap, a large buffer stays where it was made.
- A dropped owner of a page leaves its page, wiped and still locked, to the next one: 16 a process
  at most, given back first where the system refuses a new one its lock, and none of them passes
  to a child of `fork`. secret-protection-core has kept them since 0.5; before, the library had
  such a store of its own for each thread. The searches
  make owners for each candidate they weigh, and pages made and given back each time (a mapping
  of secret memory, its descriptor, its guard pages) made `recover-word` with two forgotten words
  take 17 s where 0.2.0 took 0.6 s; with the pool it took 0.75 s (release builds, 2026-12-01), and
  with the pages secret-protection-core 0.5.0 keeps 0.44 s (2026-12-22).
- The searches' many secrets share owners: a page each would spend the 8 MiB lock budget at 2,048
  of them and the 768 MiB memory cap at about 190,000. The 2,048 candidates a word search keeps to
  show lie many to an owner of a page (`ShownWords`), and so do their rows in `recover-word`, which
  write each phrase out only as it is printed; the phrases kept for a candidate list, up to
  2^19 + 1, are their entropies one after another in one buffer (`candidates::list::PhraseList`),
  as the list's file holds them. A card set still keeps an owner for each code of each card, some
  70 a share: the 16 shares of a split fit the budget; `sskr-export` of a group set of up to 256
  shares does not, and its codes then go unlocked, with the warning (open, 2026-12-01).
- The CLI reads secrets with read(2) on its descriptor and writes them through secret-protection-core's `write_secret` and `write_secret_to_stderr`, which write to the descriptor or, as UTF-16, to the Windows console (since 2026-12-22; before, its own write(2) and `WriteFile`), since std's `stdin()` and `stdout()` never carry a secret: their static `BufReader` (8 KiB) and `LineWriter` are never freed, so the allocator never wipes the last input or unflushed piece (Rust 1.99.1 <https://github.com/rust-lang/rust/blob/1.99.1/library/std/src/io/stdio.rs>, lines 341-345, 647 and 722; mhfe reads typed secrets through `io::stdin().lock()`, `hidden_input.rs:106,114,144`).
- `ZeroingAllocator` (secret-protection-core's since 2026-12-01, the same code) wraps the system
  allocator: every block is zeroized (volatile, `zeroize`)
  before it is freed. `realloc` and `alloc_zeroed` are never delegated to the system allocator:
  `realloc` allocates the new block, copies, then wipes and frees the old block through the
  wiping `dealloc` (`GlobalAlloc`'s default), shrinks included. No block is marked MADV_DONTDUMP:
  once dumpable reads 0 the kernel makes no dump (platform report, L-DUMPABLE), and the owner
  dropped that clause from RUST-13 on 2026-10-27. The executable and every WASM file register it.
- The bip39 crate's `Mnemonic` (50 bytes, `ZeroizeOnDrop` with its `zeroize` feature) is a stack
  value, made inside one call of the `bip39` module and dropped there; the arrays from
  `to_entropy_array` and `to_seed_normalized` are copied into `Entropy` and `Seed` and wiped.
  Without `alloc` the crate allocates nothing; its stack copies (entropy bits, PBKDF2 pads and
  HMAC states) are left to the WASM stack scrub and, natively, to the process protections.

## Rejected alternatives

- The old attempt's mapping per secret: it parsed all of `/proc/self/smaps` on every allocation
  and failed the operation past the lock budget. secret-protection-core's pages of their own do
  neither, and are taken above.
- An allocator port passed to every constructor (`mnemocode-rust/crates/mnemocode-core/src/memory.rs:73-94`):
  every API carries it, and the browser has nothing to pass.
- Delegating `realloc` to the system allocator: it frees the old block inside the call, so the
  old bytes cannot be wiped (a write afterwards is a use after free that corrupts dlmalloc's free
  list on wasm32), and an in-place shrink leaves the tail as it was.
- Rewriting wasm-bindgen's glue to wipe returned buffers: needed only without the zeroing allocator.

## Consequences

- Wiping no longer depends on every dependency zeroizing; freeing costs a write of the block, and
  every `realloc` a copy.
- The B-WIPE scan of `memory.buffer` is the test that holds this in the browser: after each
  secret entry, for every secret value it handles, with a public secret reallocated up and down and
  a refused argument beside a secret among its cases (GATES `wasm`); natively, core dumps and
  readers are excluded by the process protections instead.
- A secret may cross into the WASM as `&str`: the glue's copies are freed through this allocator
  once the Rust entry returns, and since wasm-bindgen 0.2.130 also where a later argument is refused
  (`wasm-bindgen-cli-support-0.2.130/src/js/binding.rs:1281-1324`,
  `wasm-bindgen-macro-support-0.2.130/src/codegen.rs:1533-1612`); before, such a refusal left them
  never freed. So as not to lean on the glue alone, a binding entry that takes a secret still
  takes every other argument as a number, a boolean or a `JsValue`, converted and refused inside
  Rust: no wasm-bindgen enum or class argument, and no `Option` of one (TS AUD-012-SEC001).
- A trap leaves every live secret in linear memory (`panic = "abort"` runs no `Drop`), so the
  binding's contract tells the page to drop the instance after a `WebAssembly.RuntimeError`.
- The binding's stack scrub after each secret call has one named size, set from the deepest stack
  measured over every secret entry, with the measurement and the margin beside it; TS measured the
  engine alone (`mnemocode/sskr-wasm/rust/src/lib.rs:22-25`).
- The library has no unsafe code (`forbid`): its pages, page locks and zeroing allocator are
  secret-protection-core's, which took them over from this crate's own (2026-12-01).
