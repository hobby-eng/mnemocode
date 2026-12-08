# Changelog

## Unreleased

### Repair words

- A backup in English words, word numbers or Unicode codes can carry 3 or 6 repair words after its codes (`encode --repair 3|6`; in the menu, a question after Seedshift). Decode puts a few wrong or unreadable codes right with them, without a search: with 3, one wrong code and one unreadable, or three unreadable; with 6, up to three wrong or six unreadable. It names the places it replaced and filled, and how many codes were left to check the result with. The codes before the repair words are the backup as it would be without them. [README](README.md#repair-words), [design](docs/design/architect/adr/0013-repair-words.md).
- Saved codes do not say whether they end with repair words: `decode --repair` names them, and the menu asks where the number of codes fits. An MNC2 record (`MNC2:<mode>:<form>:<words>+<repair words>:<codes>`) names them itself. Colors, shares, cards and patterns take none.
- The sheet for heirs names the repair words; the manual recovery guide has a helper without dependencies that uses them. The startup self-test checks them against vectors computed independently.
- In the WebAssembly files, `HeirPage.encodedSheet` takes the number of repair words as its last argument, a refusal of a number of repair words or of a form carries its code (`repair.count`, `repair.form`), `BackupFiles.add` refuses a name that is no text, `EncodedBackup.repairCodes` and `repairRecord` write them, `ReadBackup.repaired` with `repairReplaced`, `repairFilled`, `repairRead` and `repairMargin` reads them, and `checkBackup` takes their number as its last argument.

### Protection

- Every command that reads a secret isolates itself with secret-protection-core before the secret, and checks each protection as the system reports it: no core dumps, no other program reading its memory, no network, no new programs, no file changes outside the new folders and files made for its results, no signals to other processes, and on Linux and macOS nothing left open from the program that started it. A protection that does not hold stops the command before the secret, naming why. This replaces the program's own layer and closes what it left open: on Linux, typing into the terminal, signals and calls to other processes, and descriptors inherited from the launcher; on macOS, a profile that allowed by default.
- On Windows the work on the secret runs in a sandboxed process (an AppContainer) without network access, writes or access to your files; MnemoCode itself keeps the console and saves the results, only on local drives and only as .txt, .pdf, .png, .jpg, .jpeg or .age files, into folders made for them. A portable copy outside Program Files needs its program file allowed once: [Install and run](README.md#download-an-executable).
- On macOS a command started as the first program of a terminal session, as by tmux or `ssh -t host mnemocode`, runs in a copy of the program, which can give up the terminal; so does each task of the menu started that way, which offers them all. A copy that stops unexpectedly leaves no private screen behind, and the terminal gets its settings back.
- On macOS the program gives up its controlling terminal at start, and the executables are signed with the hardened runtime, without which macOS does not keep other programs out of its memory. A copy without it asks for no secret and says so before its first question, where it stopped only at the isolation, after it had made the folders for its results.
- Every secret an owner keeps is in secret-protection-core's buffers: bytes and text, the dates and word numbers a command keeps, which lay on the heap with their pages locked, and large ones such as a drawn page, a card document or an answer typed at length, which lay on the heap or in an ordinary work area. In the executables each has pages of its own, on Linux in the kernel's secret memory where it gives it, locked where the lock budget holds them and kept out of core dumps and child processes where the system allows; in the browser they stay on the WebAssembly heap, wiped. The library's readers wipe their working copies of what was typed where they end, also in a host without the zeroing allocator: phrases and codes in every form, shares and marked codes, word numbers, dates, records and keys. The working structures of a share's repair, and what the standard library grows inside one call, such as a lower-case copy longer than its text, are left to the zeroing allocator, which the executables and the WebAssembly file register. The working copies of word indexes that the library widens to check a phrase, and the indexes and joined labels a card's check reads, are wiped where they end without it too; a test with an allocator of its own finds a copy left unwiped and checks those paths. The zeroing allocator is that crate's too, and the library has no unsafe code left. A native host that forks keeps none of the buffers the library kept before the fork.
- secret-protection-core also closes the descriptors a launcher left open and reads the table back: one still open, or one whose state cannot be read, stops the command before the secret. On Windows it closes the handles a launcher made inheritable too; the check of what stays open after the isolation runs on Linux and macOS. It sets the memory cap on Linux and Windows as the command isolates itself, and the cap is now required. On macOS the isolation also checks that the controlling terminal was given up.
- The swap warning comes from secret-protection-core too: where the control group forbids the program to swap, it speaks of hibernation instead, which still writes memory to an unencrypted swap area.
- Just before it isolates itself, a command that may read a secret asks the system for a hold against going to sleep on its own, so that hibernation writes no image of its memory to a disk: on Linux a hold of logind, on macOS a power assertion, on Windows a power request. The report says "sleep hold taken", or why the system gave none, as on Linux outside a login session; it does not say the hold lasts: on Linux a Ctrl+C that comes as a signal, outside a question, can end it before the command has cleaned up. A sleep you start still goes ahead.
- On Linux and macOS the keys of every question come through secret-protection-core's hidden reading of the terminal: it reads the terminal's settings back after it switches them, drops what was typed before, and reads through checked copies of the standard streams. An ending signal puts the terminal back from its handler, before the program's own cleanup.
- A Ctrl+C typed just as a question opens cancels it, where it could be dropped with the keys typed before: on Linux and macOS secret-protection-core's hidden reading keeps it, and on Windows the keys typed before are read and dropped, and a Ctrl+C among them cancels; where they cannot all be read, the question is not asked.
- A terminal whose keys cannot be read, such as one whose input is set not to wait, ends the command with the reason and asks nothing again, where a list of choices said only "Cancelled.". On Windows a console that does not switch its echo off ends the question too, where its keys were read and shown.
- On Linux and macOS a command started from a shell that stops on a defect, an allocation past its memory cap or another abort leaves its private screen first, with what it showed, and gives the terminal its settings back. On Windows a defect does the same and gives the console back. The menu, after a command that a signal ended, clears only that command's screen, so its last message stays.
- On Linux and macOS a signal that ends or cancels the menu, or on macOS the first program of a terminal session, goes on to the command it runs, rather than leaving it to read the keys typed for the shell: TERM and HUP end both, the command leaving its private screen first; INT and QUIT cancel the command, and the menu asks again. An abort of the menu ends its command too, waits a second at most for it, and turns the echo back on.
- On Windows the sandboxed process cannot have a file or folder made in a Startup folder, whose items the next logon opens, nor keep more files made for its results than any command makes; the lists it sends are bounded too.
- On Windows what the sandboxed process writes to the console passes through secret-protection-core's filter of terminal output, in place of MnemoCode's own. It drops the sequences that could change the console, such as its title or the clipboard, and keeps one private screen for standard output and error where they share the console.
- An argument that is not Unicode text is refused by its place, and a start from a folder whose path is not Unicode text is refused too, where either became another name with U+FFFD in it. A home folder whose name is not Unicode text is no longer taken for `~`.
- A command that may read a secret stops before it where the system did not take the program's handlers of Ctrl+C and of the signals that end it, which clear the private screen and clean up, as an ending signal would then leave them behind. The start read them back, but went on when one was refused. It also takes back those signals where a launcher left them blocked, and on Windows turns Ctrl+C back on where a launcher left it off, and stops before the secret where either does not hold.
- A terminal that refuses the switch to the private screen ends the command before any secret is asked, where the command went on as if the screen were up; one that refuses the switch back ends it with that message and no summary, and the program writes the switch back once more as it ends; where the terminal refuses that too, the end says so after the message of a command that failed or was cancelled.
- On Windows a program that the system did not lower to low integrity stops before the secret. Where secret-protection-core cannot confirm the level for every thread, the program reads its own process token and stops unless it is low, and the protection report says the threads could not be read. Its sandboxed process must confirm low integrity whole, as before.
- On Windows a file or folder made for the results is told from another one made at its name since by its volume and file identifier, where its creation time could pass for it; one whose identity cannot be read is left in place and named, not removed, and an unused reserved file is removed through the handle held since it was made.
- The Seedshift's word indexes, the dates in calendar order and the shifts they give are wiped where they end on every way out, as are the dates and shifts a search of forgotten dates tries, the years, months, days and key of a date pattern, the dates a search walks and those that may stand for each pattern, the words a place of a search allows and the word indexes a phrase is made of from its entropy, whose vectors no longer grow and leave smaller copies behind; the line that names what a share's repair filled in is kept as secret text: in the library `derive_shifts` gives `Zeroizing<Vec<u16>>` and `Mode::effective_shifts` `Zeroizing<Vec<u32>>`, `RepairedElement::value` and `ShareRepairs::line` are `SecretText`, and such a line is the new `ReportLine::Filled`.
- The readers wipe more of their working copies: an age identity's key and its groups, a WIF's private key as Base58Check decodes it, the text of a QR code as it is decoded, the parts of a share file and the joins tried of a wrapped share, and the rows of a legend read before a refusal.

### Libraries

- Reed–Solomon codes come from reed-solomon-core 0.4.0: the repair words, and the correction of each block of a hidden QR record, which no longer uses code of MnemoCode's own. Hidden QR records read as before.
- The protections, and the safe display of the names, paths and messages that come from outside, come from secret-protection-core 0.4.1, which escapes more of what could change the terminal, as `\u{…}`.
- The text rules of cards read Unicode 18.0.0's properties and scripts, the version the normalization of phrases already used: a character new in Unicode 18 is taken on a card, where it was refused.
- An application that takes the Rust library by path or by Git must patch `bc-crypto` in its own root manifest, as [the library guide](docs/LIBRARY.md) now shows, or Cargo builds the crates.io one, a graph this repository does not check; the gate builds and runs such an application from its own lockfile.
- For Rust code that uses the libraries directly, three signatures changed. `wallet::coins::encodings::eip55` takes `&[u8; 20]`, an account of 20 bytes, where it took `&[u8]`, which past 32 bytes read beyond its hash; `WordCandidateSearch::new` refuses with `PlaceError::PlaceCount` a search its readers would not make, such as a place without a word. `candidates::ListError` has a new variant, `NoMemory`, for a list whose protected buffers the system does not give. `wallet::coins::encodings::checked_data` gives `Zeroizing<Vec<u8>>`, wiped where it ends, as it may be a private key. `WordSearch::UnknownWords` has a second field, the places, from 0, written as a mark (`?`, a prefix with `*` or words joined by `|`), which the search fills and names even where a mark allows one word: a match on `WordSearch::UnknownWords(places)` becomes `WordSearch::UnknownWords(places, marked)`, and a value made by hand passes its marked places, or `unknown_places_of(&places)` for what 0.2.0 named, the places with more than one word. `mnemocode_embroidery::held_in_text(text, records)` becomes `held_in_text(text, records, among_others)`: `false` reads as before, and `true`, for a file read among the others of a folder, takes a record only where it looks like a backup, so that the QR code of a link or a contact holds nothing.
- The libraries are at their latest releases, but for two: `rand_core` and `rand_chacha` stay at 0.9, which the SSKR engine's `bc-rand` 0.5.0 takes; and `wasm-bindgen` stays at 0.2.129: 0.2.130 builds the JavaScript glue around a table of references, a different interface between the page and the WebAssembly file, which the checks of the files and the pages have yet to take.

### Saving

- The files of a menu task go into a new folder made inside the folder chosen, `design-files` (`design-files-1` where that name is taken). On Linux it is the only folder open to writing once the seed phrase is asked: nothing that runs in MnemoCode can add or change a file anywhere else, such as a shell's start-up file or an autostart entry in the home folder, which would run later outside its protections. A task left before anything is saved may leave the folder empty, and MnemoCode names it.
- The Seedshift dates of a new backup are asked last in the menu, after where it is saved and just before the seed phrase, so that every other folder is closed to writing before they are typed. Shift+Tab at the seed phrase goes back to them. This holds for Encode, Embroidery, Split into shares, the new backup of Re-encode, and `--configure`.
- On the command line each output is made before the seed phrase is read: a file empty, private and held open, then written in place; a folder new. Missing folders above an output are made private as well, as every folder MnemoCode makes. No existing folder stays open to writing. A command that ends before it saves, refused or cancelled, can leave those empty and names them; a failed save on the private screen can be tried again or skipped, not saved under another name. The QR images of shares that go with a PDF (`--card-qr-png`) go into a new folder named after it, such as `shares-qr-codes`.
- A folder or file made for the results on a drive that keeps no private permissions, such as a FAT32 or exFAT stick or an external drive on macOS, is named in a warning before the seed phrase, on every system.
- A save that fails or is cancelled removes only what MnemoCode made, each while it is still the one made: a staged copy, on Windows through the handle it was made with, so that a file another program put at the name meanwhile is never removed in its place; a staging folder only while it is still the one made, and one that is not is left and named; and of a folder publication that fails, only what it moved in.

### Reading backups from files

- A card file whose metadata names its share set or its document in another form than MnemoCode writes is not taken for cards: that text was shown in the list of what a folder holds, where a crafted file could send the terminal escape sequences.
- The cards of all the files of a folder keep at most as many codes as one export writes; past that, a file counts as one that holds nothing MnemoCode reads.
- In the menu's Recover from printed cards, a QR code or a record chosen there keeps all its words: how many words cards hold is asked only once the choice turns out to be cards. The number was asked before the file was read and cut a QR code to that many words, which could give another phrase with a valid checksum.
- The repair of Shamir shares counts the combinations it would try, and holds them to its limit, in whole numbers: they were powers of two in floating point, whose precision Rust leaves unspecified, so a count of 2^40 could come out just under it and print with commas inside its fraction.
- A pattern's PDF with many unfinished entries of private data is read in time linear in its length, where it could take minutes.
- Decode and Re-encode without `--ask-secrets` refuse a set of shares, from a text, a folder or a pattern's PDF, as they refuse one share, which `sskr-combine` reads. They asked for the words of a seed phrase instead.
- A pattern made from a PNG turns it upright by its EXIF orientation, as it does a JPEG or a WebP: the orientation in a PNG's eXIf chunk was not read.
- A legend typed with DMC numbers is read with and without them alike: where each corrects a misread row to a different phrase, or either finds several, it is refused as ambiguous, where one correction was taken; the misread row is named only where both name it.
- In the Rust library, drawing a share's separate card where its QR code holds the share whole gives the sheet, as before, and now writes that sheet's codes into the file's metadata, where it wrote only the one card's code.

### Command line

- An on-or-off option given a value and then given again without one, as `--sskr yes --sskr`, is refused, as it is in the other order: the second one replaced the value, which was then not seen.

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
