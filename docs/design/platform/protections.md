# Platform protections of the Rust MnemoCode

Label: platform. Targets: the command line on Linux, macOS and Windows; the WebAssembly inside
`multi-chain-wallet-tools` pages. Each measure, with its threat, call, privileges, read-back,
refusal and primary sources, is in `protections.json` (66 measures: 32 required, 9 optional,
25 rejected). This file holds the decisions, what exists today, and the open points.

## Since 2026-11-26: secret-protection-core

[ADR 0014](../architect/adr/0014-secret-protection-core.md) replaced the program's own layer with
secret-protection-core, 0.2.0 then, 0.3.1 since 2026-12-01 and 0.4.1 since 2026-12-07. The measures below stay the record
of what each protection is for; who carries them out changed, and where the record rejects a measure
or orders the start otherwise, this section holds:

- From secret-protection-core, entered once per secret command and checked strictly: the core
  dump limit and the dumpable flag (L-CORE-LIMIT, L-DUMPABLE, M-CORE-LIMIT), tracers (L-TRACER),
  PT_DENY_ATTACH under the hardened runtime (M-DENY-ATTACH, M-HARDENED-RUNTIME), WER without heap
  data (W-WER-NOHEAP), the seccomp filter and Landlock (L-NO-NEW-PRIVS, L-SECCOMP-SOCKETS,
  L-SECCOMP-EXEC, L-LANDLOCK-WRITES, L-LANDLOCK-SCOPES), the macOS sandbox, which now denies by
  default, the Windows mitigation policies and DLL search (W-MITIGATIONS, W-DLL-SEARCH), secret
  pages (L-MLOCK, M-MLOCK, W-VIRTUALLOCK, L-MEMFD-SECRET, L-WIPEONFORK), and the census of open
  descriptors and shared memory before the secret. Since 2026-12-01 (secret-protection-core 0.3)
  also: the memory cap, set by the isolation and required (`limit_memory`, L-RLIMIT-DATA,
  W-JOB-MEMORY); the swap check, which also tells a control group that forbids swap and then
  speaks of hibernation, where the system may hibernate (`unencrypted_swap`, `swap_forbidden`,
  `hibernation_possible`, L-SWAP-CHECK); the start without swap (`restart_without_swap`, L-NO-SWAP); the zeroing
  allocator and the pages of typed and large secrets; descriptors inherited from the launcher closed
  at start and read back (`close_inherited`, `os/inherited.rs`); and on macOS the controlling terminal checked as given up
  (`leave_terminal`, `NoControllingTerminal` required). Since 2026-12-07 (secret-protection-core 0.4)
  also: a hold against sleep, asked for just before the isolation and kept with the process
  (`KeepAwake`, N-SLEEP-INHIBIT; on Linux a Ctrl+C that comes as a signal ends its helper), told in
  the report where the system gives none; and the filter of what the Windows worker writes to the
  console (`TerminalFilter`). Since 2026-12-22 (secret-protection-core 0.5) also: the signals that
  end or suspend a command (`StopHandling`, N-SIGNALS), passed on to a command of the menu too; the
  private screen (`PrivateScreen`, N-PRIVATE-SCREEN); on macOS the controlling terminal given up at
  start, before the menu, and read back (`give_up_terminal`, M-NO-TERMINAL), and the signature read
  (`hardened_signature`), so that a copy without the hardened runtime asks for no secret.
- Still the program's own: the fresh process of each menu task (N-FRESH-PROCESS); on macOS the
  first program of a session, which cannot give its terminal up, running its command in a copy of
  itself (`os/macos.rs`); on Linux the terminal stays, as the filter refuses typing into it and
  Ctrl+C and Ctrl+Z keep working; and on Windows the whole secret command run in an AppContainer
  worker that the program answers for console and files (`os/relay.rs`), as a Windows process cannot
  keep itself off the network and the files.
- Rejected in the record below and in use since: `N-GUARD-PAGES`, `L-WIPEONFORK`,
  `L-INHERITED-FDS`, `L-SECCOMP-EXEC`, `M-SEATBELT-EXEC`, `W-JOB-NO-CHILDREN`, `L-LANDLOCK-SCOPES`
  and `N-SLEEP-INHIBIT` from secret-protection-core, and `W-NETWORK-SANDBOX` as the Windows worker. Linux and Windows
  require that no other program starts (`NoNewPrograms`), and every row the record marks as
  reported is required by the strict check.

## Decisions

1. **Refusal policy.** A secret command refuses to start when a protection its system requires
   does not read back, as secret-protection-core's strict check reads them (`os/protect.rs`
   `required`): the core-dump protection, `RLIMIT_CORE` not {0, 0} (Linux, macOS) and
   `PR_GET_DUMPABLE` not 0 (Linux), no tracer (`TracerPid` 0, Linux; owner, 2026-10-27), the
   sandbox's measures, and since 2026-12-01 the memory cap (Linux, Windows) and the controlling
   terminal given up (macOS). Every other measure that the system refuses
   is reported in the startup checks, on the Protection line and in the self-test, never assumed
   (owner rule of 2026-10-13, CAP-CLI-SECRET-GATE; RUST-11). A refused memory lock warns once. Apart
   from the protections, a command whose result is secret refuses on a terminal without a private
   screen (`N-PRIVATE-SCREEN`, owner, 2026-10-27).
2. **A fresh process per secret command** (`N-FRESH-PROCESS`). The menu starts each command as a
   new process of the same executable, as the TypeScript program does. Landlock before ABI 8 binds only the calling thread, and no_new_privs, the seccomp filter, the Landlock domain, the Seatbelt profile and the job bind the process for good, so a menu that ran a command in a thread would stay bound by it.
   Order at start, before
   the first thread, proved by a test like mhfe's G10:
   - Linux: `RLIMIT_CORE` 0, `PR_SET_DUMPABLE` 0, `RLIMIT_DATA` cap → parse options, make the missing
     output folders and open them → `no_new_privs` → seccomp with TSYNC → Landlock → read back
     everything → threads, then secrets.
   - macOS: `RLIMIT_CORE` 0, `PT_DENY_ATTACH` → options → Seatbelt (deny network) → read back.
   - Windows: `SetDefaultDllDirectories`, `WerSetFlags(NOHEAP)`, job with a memory limit → options →
     read back; no network or write restriction exists without an administrator.
3. **Secrets in pages of their own** (ADR 0003; this report's first proposal, which counted page
   locks replaced until secret-protection-core took the pages over on 2026-12-01). A secret buffer
   reserved at its final size lies in pages of its own between guard pages, secret memory on Linux
   where the kernel gives it, and is locked (`mlock`; `VirtualLock` after raising the working set
   by its pages) before it is filled. An owner over the budget is not locked, and the lock warning
   after the command says so. The zeroing allocator wipes every freed block and marks none `MADV_DONTDUMP` (RUST-13 as
   amended on 2026-10-27); large work areas, the scrypt area of an age encryption and card rasters
   among them, get a free-memory check before allocation and the swap warning.
4. **Linux sandbox.** seccomp refuses other architectures, x32, `socket`, `socketpair` and the three
   `io_uring` calls; Landlock handles every file-changing right of the kernel's ABI and grants the
   publication rights only beneath folders that the preflight made new before the secret: a menu
   task's folder (`design-files` in the folder chosen) or a command line's output folders. A
   command line's output files are reserved then, empty, private and held open, and written through
   those descriptors; no existing folder gets a rule (CORE-55: a right beneath the home folder would
   let a dependency plant a shell start-up file or an autostart entry that runs later outside the
   sandbox). A process ending before it saves cannot remove what it made, which is named. The
   preflight makes a missing parent, with any missing folders above it, before the secret (owner, 2026-10-27;
   TS makes them at publication, `private-file.ts:271`), and those stay after a cancel, since a
   Landlocked process cannot remove the folder its rule sits on. It applies on the private screen too: re-encode asks its outputs before
   the old phrase, a second Landlock restriction rules them before that phrase is read, and the save retry keeps to the ruled folders. With `--configure`, Encode, Embroidery and Split ask the output paths before the Seedshift dates: no isolation stands while they are asked, and `rule_writes` then enters it once, granting only the new folder of the task's files, before the dates and the seed phrase are typed; re-encode's new backup does the same before its dates. Shift+Tab from the dates or the seed phrase back to these settings keeps that restriction: another folder is refused (`cli.output-questions.folder-locked`). Dates stay in secret owners outside the command arguments. No network namespace: on the release targets it closes no path the socket
   filter leaves open (owner, 2026-10-27; RUST-10 amended). No `execve` denial on Linux or in Seatbelt, and no
   limit on child processes in the Windows job: filters, Landlock domains, the Seatbelt profile and the job
   pass to a started program, which gains nothing the process lacks (owner, 2026-10-27; TS 0.1.0 has all three).
5. **Memory limits** (owner requirement 2): a free-memory check before any large work area on all
   three systems, and a hard cap, `RLIMIT_DATA` on Linux and a job object's process-memory limit on
   Windows, set to one named value: the measured peak of the heaviest operation (an age-encrypted candidate
   list at its largest, about 0.6 GiB, and the largest card export) plus a quarter, rounded up to
   a multiple of 64 MiB (about 0.7 GiB if the list is the heaviest); a test runs that operation
   under it (owner, 2026-10-27). macOS enforces neither
   limit reliably and gets none. Since 2026-12-01 secret-protection-core sets the cap at the
   isolation (`Options::limit_memory`), and the strict check requires it.
6. **Crash reporting.** On Linux, dumpable read back as 0 makes the kernel drop every dump before
   it reads `core_pattern`, piped ones included (https://git.kernel.org/pub/scm/linux/kernel/git/stable/linux.git/tree/fs/coredump.c?h=v6.8#n553; copies in skeptic `round3/`), so no handler
   is read or named. On Windows the line names an administrator's `LocalDumps` setting.
7. **No secret goes to another program** (`N-NO-SECRET-CHILD`): card images are rasterised in
   process, not by `pdftocairo`, whose memory after `execve` is dumpable, readable by the same user
   and swappable.
8. **Ending signals are handled by the main thread; Ctrl+Z suspends, as in TS** (`N-SIGNALS`).
   secret-protection-core's handlers record SIGINT, SIGTERM, SIGHUP and SIGQUIT (without
   `SA_RESTART`) and on Unix put the hidden terminal back at once. The main thread, woken from
   its key read, which that restore ends, or seeing the flag between search steps and library
   calls, restores the terminal, leaves the private screen,
   removes what its saves staged and exits with 128 + the signal (130 and "Cancelled." for SIGINT,
   as TS, and for SIGQUIT, as mhfe): removing folders is not async-signal-safe, and a handler that
   redrew the screen could let the main thread finish a secret line on the main screen. SIGTSTP,
   taken only while a key session has the terminal switched, gives it back, then stops the process group; on continue the
   session takes it again, and the private screen, which stayed up, needs no drawing. mhfe's SIGTSTP-to-SIGINT would
   end the search that TS suspends (`CAP-CLI-LONG-SEARCH-CONTROL`, RUST-14). Windows: the console
   handler sets the same flag and, for a closed console, waits for the cleanup within the system's
   5 s. Without a private screen a secret result is refused when standard output is a terminal and
   written as TS to a file or a pipe (`N-PRIVATE-SCREEN`, owner, 2026-10-27).

## Required measures

| Target    | Measure                                                                                                                                                                                        | Read back · on refusal                                     |
| --------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------- |
| Linux     | `L-CORE-LIMIT` setrlimit(RLIMIT_CORE, 0)                                                                                                                                                       | getrlimit · refuse secrets                                 |
| Linux     | `L-DUMPABLE` prctl(PR_SET_DUMPABLE, 0): stops ptrace, /proc/PID/mem, process_vm_readv by the same user                                                                                         | PR_GET_DUMPABLE after the last step · refuse secrets       |
| Linux     | `L-TRACER` TracerPid in /proc/self/status                                                                                                                                                      | the reading · refuse secrets                               |
| Linux     | `L-MLOCK` secret-protection-core's pages, locked (ADR 0003)                                                                                                                                    | mlock result, startup probe naming RLIMIT_MEMLOCK · warn   |
| Linux     | `L-NO-SWAP` started again in a systemd scope with MemorySwapMax=0 where swap is unencrypted                                                                                                    | `memory.swap.max` read back as 0 · the swap warning        |
| Linux     | `L-SWAP-CHECK` /proc/swaps to dm-crypt; zram only without `backing_dev`; names hibernation                                                                                                     | the reading, "cannot tell" when unreadable · warn          |
| Linux     | `L-RLIMIT-DATA` the memory cap                                                                                                                                                                 | getrlimit · refuse secrets                                 |
| Linux     | `L-NO-NEW-PRIVS`                                                                                                                                                                               | PR_GET_NO_NEW_PRIVS · report, skip seccomp and Landlock    |
| Linux     | `L-SECCOMP-SOCKETS` filter with TSYNC                                                                                                                                                          | probes: socket and io_uring_setup give EACCES · report     |
| Linux     | `L-LANDLOCK-WRITES` rights by ABI, rules only on the new folders made before the secret                                                                                                        | probe: /dev/null for writing gives EACCES · report         |
| macOS     | `M-CORE-LIMIT` setrlimit(RLIMIT_CORE, 0)                                                                                                                                                       | getrlimit · refuse secrets                                 |
| macOS     | `M-DENY-ATTACH` ptrace(PT_DENY_ATTACH)                                                                                                                                                         | none exists; a traced process exits · report "requested"   |
| macOS     | `M-SEATBELT-NETWORK` sandbox_init `(deny network*)`                                                                                                                                            | probe: UDP connect refused · report                        |
| macOS     | `M-SWAP` vm.swapusage: swap that macOS reports unencrypted                                                                                                                                     | the reading, "cannot tell" when unreadable · warn          |
| Windows   | `W-WER-NOHEAP` WerSetFlags(NOHEAP); LocalDumps named, not read                                                                                                                                 | WerGetFlags · report                                       |
| Windows   | `W-DLL-SEARCH` the GNU target's imports gated to KnownDLLs; SetDefaultDllDirectories                                                                                                           | release gate, call result · gate fails                     |
| Windows   | `W-VIRTUALLOCK` secret-protection-core's pages, the working set raised by each buffer's pages, VirtualLock                                                                                     | call results · warn                                        |
| Windows   | `W-JOB-MEMORY` job with ProcessMemoryLimit                                                                                                                                                     | IsProcessInJob, QueryInformationJobObject · refuse secrets |
| Windows   | `W-PAGEFILE` the page files and the setting that encrypts them; BitLocker cannot be read                                                                                                       | the reading, "cannot tell" when unreadable · warn          |
| All three | `N-MEMORY-PRECHECK`, `N-FRESH-PROCESS`, `N-NO-ECHO`, `N-PRIVATE-SCREEN`, `N-SIGNALS`, `N-NO-CLIPBOARD`, `N-NO-ARGV-ENV`, `N-PRIVATE-FILES`, `N-CLOUD-FOLDERS`, `N-NO-SECRET-CHILD`, `N-REPORT` | see the JSON                                               |
| Browser   | `B-WIPE`, `B-CSP-OFFLINE`, `B-VAULT-FRAME`, `B-NO-STORAGE`, `B-EGRESS-TRIPWIRE`                                                                                                                | see below                                                  |

Privileges: none of the required native measures needs an administrator. `mlock` and
`VirtualLock` are bounded by `RLIMIT_MEMLOCK` (8 MiB since Linux 5.16, 64 KiB before) and by
the working set.

## Optional and rejected, in one line each

Optional: `M-MLOCK` (macOS
encrypts swap; kept as the same `cfg(unix)` code), `L-MEMLOCK-SOFT`, `L-MEMFD-SECRET` (the one call
that inhibits hibernation; taken through secret-protection-core where the kernel gives it), `M-HARDENED-RUNTIME` (task_for_pid and DYLD
injection need same-user code), `W-MITIGATIONS` (AppInit needs an administrator, hooks need user32),
`L-LANDLOCK-NET` (inherited sockets come from the trusted parent), `M-SEATBELT-WRITES` (untested
against terminal output), `B-WORKER`, `B-WASM-MAX-MEMORY`.

Rejected: `L-CRASH-HANDLER`, `L-DONTDUMP-SECRETS` and `L-DONTDUMP-WORK` (no dump once dumpable reads
0), `M-REPORTCRASH` and `B-NO-MLOCK` (no API), `L-YAMA` (dumpable already covers it),
`L-SECCOMP-EXTRA`, `N-GUARD-PAGES`, `L-WIPEONFORK` and `L-INHERITED-FDS` (guard the program's own
code or a trusted parent, CORE-54), `L-MLOCKALL` (fails past the lock limit), `L-RLIMIT-AS` (counts
reservations), `M-MEMORY-LIMIT` (not enforced), `N-SLEEP-INHIBIT` (idle sleep only),
`L-SECCOMP-EXEC`, `M-SEATBELT-EXEC` and `W-JOB-NO-CHILDREN` (a child gains nothing the process
lacks; owner, 2026-10-27), `L-NETNS` (no path left open by the socket filter on the release targets;
owner, 2026-10-27), `W-MEMORY-READERS` (the owner keeps WRITE_DAC; PPL needs Microsoft signing),
`W-NETWORK-SANDBOX` (AppContainer needs a broker, a profile and brokered files),
`L-LANDLOCK-SCOPES`, `N-UMASK`, `B-COOP-COEP`.

## What exists today

|                        | mhfe `67e0b4c`                                                                                            | MnemoCode TypeScript `7d0d4ee`                                                                                                      | `mnemocode-rust` (unborn)                                                                                                                    |
| ---------------------- | --------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| Linux core dumps       | limit and dumpable, both read back (`protect.rs:34-49,112-216`)                                           | both set, only dumpable read back (`sandbox-linux.ts:257-267`)                                                                      | both, read back (`protection/linux.rs`)                                                                                                      |
| Linux readers          | dumpable                                                                                                  | dumpable                                                                                                                            | dumpable; refuses a tracer                                                                                                                   |
| Linux lock, dump marks | mlock with a shared-page count; DONTDUMP on Argon2 only                                                   | none (V8 aborts on locked pages, `sandbox-linux.ts:21-24`)                                                                          | own mmap per secret with guard pages, DONTDUMP, WIPEONFORK, mlock, smaps read-back; refuses on any failure                                   |
| Linux swap             | dm-crypt and zram check (`protect.rs:829-931`)                                                            | same (`swap-check.ts`)                                                                                                              | none                                                                                                                                         |
| Linux sandbox          | seccomp per thread (sockets, io_uring), Landlock ABI 1-4 per thread, user and network namespace, probes   | seccomp TSYNC (sockets, io_uring_setup, exec), Landlock with the ABI 8 TSYNC flag on every kernel                                   | seccomp with 13 denials, a syscall ceiling and an ioctl list; Landlock ABI ≥ 5 on opened outputs; network namespace without a user namespace |
| macOS                  | RLIMIT_CORE read back, mlock                                                                              | RLIMIT_CORE (no read-back), PT_DENY_ATTACH, Seatbelt (network, exec) with probes                                                    | refuses to run                                                                                                                               |
| Windows                | nothing (reported)                                                                                        | WER NOHEAP, mitigation policies, job without children, all read back                                                                | refuses to run                                                                                                                               |
| Memory limits          | free-memory check before Argon2 (`engine/native.rs:45-48`, `cgroup.rs`)                                   | none                                                                                                                                | explicit allocation maximum                                                                                                                  |
| Terminal               | raw input, private screen; SIGINT, SIGTERM, SIGHUP; SIGQUIT and SIGTSTP raise SIGINT (`protect.rs:51-89`) | raw input, private screen, SIGINT; Ctrl+Z during a search stops the job with the private screen shown (`terminal-input.ts:477-497`) | no terminal code                                                                                                                             |

What each platform still lacks against the required set: Linux, the core-limit read-back (TS),
`L-TRACER` (mhfe, TS), zram writeback in the swap check, rules for outputs in
Landlock (mhfe and TS drop Landlock for any command that saves), the memory cap; macOS, the
core-limit read-back; Windows, `W-VIRTUALLOCK`, `W-DLL-SEARCH`, `W-JOB-MEMORY` and the LocalDumps
reading. RUST-09 to RUST-13 cover core dumps, the Linux sandbox, read-back, the release profile and
secrets in memory; they say nothing for Windows' missing sandbox, macOS' encrypted swap, the
crash-handler case or memory caps (see the changes below).

From `mnemocode-rust` the design keeps the read-back of both core-dump settings and Landlock rules
on opened output folders; it drops guard pages, WIPEONFORK, smaps parsing, the extra syscall
denials, the syscall ceiling, the ioctl list, the descriptor refusal, the refusal to run without a
lock, and the refusal to run on macOS and Windows.

## Browser

Page code can wipe what it owns: Rust zeroizes each secret in linear memory on drop, and the page
fills its `Uint8Array`s with zeros. It cannot wipe JS strings, the value of a DOM field, or the
browser's own copies; it cannot lock memory, see swap or stop crash reports. So (`B-WIPE`): every
WASM file registers the zeroing allocator (ADR 0003), so wasm-bindgen's argument copies, `&str`
and `&[u8]` alike, are wiped when the shim frees them; a secret entry's other arguments are
numbers, booleans or `JsValue` converted inside Rust. Before wasm-bindgen 0.2.130 a later argument
check that threw (`_assertClass`, `_assertChar`, `_assertNonNull`) left the copy never freed, as
mhfe's AUD-012-SEC001 left copies on a refused option; 0.2.130 frees it
(`wasm-bindgen-cli-support-0.2.130/src/js/binding.rs:1281-1324`), and the rule stays as a second
guard. The page wipes its
`Uint8Array`s after the call; a text result leaves once, as one JS string, on request; a test
scans `memory.buffer` for a public test secret after each operation.

wallet-tools already gives the rest, and MnemoCode adds nothing to it: the offline pages' exact CSP
with `connect-src 'none'` and `'wasm-unsafe-eval'`, checked by the artifact gate
(`apps/key-derivation/scripts/verify-key-derivation-artifact.mjs:51-55`); no storage APIs in the
built page (same gate, `:397-399`); on the network page, the opaque-origin vault frame with its own
`connect-src 'none'` and the validated MessagePort of `packages/network-boundary`; the egress
tripwire `SecretEgressGuard` of `packages/secret-boundary`. `packages/secret-vault` is only the
frame's bootstrap and `packages/build-security` only build identity; neither protects memory.
COOP and COEP are not needed: MnemoCode uses no SharedArrayBuffer, and a page opened as a file
cannot send headers.

## Corrections to the inputs

- TS `CAP-CLI-LINUX-LANDLOCK` claims Landlock from Linux 5.13; the TS passes
  `LANDLOCK_RESTRICT_SELF_TSYNC` (ABI 8) on every kernel (`sandbox-linux.ts:152,331`), which
  earlier ABIs refuse, so no Landlock applies before ABI 8.
- mhfe and TS count every zram device as memory; zram with `backing_dev` writes pages to a disk.
- mhfe `protect.rs:588-590` gives commands that write no network namespace, as "no owner of a new
  file maps to the system's users". File creation checks the caller's kernel user id, which the
  file system maps: in the probe, files made, linked and renamed in the namespace are 1000:1000 on
  disk (`probe-netns/README.txt`, skeptic `round2/probe-ga/README.txt`).
- `mnemocode-rust` enters a network namespace with `unshare(CLONE_NEWNET)` alone
  (`isolation/linux.rs:29`), which needs CAP_SYS_ADMIN: never for a normal user.
- TS reads back neither core limit (`sandbox-linux.ts:260-265`, `sandbox-macos.ts:102`).

## Changes for the coding guide

- RUST-09: read back after any credential change.
- RUST-10: the network namespace is out (owner, 2026-10-27, done in the guide); still to name the
  exemptions: Windows has no unprivileged network or write restriction; macOS has Seatbelt for the
  network only.
- RUST-13: the swap warning is for Linux (macOS encrypts swap, Windows cannot tell); zram counts
  only without `backing_dev`; Windows locks with `VirtualLock` after raising the working set;
  locks are counted per page, since one `munlock` unlocks a page for every secret on it (ADR 0003).
- A memory cap (`RLIMIT_DATA`, job memory limit) and a free-memory check before large areas,
  answering owner requirement 2, are in no rule yet.

## Owner decisions and release checks

1. Decided on 2026-10-27: a tracer refuses secrets on Linux (`L-TRACER`).
2. Decided on 2026-10-27: no `execve` denial in `CAP-CLI-LINUX-SECCOMP` and
   `CAP-CLI-MACOS-SEATBELT`, no limit on child processes in `CAP-CLI-WINDOWS-JOB-NO-CHILDREN`, whose job
   keeps the memory cap; `CAP-CLI-WINDOWS-MITIGATIONS` stays as TS (port), its measure `W-MITIGATIONS` optional.
3. Decided on 2026-10-27: no network namespace; its clause left RUST-10.
4. Decided on 2026-10-27: the cap of decision 5 plus the free-memory check.
5. A release check, not an owner decision: on each new macOS (27 now), whether `sandbox_init`
   with a custom profile still runs; if Apple removes it, macOS has no network block left
   (`M-SEATBELT-NETWORK`).
6. Decided on 2026-10-27: card images rasterised in process, at the owner's parity level (PLAN).
7. Decided on 2026-10-27: `x86_64-pc-windows-gnu`, as mhfe, with the KnownDLL import gate
   (`W-DLL-SEARCH`), checked on an empty executable in increment 0, and rust-lld's --dependent-load-flag
   beside it where increment 0 finds it works.
8. Decided on 2026-10-27: a secret result is refused on a terminal without a private screen, as
   mhfe (AUD-007-SEC001), and written as TS to a file or a pipe.
9. Decided on 2026-10-27: an output's missing parent is made before the secret, so the rule sits
   on the parent; folders made so stay after a cancel.
10. Not needed: `L-NETNS` was dropped on 2026-10-27.
