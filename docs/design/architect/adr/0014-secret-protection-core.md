# 0014. secret-protection-core as the protection, and a worker on Windows

Status: accepted, 2026-11-26. Replaces the operating-system layer of ADR 0008 and the page locks of
ADR 0003 for byte secrets.

## Context

Up to 0.2.0 the command line kept its own protection layer: a seccomp filter and Landlock on Linux, a
Seatbelt profile on macOS, DLL search rules on Windows, core dumps and the dumpable flag, and page
locks for its secrets. A review of that layer (CORE-55, 2026-11-24) found gaps it would take long to
close one by one: every ioctl allowed (TIOCSTI), signals and calls to other processes, inherited
descriptors, and a macOS profile that allowed by default. The workspace's crate
`secret-protection-core` (SPC) 0.2.0 now does all of this for any program, audited on its own: a
strict entry, a check of each protection by read-back, folders granted for writing, a census of open
channels, secret buffers, and workers in a sandbox of their own.

## Decision

SPC is the program's protection; MnemoCode keeps only what SPC has no step for.

- **One isolation per secret command,** entered after the questions that name the outputs and
  before any secret: `Isolation::enter_with_folders` with every option that refuses something
  MnemoCode never does (file locks, `sendmsg`, signals to other processes, dynamic code, libraries
  not signed by Microsoft), the new output folders granted, then the strict check of every
  protection the system can give (`require_process_wide` on Linux) and
  `open_channels().only(expected)`. Anything missing stops the command before the secret, with a
  message that names the cause: a tracer, a sandbox or container, a copy without the hardened
  runtime on macOS. Windows opens objects of its own in every process, so there
  the check is against a list taken at the start (`only_since`): after the handlers of the signals,
  which load user32 and with it the themes, and anew once a worker started, before which the
  first list is checked.
- **MnemoCode's own steps:** the console: its private screen, its questions and their editing. The
  keys come through that crate's `HiddenInput`, which a signal handler restores, on Unix since
  2026-12-01 and since 2026-12-22 on Windows too, in the parent, which holds them for its worker. On
  macOS the program gives up its controlling terminal at start, as the sandbox does not refuse
  TIOCSTI; the first program of a session cannot, and runs its command in a copy of itself, which
  can, as the menu runs each of its commands. Since secret-protection-core 0.3 (2026-12-01) that
  crate does what these steps did beside: the memory cap (`limit_memory`, required), closing the
  descriptors a launcher left open (`close_inherited`), the zeroing allocator, typed secret vectors
  (`SecretVec`), the swap warning (`unencrypted_swap`, `swap_forbidden`), and on macOS the check
  that the terminal was given up (`leave_terminal`). Since 0.4 (2026-12-07) it also filters what the
  Windows worker writes to the console (`TerminalFilter`), reads the terminal's size, renames
  without replacing (`rename_new`) and keeps the system from going to sleep while a command may hold
  a secret (`KeepAwake`). Since 0.5 (2026-12-22) it also makes the new folders of the outputs on
  Windows (`WritableFolder`), with an access list for this account alone and the low integrity
  label, and lowers the program itself (`PrimaryLowIntegrity`); keeps wiped pages for the next
  secret; writes the NFKD of a phrase straight into secret memory (`Nfkd`); compares bytes in
  constant time (`equal_bytes`); ends the wait for a worker that answers no more
  (`call_cancellable_by_repeat`); takes the signals that end or suspend a command
  (`StopHandling`), passes them on to a command the program runs (`run_passing_stop_signals`) and
  hides the terminal's echo around it (`HiddenEcho`); holds the private screen (`PrivateScreen`) and
  the console's escape sequences (`ControlSequences`); on macOS gives up the controlling terminal
  (`give_up_terminal`); reads standard input without a buffer (`StandardInput`); tells where a path
  lies (`path_place`); reads the encryption of the page file on Windows and of swap on macOS
  (`unencrypted_swap`); and shows a path byte for byte (`displayable_os`). The arithmetic of SSKR
  shares in the joint repair is reed-solomon-core's `Code` in the field of AES since its 0.5.
- **Ctrl+C and the worker.** The first Ctrl+C is the worker's to act on: it looks at the signals
  between two steps of its work, cleans up and ends. One more, while the parent still waits for the
  worker's answer, ends that wait and the worker with it; the parent gives the terminal back and
  removes what was made for the outputs (AUD-011-API002). The parent holds the keys for the worker
  with Ctrl+C left a signal (`CtrlC::Signal`), as nobody reads a key while the worker is busy.
- **Secret memory:** `SecretBytes` and `SecretText` hold their bytes in SPC's `Secret`, a large
  buffer such as a drawn page included, in pages of its own locked while the budget holds them
  (ADR 0003); where the system gives no such pages, and in WebAssembly, a large buffer stays a
  wiped vector.
- **Windows runs each secret command in a worker.** A Windows process cannot keep itself off the
  network or the files without an administrator. SPC starts a second copy of the program in an
  AppContainer without capabilities: no network, no writes, no reading of the person's files, and no
  console, as a console process could push keys into the console's input. The whole command runs in
  the worker; every call of the os module it makes goes to the parent (`os/relay`), which runs it
  with its own console, files and signals. Before the parent's isolation the worker may only make
  empty files and new folders; after it, it may write only into a reserved file or beneath a folder
  made for the outputs, the set Landlock allows on Linux. The parent enters its own isolation at the
  same point as a command without a worker; it lowers the parent to low integrity, so each folder
  made for the outputs carries a low integrity label, the counterpart of Landlock's grants; on FAT32
  and exFAT, which keep no labels, only the relay's rules hold the writes there. Files on such a
  drive have no access list either: every account's programs outside a sandbox can read and change
  them, whether a sandboxed one, the AppContainer worker included, can open them by itself is not
  yet checked on Windows, and the program names a folder or file made there in a warning, as on
  Unix. The parent opens only paths on local drives for the worker (no share, device or mapped
  drive, which its network would reach), lets it make only files of the kinds MnemoCode writes
  (.txt, .pdf, .png, .jpg, .jpeg, .age), and passes on to the console only text and the kinds of
  sequence the program writes: colours and styles, cursor moves, erasing, and the private screen
  (no OSC, which sets the clipboard and the title); a worker that stops with the private screen up
  has it cleared and left by the parent, so a phrase shown there does not stay. The program file
  must let ALL RESTRICTED APPLICATION PACKAGES read and run it, as Program Files does; elsewhere
  `icacls <mnemocode.exe> /grant *S-1-15-2-2:RX` on the file alone, as a grant on its folder would
  reach what is saved there.
- Linux and macOS run the command in its own process. Debug builds on Unix run it in a worker when
  `MNEMOCODE_TEST_WORKER=1`, so that the whole test suite passes through the relay too.

What secret-protection-core 0.5.0 offers and the program does not take (2026-12-22):

- **Protected thread stacks:** a command isolates its process between two of its questions, and the
  first thread would stay outside a thread made for the work. On Linux the start without swap
  (`restart_without_swap`) covers the stack and the heap together.
- **`lock_all_memory`:** rejected with L-MLOCKALL.

## Consequences

- The program's security rests on an exact pin of SPC (CORE-25); a new SPC version is a change of
  the program to review.
- Releases sign the macOS executables ad hoc with the hardened runtime, without `get-task-allow`, so
  that macOS confirms that no other program reads the memory; a build without it refuses secrets.
- On Windows the parent still sees what is typed and what is saved; the worker holds the secret work
  and every parser of what is read. A compromised worker can ask the parent to read any file of the
  person's, but after the isolation it can write only into the outputs made before it: those the
  person's answers name. A worker taken over before the isolation, through what it reads first (a
  picture's header, a folder's listing), decides when the isolation comes, can reserve files of those
  kinds and make new folders on any local drive the account may write, except the Startup folders
  (under %APPDATA% and %ProgramData%, and where the registry says they were moved), and no more than
  any command makes, and fills the files after the isolation: their names and contents can carry
  what it learned. The parent
  cannot tell an output the person named from one the worker chose. The worker can show any text on
  the console, a question of its own included.
