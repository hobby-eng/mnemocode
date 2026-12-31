# Changelog

## Unreleased

### Protection

- On Windows a second Ctrl+C ends a command whose working process has stopped answering; the terminal comes back and what was made for the results is removed, or named where it stays.
- On Windows the program warns of a page file that is not encrypted. It cannot see BitLocker, so most computers get the warning; [Unencrypted swap](README.md#unencrypted-swap) says what to do. On macOS it warns where the system reports its swap unencrypted.
- On Linux, where swap is not encrypted, the menu and every command that reads a secret start again without swap, so none of their memory reaches it; where that cannot be done they warn as before. [Unencrypted swap](README.md#unencrypted-swap)
- A file or folder made for the results is open to your account only on Windows too, also a file you name on the command line. On macOS a folder whose access list would let others in is refused.
- The hidden copies a stopped save can leave are now named `.staging-` and 16 letters and digits.
- The menu no longer misses a request to end the program, such as TERM or a closed window, that comes right after a Ctrl+C.
- On Windows, too, every question reads its keys through secret-protection-core's hidden terminal reading.
- On Linux with systemd before 257, such as Ubuntu 24.04 and Debian 12, a command that may read a secret now keeps the system from going to sleep; 0.3.0 did so only with a later systemd.
- On Windows the program writes to the console as Unicode text and no longer changes the console's code pages.
- On Windows, too, the program asks for no secret while something else has a connection, a file or shared memory open in it.
- The names of files and folders are shown byte for byte: a part that is not Unicode text is written as `\x{ff}`.
- On Windows a link that leads from a local drive to a network share is refused, as the share itself is, and nothing is saved in a Startup folder that was moved elsewhere.
- A command that several signals ask to end ends with the exit status of the first.

### Recovery and cards

- Codes read from the files of printed cards need `--words`, and codes that agree with repair words at their end need `--repair` or `--words`. Before, one of 32 such backups was read whole and shown as another phrase with a valid checksum.
- The sheet for heirs leads a backup with repair words past the answer that cuts them off, and says of an unmasked phrase that its repair words are never typed into a wallet. Make the sheet again if you saved one with repair words.
- The sheet for heirs of a cross-stitch pattern names the answer to the question about Seedshift. The legend does not say which was used, and another answer gives another phrase with a valid checksum. Make the sheet again if you saved one for a pattern.
- Files of shares kept in different folders are restored together: a folder or an image that holds too few shares of a set is read and counted with the others given. A damaged share in a folder is named and left out.
- `sskr-combine --ask-secrets` without `--mode` asks whether Seedshift was used, since shares do not tell. Before, the masked phrase was shown as the wallet's. Without questions, the result says that no mode was given.
- A damaged share, or a share of which only one card was named, no longer stops a restore that has enough whole shares; it is named and left out. Of several files without a whole share each is named; the first one was refused without its name.
- Where marked Original Seedshift codes stand for two phrases, a search by the wallet shows the one the wallet matched. Before, both were offered.
- Decode compares the phrase of complete codes with the wallet given on the command line; it ignored the wallet.
- An unreadable or mistyped code is named by its place. The refusal used to speak of unknown English words.
- Codes of a 24-word phrase with its repair words are told to need `--repair` or `--words`; they were refused by their count.
- What the repair words replaced and filled is still shown once the result is cleared from the private screen.
- Original Seedshift shares restored with a last word that do not match the wallet given: the refusal says to check the last word too.
- Files of a folder that hold nothing MnemoCode reads are counted in a note.
- All readable QR codes of a picture of shares are read, also one in shade or beside a larger one. A picture of several different codes is refused where one backup is read; before, one of them was taken.
- The sheet for heirs of Shamir shares no longer sends an unclear digit of a date to a menu entry that refuses shares.
- Codes of fewer words than `--words` says are refused; they were read as a shorter phrase.
- A search of Original Seedshift codes marked with `?` by the wallet gives the phrase where two sets of codes stand for the same one.
- `--list-candidates` for Original Seedshift codes counts the phrases, not the sets of codes: a list of a few phrases was refused as one of hundreds. Marks that leave no phrase are said to leave none.
- The number of further shares that a joint repair names is said as likely, as it is an estimate.
- A byte order mark at the start of a BIP39 passphrase file is no longer part of the passphrase.
- `--card-qr-png` without a QR code on the sheets, and `--card-qr` with separate cards only, are refused; they left an empty file or did nothing. So is `--qr-text` without `--qr` or `--qr-dir`, which was ignored.
- `--page-size` with separate cards only, and `stitch --qr-hidden` without a QR code, are refused before anything is asked; so is `--last-word-file` for shares in a mode that takes no last word, which was ignored.
- Every command that saves refuses wrong options, a secret that no option names and a folder in the place of a file before it makes the new files; it left empty ones.
- The legend of a pattern typed with `?` is refused with how to type it: a row as well as it can be read.
- For a pattern, a damaged JPEG that gives no height in its header is refused; a small one could take gigabytes of memory.
- `qr-hide` and `qr-open` say where the file was saved, a folder that holds no backup is refused as one, and `--name=value` is refused by the option's name.
- Codes read without `--mode` get a line that says how they were read: another mode gives another phrase.
- A marked share of a set whose shares each restore it alone, repaired with a wallet, is refused with the true reason: it is repaired without the wallet.
- The title and the note of a pattern's chart no longer overlap on narrow pages, and `stitch` names the files saved after the last word to remember.

### Libraries

- `recovery::reading::BackupReading::unsaid_repair` and, in the browser, `ReadBackup.unsaidRepair(form)` tell of codes that end with repair words nobody named; `unsaidRepairMode(form)` gives the mode `repaired` needs. `repair::agreeing` gives their mode and number.
- `HeirRoute::decode_repaired` gives a program's own steps for a backup with repair words. `HeirRoute::read_pattern(mode, dates)` takes the mode, which its steps must name.
- `recovery::reading::BackupReading::codes` and `missing_codes` refuse codes of another number of words than given: `BackupError::WordsDiffer` (`core.encoded-backup.words-differ`), `MarkedError::WordsDiffer` (`core.missing-codes.words-differ`).
- `recovery::reading::ReadingError::Marked` (`core.backup-reading.codes-marked`) and `NotACode` (`core.backup-reading.not-a-code`) name a marked or mistyped code by its place. `BackupReading::forms` gives the form of codes that agree with repair words at their end.
- `recovery::marked_search::MissingCodesFound::matched` gives the phrase the wallet matched.
- `qr::read_all_png` gives what every QR code of a picture holds, its hidden record or else its text; `qr::read_one_png` and `read_png` refuse several different ones: `QrError::Several` (`cli.qr-input.several-codes`). In the browser `readQrPng`, `readHiddenQrPng` and `readBackupFile` refuse them too.
- A restore of shares refuses a last word that would pick nothing: `ShareFlowError::LastWord` for a mode that takes none (`core.re-encoding.last-word-not-taken`), `LastWordInSearch` beside dates with `?` (`sskr.share-unmasking.last-word-in-search`). `restoreShares` in the browser does the same; both ignored it.
- `mnemocode_embroidery::found::Item::short` and, in the browser, `FoundBackups.short(at)` tell a set of too few whole shares, which can be counted with others; `warning` tells of a damaged share left out of it.
- `text::displayable_os` shows a name the system gives, such as a path, as `text::displayable` shows a text.
- `PhraseError::NoMemory` (`core.words.no-memory`): the system gave no memory for a passphrase's normal form.
- `secret::SecretBytes::read_from(label, reader, most)` reads a secret of at most `most` bytes to its end, straight into locked buffers; `read_exact_from(label, reader, bytes)` reads one of a known size into a single buffer.
- `secret::with_scrubbed_stack(work)` runs `work` and then clears the stack it used, on every target. It replaces `secret::scrub_stack`.
- secret-protection-core 0.5.0 and reed-solomon-core 0.5.1, taken from their repositories by the tags of their releases. They replace the library's own store of wiped pages, its normal form of phrases and its arithmetic of SSKR shares.
- The libraries wipe their working copies of a share's letters and words, of codes compared or read with marks, of the colors and page images of cards and of a pattern's legend, also in a program that does not use the library's allocator. The packages that compress a PNG or PDF free their own buffers as they are; the allocator wipes those.
- wasm-bindgen 0.2.131, pdf-writer 0.16.0, zune-jpeg 0.5.19 and libc 0.2.192.

## 0.3.0

### Repair words

- A backup in English words, word numbers or Unicode codes can carry 3 or 6 repair words (`encode --repair 3|6`; in the menu, a question after Seedshift). With 3, Decode puts right one wrong code and one unreadable, or three unreadable; with 6, up to three wrong or six unreadable. [README](README.md#repair-words), [design](docs/design/architect/adr/0013-repair-words.md).
- `decode --repair` names the repair words of saved codes, and the menu asks where the number of codes fits. An MNC2 record (`MNC2:<mode>:<form>:<words>+<repair words>:<codes>`) names them itself.
- Repair words are not offered for the Original Seedshift, the color forms (Colors, Colors as text), Shamir shares or cross-stitch patterns; for the color forms and patterns they are planned for the next version ([roadmap](docs/ROADMAP.md)).
- The result shows the repair words apart from the codes, in English words and in the backup's form.
- Printed cards can be saved with repair words; they hold the backup's codes alone, and the screen says so.
- The sheet for heirs names the repair words, the manual recovery guide has a helper for them, and the self-test checks them against independent vectors.
- WebAssembly: `HeirPage.encodedSheet` and `checkBackup` take the number of repair words as their last argument; `EncodedBackup.repairCodes` and `repairRecord` write them; `ReadBackup.repaired` with `repairReplaced`, `repairFilled`, `repairRead` and `repairMargin` reads them; their refusals carry `repair.count` and `repair.form`; `BackupFiles.add` refuses a name that is not text.

### Protection

- Every command that reads a secret first isolates itself with secret-protection-core: no core dumps, no other program reading its memory, no network, no new programs, no file changes outside its new output folders, no signals to other processes. A protection that does not hold stops the command before the secret, with the reason.
- On Windows the secret is handled in a sandboxed process (an AppContainer) without network or file access; results are saved only on local drives, as .txt, .pdf, .png, .jpg, .jpeg or .age files. A portable copy outside Program Files needs its program file allowed once ([Install and run](README.md#download-an-executable)).
- On macOS a command started as the first program of a terminal session (tmux, `ssh -t host mnemocode`) runs in a copy that can give up the terminal; a copy that stops unexpectedly leaves no private screen behind.
- On macOS the program gives up its controlling terminal at start, and the executables are signed with the hardened runtime; a copy without it asks for no secret.
- Secrets live in secret-protection-core's buffers: locked pages, on Linux in the kernel's secret memory where it gives it, kept out of core dumps and child processes. The library wipes its working copies of phrases, codes, shares, word numbers, dates, records and keys, and has no unsafe code left.
- Descriptors and handles a launcher left open are closed and checked. The memory cap is set on Linux and Windows and is now required.
- Where the control group forbids swapping, the swap warning speaks of hibernation.
- A command that may read a secret keeps the system from going to sleep on its own: a logind hold on Linux, a power assertion on macOS, a power request on Windows.
- On Linux and macOS every question reads its keys through secret-protection-core's hidden terminal reading; an ending signal puts the terminal back.
- A Ctrl+C typed just as a question opens cancels it.
- A terminal whose keys cannot be read ends the command with the reason; on Windows so does a console that does not switch its echo off.
- A command that stops on a defect, its memory cap or an abort leaves its private screen and gives the terminal or console back.
- On Linux and macOS TERM and HUP end the menu and its command; INT and QUIT cancel the command, and the menu asks again.
- On Windows the sandboxed process fills its outputs only once the parent's isolation held, can have nothing made in a Startup folder, and what it makes is bounded.
- On Windows the sandboxed process's console output passes through secret-protection-core's terminal filter.
- An argument or a start folder that is not Unicode text is refused, and a home folder that is not is no longer taken for `~`.
- A command stops before the secret where its handlers of Ctrl+C and of ending signals are not taken; signals a launcher blocked, and Ctrl+C a launcher turned off on Windows, are turned back on.
- A terminal that refuses the private screen ends the command before any secret is asked; one that refuses the switch back is named at the end.
- On Windows the program stops before the secret unless it runs at low integrity.
- On Windows files and folders made for the results are told apart by volume and file identifier; one that cannot be identified is left and named.
- Seedshift's word indexes, dates and shifts, the state of date searches and the word indexes of a phrase are wiped on every way out. In the library `derive_shifts` gives `Zeroizing<Vec<u16>>`, `Mode::effective_shifts` gives `Zeroizing<Vec<u32>>`, `RepairedElement::value` and `ShareRepairs::line` are `SecretText`, and `ReportLine::Filled` is new.
- The readers wipe more of their working copies: age keys, WIF keys, QR text, share files, backup checks, legends, marked codes, card pages and their drawing, card documents and patterns made in memory, and share repairs. A picture's `Debug` prints its size without its pixels.
- A card's share reference and a legend's rows are split field by field, at most as many as they have.

### Libraries

- A phrase can be split into several Shamir groups: `sskr::split::split_groups` in the library, `SplitShares.splitGroups(phrase, groupThreshold, groups, format)` in the WebAssembly files, with `groups` a `Uint32Array` of at most 32 numbers. A group of one share under a group threshold of 1 restores without a digest check; `split`, `split_backup` and the command line keep a threshold of at least 2. The note kept with grouped shares names how many groups and shares are needed, and the full self-test checks a split into groups.
- Reed–Solomon codes come from reed-solomon-core 0.4.0.
- The protections and the safe display of outside text come from secret-protection-core 0.4.1.
- The text rules of cards use Unicode 18.0.0.
- An application that takes the Rust library by path or by Git must patch `bc-crypto` in its root manifest ([library guide](docs/LIBRARY.md)).
- Changed Rust interfaces:
  - `wallet::coins::encodings::eip55` takes `&[u8; 20]`.
  - `WordCandidateSearch::new` refuses with the new `PlaceError::NotASearch`; `Combinations::new` refuses a place without a word or longer than the list.
  - `candidates::ListError::NoMemory` and `candidates::admission::FileRefusal::NoMemory` are new.
  - `mnemocode_embroidery::chart` refuses with the new `ChartError::Fabric` a fabric no pattern is given for (`Fabric::offered`).
  - `recovery::places::inserted_place` gives `Option<usize>`; `entropy_of_words` gives `Result<SecretBytes, PhraseError>`.
  - `mnemocode_embroidery::picture::height_of` gives `Option<usize>`; `fabric::widths` refuses with `PictureError::NotAPicture`; `fabric::centimetre_range` and `fabric::sheet_for` give an `Option`.
  - `mnemocode_cards::pdf::PdfPages` refuses every write after a failed one, and refuses with the new `PdfError::PrivateTooLarge` private data longer than `pdf::piece::MOST_PRIVATE`, 1 MiB.
  - `mnemocode_cards::scene::Step`, `scene::Picture` and `printed::Kept` wipe on drop: take a field with `Option::take` or a clone. `printed::document_id` takes any slice of text.
  - In the WebAssembly files `BackupFiles.finish` refuses a root that is not text with `core.secret-value.text`.
  - `WordSearch::expected` and `expected_of` count places of no phrase's length; `checksum_fits` and `last_word_checksum_bits` take no such indexes.
  - `wallet::coins::encodings::checked_data` gives `Zeroizing<Vec<u8>>`.
  - `recovery::shares::flow::ShareRestoreOutcome::NoDigest` is new, for marked shares of a set without a digest; `recovery::shares::repair::repaired` writes each of them again alone.
  - `WordSearch::UnknownWords(places)` becomes `WordSearch::UnknownWords(places, marked)`; `unknown_places_of(&places)` gives what 0.2.0 named.
  - `mnemocode_embroidery::held_in_text(text, records)` becomes `held_in_text(text, records, among_others)`.
- The libraries are at their latest releases, except `rand_core` and `rand_chacha` at 0.9, which `bc-rand` 0.5.0 takes, and `wasm-bindgen` at 0.2.129.

### Saving

- The files of a menu task go into a new folder, `design-files` (`design-files-1` where that is taken), inside the folder chosen; on Linux and macOS it is the only folder open to writing once the seed phrase is asked. An empty one left behind is named.
- The Seedshift dates of a new backup are asked last, just before the seed phrase: in Encode, Embroidery, Split into shares, the new backup of Re-encode and `--configure`.
- On the command line every output is made private and empty before the seed phrase is read, then written in place; no existing folder stays open to writing, and outputs left unused are named. The QR images of shares beside a PDF (`--card-qr-png`) go into a new folder named after it, such as `shares-qr-codes`.
- An output on a drive without private permissions, such as FAT32, exFAT or an external drive on macOS, is named in a warning before the seed phrase.
- A failed or cancelled save removes only what MnemoCode made and still holds; what it cannot tell apart is left and named, never removed by its name or called empty.

### Reading backups from files

- A card file whose metadata names its share set or document in another form is not taken for cards.
- A folder whose cards hold more codes than one export writes is refused; in the browser `FoundBackups.incomplete` says so.
- Where the menu reads a backup On printed cards, the number of words is asked only once the chosen file turns out to be cards; a QR code or a pattern keeps all its words.
- With `--words`, a file read in place of another and codes typed in its place are read whole; with `--repair`, codes of another number of words are refused.
- A folder is refused before any file is read where it holds more than 1,024 files ending in .pdf, .png, .jpg or .jpeg, more than 1,024 folders, a folder of more than 65,536 entries, folders more than 6 levels down, or a file that cannot be read; Ctrl+C ends the look.
- A PNG or JPEG that holds no backup is refused as such, not as text that is not UTF-8.
- Marked shares of a set of threshold 1 are refused with `joint::NoFitKind::NoDigest` (`sskr.share-set.no-digest`); `sskr-export`, menu entry 6 and the browser's `Recovery.repairShares` still repair each alone by its checksum.
- The count of combinations of a share repair is exact.
- Shares with every element marked no longer run a share repair out of memory: it refuses them and asks for fewer marks.
- A pattern's PDF with many unfinished entries of private data is read in linear time.
- Decode and Re-encode without `--ask-secrets` refuse a set of shares, which `sskr-combine` reads.
- A pattern made from a PNG is turned upright by its EXIF orientation.
- A legend typed with DMC numbers reads the same with and without them; corrections that differ are refused as ambiguous.
- Drawing a share's separate card whose QR code holds the whole share writes the sheet's codes into its metadata.

### Command line

- Visual flaws in the menus are fixed.
- An on-or-off option given a value and then again without one, as `--sskr yes --sskr`, is refused.

## 0.2.0

MnemoCode is now written in Rust. Each system gets one executable with nothing else to install, and each page of the wallet tools gets a WebAssembly file. It reads every backup, record and share that 0.1.0 made, and writes the same ones but for two changes described below: a saved file holds the codes alone, and the Original Seedshift ends with a last word that passes the checksum. Commands, questions and messages stay as in 0.1.0, apart from the changes below.

### Cross-stitch patterns

- `stitch`, and Embroidery among the forms of the menu's Encode, hide a phrase in a cross-stitch pattern made from a picture in PNG, JPEG or WebP. The phrase is masked with dates, as MnemoCode Seedshift does, unless No Seedshift is chosen (`--mode direct`), as in Encode, and kept in the legend: in each row's symbol and in the last digits of its stitch count. The pattern is a PDF in DMC threads that looks like one bought from a designer: a cover with the picture stitched, the floss key on one page, and the chart in colour with its symbols on the sheet the pattern was fitted into. The menu asks for the fabric, Aida 11, 14, 16 or 18 or linen 28 stitched over one thread, and offers sizes from A6 to A2, each with the stitches of the picture in it and their centimetres, or a width in centimetres or stitches; `--fabric`, as `14` or `linen-28`, gives the fabric that the finished size and the skeins are given for. [SeedStitch](docs/SEEDSTITCH.md) describes the format. Like every new backup, a pattern can also save its legend line as text and as a QR code image, show the phrase after Seedshift on the screen and add the sheet for heirs. In every mode the legend holds a phrase of the same length and does not say which mode was used.
- A pattern can be split into Shamir shares (`--threshold`, `--shares`, or a set such as 2 of 3 in the menu): one pattern per share, all from the same picture, saved in a new folder (`--pdf-dir`) as `share-1-pattern.pdf` and so on, with every legend line in one text file (`--output`) and a QR code image of each (`--qr-dir`). Restore from shares reads any threshold of them, from a folder of their PDFs, each PDF, legend lines or QR images, and Decode sends a share's pattern there. Given a folder, it looks in the folders inside it too: a set found alone is taken and named, and several are listed to choose from. The sheet for heirs tells how.
- Decode reads a legend back, typed or from a file, asks whether Seedshift was used, and which, then the dates, and corrects one mistyped row, naming it where only that row explains the change. A legend of the usual form typed with the DMC numbers that its key prints reads too.
- A pattern too small or too plain for the legend's usual form uses the order of its rows as well (format 2): fewer threads hold the phrase, so a 24-word phrase fits 60 stitches across. Its legend line names each row's DMC number, as `15:407:38`. MnemoCode uses it only where the usual form cannot hold the phrase.
- Decode reads a pattern's PDF: the PDF keeps its legend line compressed in the floss key page's private data, which no viewer shows and which holds nothing the page does not print. The menu offers In a cross-stitch pattern among the places of the encoded phrase. A PDF another program saved again may lose it; then the legend is typed from the key.
- The self-test reads the format's example legend at every start; the full self-test also makes a pattern and reads its legend back.
- The WebAssembly files of the Deriver pages hold it too, as the `browser-embroidery` module: a pattern with or without Seedshift, the sizes the menu offers for a picture, its PDF for any of the fabrics, and its legend read back, typed or from the PDF; `StitchShares` makes the patterns of Shamir shares.

### Hidden QR records

- PDF and PNG exports can carry a hidden QR record (`--qr-hidden`): ordinary scanners show the printed contact or a chosen text (`--qr-text`), and MnemoCode reads back the exact backup codes or share. `qr-hide` wraps an existing record, `qr-open` extracts it unchanged, and the browser binding does both. [Hidden QR records](docs/HIDDEN_QR.md) describes the format and its limits.
- In the menu, a QR code with hidden data shows a QR scanner the business card printed on the cards, or, in a PNG file alone, one that MnemoCode invents.
- In the WebAssembly files, `CardPlan.qrPng`, `ShareCards.qrPng` and `CardExport.hiddenQrPng` give a sheet's QR code as printed.

### Wallet checks

- An address names its coin: the question "Which coin is the address for?" is gone, and `--coin-address` needs no `--coin`. An address is read as every coin whose form it has, and the paths of each are searched: `1…` as Bitcoin and Bitcoin Cash, `3…` as Bitcoin and Litecoin, `0x…` as Ethereum and Ethereum Classic. `--coin` only narrows it to one coin. An address of no coin is refused with the reason of a coin whose form it has, such as a wrong EIP-55 checksum.
- `--bitcoin-profile` is gone. A Bitcoin address's form names its path; a ypub or upub names BIP49 and a zpub or vpub BIP84; any other extended key form, a compressed public key or a WIF is looked for at BIP44, BIP49, BIP84 and BIP86.
- In the WebAssembly files, `WalletPlace`, `WalletEvidence.wif` and `WalletEvidence.accountKey` take no profiles; `WalletEvidence.coinAddress` with an empty coin reads the address as every coin, and `coins` names them.

### Install and run

- One executable each for Linux on x86-64 and ARM64, Windows on x86-64, and macOS on ARM64 and x86-64, and an archive of the WebAssembly files for the pages.
- The Linux executables need glibc 2.35 or later, which Ubuntu 22.04, Debian 12 and newer have. They do not run on musl systems such as Alpine.
- Cards draw their PNG and JPEG images themselves, so Poppler's `pdftocairo` is no longer needed. The program starts no other program, and the Protection line and the self-test no longer mention "no other programs".
- The npm package and the Node.js library are gone: the pages take the WebAssembly files instead. The Node.js permission model and the start-up check of the SSKR engine's files are gone too, since the engine is part of the program.

### Menu and help

- The README follows the order of the menu, with paired command examples and an index of the documentation. Each menu task and recovery choice shows its own explanation and a link to its section.
- Re-encode asks for the new backup before the old one: the new backup's dates first, then its outputs, which are checked and write-restricted before the old phrase is typed.
- The menu numbers the self-test 0, the command list s and Quit q, and asks where to save Encode's result as a checklist. The QR code is one question, after the cards: none, an ordinary one or one with hidden data, printed on the cards only, on them and saved as a PNG file too, or only in a PNG file. Every entry of a list fits one line.
- In a menu task, Shift+Tab goes back to the question before and Escape returns to the main menu; the keys are named under each question. At the seed phrase of Encode, Embroidery and Split, Shift+Tab goes back to the last question.
- Every new backup asks the same questions in the same order, whatever form it takes: Seedshift, its dates, the form's own questions, Shamir shares, the sheet for heirs, and last, just before the seed phrase, where to save it. An answer a form cannot take stays greyed with the reason. The menu no longer asks whether to show the original phrase or the phrase after Seedshift: the phrase is seen as it is typed, and a masked result always shows the phrase after Seedshift.
- The menu no longer asks for each file's name: after where to save, it asks once for a folder, the one MnemoCode started in unless another is typed, and each file takes its usual name, numbered where one is there already.
- A new backup asks whether to use Seedshift and which on one screen: MnemoCode Seedshift, Original Seedshift or No Seedshift. For a form that is always masked, No Seedshift stays greyed.
- The help of `--ask-secrets` says that standard error must be the terminal too, as its refusal does.
- A message about a saved file or folder names it by its full path, from the root, so that it can be found wherever the program was started. 0.1.0 named it as it was typed.
- On Windows the command a task of the menu shows is headed "The same as, in PowerShell:", since its quoting is PowerShell's.

### Original Seedshift

- Encode writes the Original Seedshift with a last word that passes the BIP39 checksum, so the backup is a valid phrase like that of every other mode, and shows the last word the shift gave, to remember. Decode, Re-encode and Restore from shares ask for that word: with it the phrase comes back exactly; without it, one or two phrases remain, each with its fingerprint. 0.1.0 wrote the last word as the shift left it, or replaced it with `--legacy-valid-last-word`, after which Decode listed up to 128 phrases.
- Codes whose last word fails the checksum, as the original Seedshift program and 0.1.0 wrote them, still decode exactly, and a 0.1.0 record named `seedshift-legacy-valid` reads as `seedshift-legacy`. The mode `seedshift-legacy-valid` and `--legacy-valid-last-word` of `encode`, `sskr-split` and `recover-word` are gone.
- The Original Seedshift can be split into shares, also as patterns, and gets the sheet for heirs and the check of the written backup. Its date search needs a wallet reference, as MnemoCode Seedshift's does.
- In the WebAssembly files, `EncodedBackup.encode` takes no `validLastWord`, `originalLastWord()` gives the word to remember in place of `lastWordChanged`, and `legacyLastWords` is gone; `ReadBackup.decode` and `Recovery.restoreShares` take the last word to remember.

### Reading backups from files

- Decode, Re-encode and Restore from shares read the files of printed cards, a PDF, PNG or JPEG, which keep the codes as named colour swatches in their design metadata (XMP), as design files do. They also read QR images and patterns' PDFs, and a whole folder with the folders inside it: every backup and set of shares found is listed with the kind of codes and the files, and one is chosen (Autodetect in the menu, `--find` on the command line). Cards of one backup in several files and the shares of one set are read together; a single share's file finds the rest of its set beside it.
- Codes that fail the checksum at the length given offer another seed phrase length on the same screen.
- The WebAssembly files read backups from the files a page is given (`files` module: `readBackupFile`, `BackupFiles`, `FoundBackups`, `backupFileMaxBytes`, `backupFolderMaxFiles`, `backupFolderMaxDepth`), as Decode reads a folder, with the `--format` name of the codes found (`form`).

### Limits and refusals

- Each answer, file and standard input has its own limit, which `--help` names, and a longer one is refused with that limit. A BIP39 passphrase may have 4 KiB. 0.1.0 read up to 1 MiB for each.
- A QR code image may have up to 2 megapixels, where 0.1.0 took 8. A 1920 × 1080 screenshot fits, and the QR images that MnemoCode saves are 720 px; crop a larger photo or page image to the code. An image of noise can still take seconds, and Ctrl+C acts only when the reading ends.
- Card text is drawn without ligatures, so a text that fit only thanks to a ligature may now be refused as too long. U+FFFF is refused, since the card font lacks it.
- A word of a host's instructions for heirs wider than the page, such as a long subtitle without a space, is refused. 0.1.0 drew it off the page. As in TS 0.1.1.
- Shares with a threshold of 1 keep no SSKR digest, so a set of them that disagrees is refused. 0.1.0 named one of them as the share that does not fit, which their agreement does not prove. As in TS 0.1.1.
- A file name typed again after an unreadable file, and the name of the next share's QR image, are read only from regular files. A named pipe without a writer is refused at once, where 0.1.0 waited for one and held Ctrl+C. As in TS 0.1.1.

### Output

- A missing parent folder of an output file is made before the seed phrase is read; in the menu's Encode, Embroidery and share split, the Seedshift dates are asked before it. Output paths are checked before the command's own options: of a wrong path and a wrong option, the path is named first, and a folder made for a refused command stays.
- On Linux with Landlock, a failed save may take another name only in the folders of its outputs.
- A taken file name is numbered with an underscore, as `shares_1.txt`; a taken folder keeps `-1`.
- `--output` saves the codes alone, without the `MNC1:<mode>:<format>:` header: Decode asks how they were masked, or takes `--mode`. Records with the header still read.
- The usual file names name nothing of MnemoCode: `card-designs.pdf`, `notes.txt`, `qr-code.png`, the folders `card-design-series` and `qr-codes`.
- `--card-qr` prints the QR code on the sheets only; `--card-qr-png` also saves it as a PNG image beside them, which 0.1.0 always did.
- If standard output does not take the result, as on a full disk, the command says so and ends with exit code 1. A closed pipe, as with `| head`, ends it as done.
- A line of a secret result that 0.1.0 wrote to standard error goes to standard output when standard error is a terminal and no private screen is open.

### Secrets

- A command with a secret result is refused on a terminal without a private screen. Files and pipes get the result as before.
- On Linux, a tracer attached to the process refuses secrets.
- Secrets live in types that wipe them, every freed block of memory is wiped, and the memory of a secret is kept out of swap where the system allows it. SECURITY.md describes the best-effort lock requests for retained secrets and the exceptions for rendered pages, search working state and temporary or third-party working copies.
- Secret WebAssembly calls scrub temporary working state, and freed allocations are wiped. Objects deliberately retained by the host keep their contents until the host frees or wipes them; the gates check the recorded entry and ownership paths.
- Random numbers come only from the operating system, or in a browser from `crypto.getRandomValues`.

### Same results, other bytes

- PDF files hold the same pages, text, positions and images. Their bytes differ, since another library writes them.
- PNG files other than page images have the same pixels. QR codes have the same payload, version and error-correction level; their mask may differ.
- Page images have the same size. Read cropped to the code, the QR code of each page holds the same payload, with pixels within a small tolerance of 0.1.0's.

### Builds and signatures

- The Linux and Windows executables and the WebAssembly files are built twice in a pinned container, and a byte that differs stops the release. The macOS executables are built on macOS runners, as Apple's SDK requires, and are checked but not rebuilt byte for byte.
- GitHub signs the build provenance of every release file, and the maintainer signs each release's `SHA256SUMS` with an OpenPGP key. [Releasing](docs/RELEASING.md) describes the steps.
- MnemoCode is licensed under the MIT license or the Apache License, Version 2.0, at your option. `THIRD_PARTY_NOTICES.md` carries the notices of every crate, font, map and image in a release.

## 0.1.0

The TypeScript version, now in its own repository, [mnemocode_typescript](https://github.com/hobby-eng/mnemocode_typescript): [its changelog](https://github.com/hobby-eng/mnemocode_typescript/blob/v0.1.0/CHANGELOG.md).
