# Security policy

This page explains what MnemoCode protects, what it cannot protect, and how to report a vulnerability. For backup and recovery steps, use the [README](README.md) or [command-line reference](docs/CLI.md).

## Reporting bugs and vulnerabilities

Report bugs and suspected vulnerabilities through [GitHub Issues](https://github.com/hobby-eng/mnemocode/issues/new/choose). Reports are visible to everyone who can access the repository.

Use a published test phrase or invented data. Never include a real phrase, BIP39 passphrase, private key, WIF, Shamir share, date, encoded record, QR code, card or wallet export, nor a cross-stitch pattern or its legend line, or a hidden-QR image. Include:

- the affected release or full commit SHA;
- the operating system and, for a source build, Rust version;
- exact steps using only test data;
- the expected result, actual result and security impact.

Feature requests use the same issue forms.

Security fixes are made in the current source and release. Installed copies do not update themselves. Check which version you run, replace affected installations, and retain what you need to read existing backups.

## Security model

MnemoCode is an offline command-line program and Rust library. Its own code opens no network connection and has no online service, telemetry, analytics or update check. Files are read through the operating system: an input named by a network path (`//host/…`, `\\host\…` or a `file:` link to another computer) is refused, but a network share mounted as a folder or a mapped drive looks local to the program, and a file there is read over that network. Output paths are not checked this way. Wallet comparisons are calculated locally, without contacting a wallet, node or block explorer.

Use a trusted computer disconnected from every network, preferably a freshly started read-only live system. Unplug the network cable and turn off wireless connections before entering secrets. Avoid cloud terminals and remote shells. Shut down the temporary system after saving the result. A firewall, virtual machine or container adds protection only to the extent that you trust and check its configuration.

### Command-line protections

Each menu task runs in a fresh process of the same executable. Before reading a secret, a command isolates itself with [secret-protection-core](https://github.com/hobby-eng/secret-protection-core) and checks each protection as the system reports it. Where a task's own answers name its outputs, the isolation waits for those answers and comes before the dates and the seed phrase; the Protection line says so. A protection the system cannot confirm stops the command before any secret, with the reason; `self-test` shows what holds on the computer.

| Platform | Protections required before a secret                                                                                                                                                                                                                                                                                                                                                                       |
| -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Linux    | No core dumps and a process that cannot be dumped; no tracer and no other program reading the memory; no new sockets or io_uring; no file changes except beneath the new output folders (Landlock); file locks and `sendmsg` refused; signals only to the process itself; no new programs; only terminal ioctls; nothing open beyond the standard streams and the program's own outputs; a data-memory cap |
| macOS    | No core dumps; no debugger and no other program reading the memory, which macOS confirms only for an executable signed with the hardened runtime; a sandbox that denies by default, without network and with writes only beneath the new output folders; no controlling terminal, so nothing can be typed into the terminal                                                                                |
| Windows  | No other program reading the memory; DLLs only from the system and signed by Microsoft; no dynamic code; no new programs; a job that limits processes, the clipboard and other windows, with a memory cap. The work on the secret runs in a second process in an AppContainer without capabilities: no network, no writes, no access to the person's files and no console                                  |

On Windows the program itself keeps the console and saves the results, and lets the sandboxed process write only into the files and folders made for its outputs before the secret. Linux and macOS run the command in its own process. A program run inside a container or a sandbox whose user owns its namespace, such as Flatpak, toolbox or distrobox, cannot confirm that no other program of the account reads its memory, and asks for no secret there.

On Linux with Landlock and on macOS, the outputs are made and every other folder is closed to writing before the seed phrase is read. A right to write beneath a folder would also let code in the process add or change any file below it, such as a shell's start-up file or an autostart entry in the home folder, which would run later outside these protections; so no existing folder stays open. The files of a menu task go into a new folder made inside the folder chosen, `design-files`, the only one open to writing. A command line's outputs are made then: each file empty, private and held open, and written through that descriptor; each output folder new. In the menu's Encode, Embroidery and share split, and for Re-encode's new backup, the output settings come before the Seedshift dates, and file writes close before the dates are typed. Going back from the dates or the seed phrase to these settings keeps the folders closed: a different folder for the files is refused. A failed save can choose another name only within the new folder; a reserved file can only be saved again. A command that ends before saving can leave its new folder or its reserved files empty, as no right to remove them stays; MnemoCode names them. Re-encode asks for the replacement's destinations before the old backup; `recover-word` asks where a candidate list would go before the search. Missing parent folders can remain after cancellation.

What no program closes from inside: an administrator or root, who can read any process; what ran before the isolation, as descriptors opened then, including the terminal, remain usable and are checked by number; the computer around the program, its firmware, terminal and screen; and a granted output folder, which the account's other programs can read like any of its folders. On Windows the program still sees what is typed and what is saved, and a compromised sandboxed process could ask it to read any of the person's files; after the isolation the program's relay grants its requests to write only for the outputs made before it, which are those the person's answers name. The isolated program itself runs at low integrity, which keeps it from writing into anything of a higher level, the account's files among them; what is labelled low, such as the folders made for the results and `LocalLow`, stays writable to it as its access list allows. One taken over before the isolation, through the picture's header or a folder's listing that it reads first, decides when the isolation comes, can reserve files of the kinds MnemoCode writes and make new folders on any local drive the account may write, but not in the Startup folders under `%APPDATA%` and `%ProgramData%`, whose items the next logon opens (where they are, or would be made; one that the person, a policy or an administrator moved elsewhere is not known), and no more than any command makes; it can fill those files after the isolation, and their names and contents can carry what it learned to a synced folder. Its console output keeps only text and the kinds of sequence MnemoCode writes (colours and styles, cursor moves, erasing, the private screen), so it can still show a question of its own; if it stops with the private screen up, the program clears and leaves it. On Windows the folders made for the results carry a low integrity label, so that the isolated parent may make its files there: other low integrity programs of the account may change what is saved there. On FAT32 and exFAT drives, which keep no labels, integrity levels do not apply, and only the program's own rules keep the parent's writes to those folders. Files saved there, as on most USB sticks, have no access list at all: every program of every account on the computer that runs outside a sandbox can read and change them, and whether a sandboxed one, MnemoCode's isolated worker included, can open them by itself has not yet been checked on Windows. The program names a folder or file it made there in a warning before the seed phrase; save to an NTFS drive when that matters. The parent opens only paths on local drives for the worker; a network drive mapped to a letter is refused, and a link on a local drive that points to a share is not. On macOS and Linux reading a file by name can still reach the network where the system mounts shares on demand (macOS's /net, autofs, gvfs). A worker that stops answering ends only with its window, as Ctrl+C reaches it when it asks. On Windows the parent closes the handles that the program starting MnemoCode made inheritable, at its start, and the report names any it could not close, but does not yet check what stays open after its isolation, as it does on Linux and macOS; the worker inherits none of them. “Offline” describes the program's behaviour; restrictions against a compromised process depend on the operating system and version. [Platform design](docs/design/platform/protections.md) and [the decision](docs/design/architect/adr/0014-secret-protection-core.md) record the details.

### Library and browser hosts

The library inherits its host's file, process and network permissions. It creates no iframe, Worker, Content Security Policy or sandbox of its own. A browser's `connect-src 'none'` policy can block ordinary network requests, but other code in the same application can still read values. Review the final application and its protections as well as MnemoCode.

The command-line executable and WebAssembly binding register a zeroing allocator. A native library host must register it itself to wipe general freed allocations; the library does not replace its host's allocator. Secret owner types still wipe their own buffers on drop. [The library guide](docs/LIBRARY.md#secret-ownership) describes the host's obligations.

## Secret lifecycle and local boundaries

### Input, screens and memory

Use [`--ask-secrets`](README.md#secret-input-styles) or the [menu](README.md#menu) for real recovery material. The private screen shows input and results for checking, then clears them when you leave it. The main screen keeps only a summary of saved paths and warnings. Anyone watching the private screen can read the secrets; a logging or compromised terminal can retain them.

MnemoCode does not collect, transmit or log your phrase. Secret owner types wipe their buffers on drop, including ordinary error and cancellation paths. The executable's allocator wipes freed blocks. Secret bytes lie in secret-protection-core's buffers: each in pages of its own, on Linux the kernel's secret memory where it gives it, kept out of child processes. On Linux each buffer is kept out of core dumps; on Windows up to 512 buffers at a time are kept out of its crash reports; on macOS no call keeps a page out of a core dump, and the isolation turns core dumps off for the whole process. Secret buffers reserve fixed capacity and request page locks before being filled: `mlock` on Linux and macOS, `VirtualLock` on Windows. Word-index owners, retained command dates, card-code text and arrays, and the retained embroidery legend and row order also request locks; a vector handed to an owner is moved into its pages and wiped, so its earlier preparation is not covered, and cloning locks before copying. The terminal editor grows by replacing small protected owners rather than reserving the entire input limit in advance. Locks are best effort; a refused lock is told in a warning after the command. Rendered pages take pages of their own too, locked only while the lock budget holds them. Temporary stack copies and drawing buffers are not all locked. Search working state, such as the date patterns of `recover-date` and the vectors of a share repair, is wiped on release but not locked. Working copies inside third-party libraries are not covered by a promise of complete erasure. A step's working copy may remain until that memory is reused; forced process termination does not run Rust destructors. On Linux and macOS an abort, as after a defect, an allocation past the memory cap or an overflowed stack, leaves the private screen and gives the terminal back from its handler before the process ends. On Windows a defect does the same from the panic hook and gives the console its code pages and modes back; an allocation past the cap or an overflowed stack ends the program at once. A command killed outright (SIGKILL, the out-of-memory killer) cleans up nothing: the program that started it, the menu or on macOS the first program of the session, clears and leaves its screen afterwards, and on Windows the parent does so for its worker.

WebAssembly has no page-locking API. Rust owners and freed allocations can be wiped, and secret binding calls scrub their working stack. A host must still release objects it retains. JavaScript strings, DOM values and copies made by the browser cannot be guaranteed erased. Screenshots, clipboard history, accessibility tools, extensions and malware remain outside MnemoCode's control.

### Swap, hibernation and synchronized folders

On Linux, MnemoCode warns if swap is unencrypted or cannot be assessed. It recognizes dm-crypt, including beneath LVM, and zram without a backing device as safe swap configurations. Unlocked secret bytes may reach disk. Use encrypted swap or none. Hibernation can also write memory to disk; MnemoCode cannot prevent it.

MnemoCode warns for usual Dropbox, OneDrive, Google Drive, iCloud Drive, Yandex Disk, Nextcloud, MEGA and pCloud folder names. This is not complete synchronization detection. Use a local destination whose permissions, backups and synchronization you control.

### Exported files

Records, QR codes, PDFs, images, shares, dates, printed cards, cross-stitch patterns and their legend lines can help recover a wallet. Treat each as secret recovery material even if it is insufficient on its own. A file can hold more than its page shows: the PDF, PNG and JPEG files of cards keep their codes in their design metadata (XMP), and a pattern's PDF keeps its legend line where no viewer shows it.

On Linux and macOS files and folders are created with permissions for your account only, where the filesystem supports Unix permissions. Windows uses the destination folder's permissions; FAT and exFAT keep neither those Unix permissions nor Windows access lists, and macOS by default mounts external drives so that every account counts as the owner; a folder or file made on such a drive for the results is named in a warning before the seed phrase. On macOS a file can also take an access list from its folder that lets other accounts in: a folder made for the results is named in the warning then, a reserved file is not. Completed files are published without replacing existing names. On filesystems without hard links the completed file is moved in by a rename that refuses a taken name, where the system offers one; elsewhere an empty file reserves the name, and the move takes it, or a failed move removes it, only while it is still that file: a program that swaps the name in between is not seen. A save that fails or is cancelled removes from a folder made for the results only what MnemoCode made there. "Still that file" is judged by its device and inode on Unix and by its volume and file identifier on Windows, read from the file without following a link; one whose identity could not be read is left in place and named. Each is recorded for its cleanup only once made, with the identity its handle gives. On Windows an unused reserved file and a staged copy are removed through the handle held since they were made, so a file another program put at the name meanwhile is never removed in its place; on Unix they, and on both systems folders, are removed by name once checked, and a folder publication that fails removes only what it moved in. A file named on the command line is reserved before the seed phrase is read and written in place, so an interruption can leave part of it at its name.

Folder publication reserves a new directory, then moves completed children into it. This is not atomic: forced termination or power loss can leave an empty or partial destination. These precautions do not isolate exports from malicious processes running as the same user.

Ctrl+C cleans up temporary export folders. Other termination or power loss can leave a hidden folder beside the output:

- `.mnemocode-export-…`
- `.mnemocode-images-…`
- `.mnemocode-pattern-…`
- `.qr-codes-…`
- `.card-collection-…`
- `.sskr-cards-…`

These folders may contain a complete private copy; remove any abandoned ones. You remain responsible for destination permissions, snapshots, backups, cloud copies and removable media.

### Image rendering

PDFs, PNGs and JPEGs are drawn by MnemoCode itself. No external image converter receives a card. Export files are staged beside the destination, rather than in the system temporary folder. Generated QR matrices and PNGs are decoded and compared with their expected content before use; this does not certify a later printed or photographed copy.

### Share-engine integrity

The SSKR engine is compiled into the executable from the sources recorded in `vendor/*/UPSTREAM.json`, with the local crypto shim in `shims/bc-crypto`. There is no separate engine file or runtime hash check to install. Verify the executable against the signed release `SHA256SUMS` before running it. Pinned sources and checksums establish identity, not freedom from defects. Share randomness comes from the operating system, or `crypto.getRandomValues` through the WebAssembly adapter.

## Cryptographic and recovery limits

- Another representation, a QR code, a hidden QR record or a cross-stitch legend is not encryption: their formats are public.
- Date masking can be reversed by anyone who knows or guesses the dates. Memorable dates are easy to guess; they do not replace authenticated, memory-hard encryption or a strong BIP39 passphrase.
- A valid BIP39 checksum does not identify your wallet. Compare recovered material with a known wallet reference, using the original network, address type, account, branch, index and passphrase.
- An address match checks the selected wallet location. MnemoCode does not discover accounts, read balances or send transactions. Verify recovered addresses in maintained wallet software before using funds.
- Any N distinct shares of an N-of-M set restore the phrase. Store shares separately. A BIP39 passphrase is not included in them.
- Repair words are as secret as the codes: any as many codes as the phrase has words, repair words included, give the phrase back. Beyond their reach they may give another seed phrase; they do not prove the mode or the number of words a backup was made with.

## Residual risks and assurance

A compromised operating system, dependency, terminal, build computer, package source, firmware or physical environment can defeat these protections. Pinned versions and hashes help reproduce builds; they do not establish trust by themselves. Where possible, verify a release's origin and checksums on another computer before entering secrets.

The project has automated tests and dated audit records. It has not had an independent security audit by cryptography specialists. The Rust SSKR library describes itself as under community review; the external audit of the C implementation does not cover it. The [architecture](docs/ARCHITECTURE.md) and [audit records](docs/audits/README.md) describe the evidence and its limits.
