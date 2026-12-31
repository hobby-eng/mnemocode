# Shamir secret sharing (SSKR)

MnemoCode splits a phrase into shares with Shamir secret sharing. You choose how many shares to make (M) and how many different shares restore the phrase (N), for example any 2 of 3. Fewer than N shares are not enough to reconstruct the phrase. They still reveal the set identifier, group and member numbers, thresholds and phrase length. N is at least 2, and M is at most 16.

With 2 of 3 you can lose one share and still restore the phrase. One share alone cannot restore it; keep every share private as wallet recovery material.

The shares are written in SSKR (Sharded Secret Key Reconstruction), the open format from Blockchain Commons. Standard UR and Bytewords shares can be read by compatible SSKR programs. MnemoCode-specific forms are listed under [Share formats](#share-formats).

A BIP39 passphrase is not part of the phrase and is **not stored** in the shares.

## Creating shares

```bash
mnemocode encode --sskr --mode direct --ask-secrets \
  --threshold 2 --shares 3 --output ./shares.txt

# Restore privately: enter ./shares.txt at the share prompt.
mnemocode sskr-combine --ask-secrets
```

`--threshold` is N and `--shares` is M. Both need `--sskr`. The phrase is entered as in every `encode` command; see [Secret input styles](../README.md#secret-input-styles).

The shares are shown on the result screen. `--output NEW_FILE` also saves them, one share per line. The file holds **all shares**. An existing file is never replaced: when the name is taken, the shares are saved under a numbered name such as `shares_1.txt`, and MnemoCode says so. When a file cannot be saved on the private screen, for example because the disk is full, the shares are still shown, and MnemoCode offers to try again or to skip that file: a file named on the command line was made before the seed phrase was read, and no other name can be written.

| Option                   | Selects                                                                                                        |
| ------------------------ | -------------------------------------------------------------------------------------------------------------- |
| `--share-format FORMAT`  | How the shares are shown and saved (see [Share formats](#share-formats)); default `ur`                         |
| `--format 1\|2\|3\|4\|5` | With Seedshift, `--format` alone also shows the complete masked backup; direct mode never shows original codes |
| `--show-original words`  | Also shows the original wallet phrase as English words for visual checking                                     |
| `--show-masked-words`    | Also shows the English words after Seedshift; the original dates are still needed                              |

`sskr-split` splits a phrase as `encode --sskr` does, with two differences. Its `--format` selects the share format, as `--share-format` does there, so it cannot also show the complete backup; `sskr-export` reads `--format` the same way. The display options `--show-original` and `--show-masked-words` are not available; use `encode --sskr` for them. A text file saved with `--output` holds the shares in the share format, one per line.

The menu does not show the original words; from the command line, keep them apart from the shares. The original phrase is never shown as a second set of codes, and neither display choice adds it to exported share files. `--format` does not change the original words shown with `--show-original words`. Restoring shares without Seedshift also shows only the recovered English words, without an extra code block.

### Date masking before splitting

```bash
mnemocode encode --sskr --mode seedshift --ask-secrets \
  --share-format unicode --threshold 2 --shares 3 \
  --template business-it --card-layout qr \
  --cards-dir ./property-shares --pdf ./property-shares.pdf \
  --output ./property-shares.txt

# Enter ./property-shares.txt privately, then the same original dates.
mnemocode sskr-combine --mode seedshift --ask-secrets
```

With `--mode seedshift`, the phrase is first masked with the dates and then split. Give the same `--mode seedshift` and dates to `sskr-combine` to get the original phrase. The mode and the dates are not stored in the shares and are not printed on share cards: keep them yourself. Shares restored without them give the masked phrase, which passes its checksum too: `sskr-combine --ask-secrets` without `--mode` therefore asks whether Seedshift was used, and a command that cannot ask says with the phrase that no mode was given. The Original Seedshift (`--mode seedshift-legacy`) works the same way; its restore also asks for the last word that the split named to remember.

The split shows the fingerprint of the original phrase and that of the masked phrase, the encoded fingerprint. They do not reveal the phrase. On the private screen (`sskr-combine --ask-secrets --mode seedshift`, or Restore in the menu), complete shares show the encoded fingerprint again before the dates are asked for: if it is not the one you noted, a share is wrong, and you find out before typing the dates.

When a digit of a date is forgotten, type `?` in its place on the private screen (`sskr-combine --ask-secrets --mode seedshift`, or Restore in the menu), also when share codes hold `?`. MnemoCode then restores the masked phrase from the shares, asks for the wallet's fingerprint or one of its first receiving addresses, and searches the dates as `recover-date` does, for each phrase that the shares can give. Before the search it shows the whole work, share combinations times date combinations, and about how long it takes. `sskr-export --ask-secrets --mode seedshift`, which gives the shares back whole and takes the wallet from its options, searches such dates too. Dates read with `--dates-file` must be complete in the share commands.

### Shares as cross-stitch patterns

`stitch` with `--threshold` and `--shares`, or Embroidery in the menu's Encode with a set such as 2 of 3, makes one cross-stitch pattern per share, all from the same picture. The phrase is masked first, in the mode chosen, as `encode --sskr` does; a share's legend does not name the mode. `--pdf-dir NEW_FOLDER` saves `share-1-pattern.pdf`, `share-2-pattern.pdf` and so on, `--output` every share's legend line, one per line, and `--qr-dir` a QR image of each line.

```bash
mnemocode stitch --ask-secrets --picture ./photo.jpg --threshold 2 --shares 3 \
  --pdf-dir ./share-patterns --output ./share-legends.txt

# Restore privately from the folder of the patterns' PDFs.
mnemocode sskr-combine --share-file ./share-patterns --ask-secrets
```

`sskr-combine` reads the patterns' PDFs, a folder of them, their legend lines typed or from a file, or their QR images; Decode sends a share's pattern to the restore. Patterns kept in different places are named one after another, each with its own `--share-file`. A share holds 5 bytes more than the phrase, so its pattern needs a few more threads. [SeedStitch](SEEDSTITCH.md) defines the legend of a share.

## Share formats

| Format           | Text                                                     | Read by            |
| ---------------- | -------------------------------------------------------- | ------------------ |
| `ur`             | The standard short form, `ur:sskr/...`                   | every SSKR program |
| `words`          | Bytewords, the standard long form in words               | every SSKR program |
| `indexes`        | BIP39 word numbers from 1 to 2048, like `--format 2`     | MnemoCode          |
| `unicode`        | Unicode codes of BIP39 words, like `--format 3`          | MnemoCode          |
| `colors`         | Color codes in a fixed order, like `--format 5`          | MnemoCode          |
| `colors-unicode` | The same color codes as Unicode codes, like `--format 4` | MnemoCode          |

The last four write a share with the same signs as the form of an encoded phrase, so that shares look like the form chosen in Encode. When Seedshift was used, `sskr-combine` also shows the restored masked backup in that form before the original words. Without Seedshift it shows only the original English words. These formats are only other ways to write the same share, not encryption, and other SSKR programs do not read them.

Color codes may be separated by spaces or joined, with or without `#`. **Their order matters.** A share in colors has its own colors: they are not the colors of the phrase itself.

Share cards print a share in colors as its colors, and a share in Unicode codes as its codes, one code to a card; the colors of the cards of Unicode codes only decorate them, one color for each code. Separate cards add one decoy per share; sheets add enough to fill their rows. A QR code on the sheet holds the share alone, without the decoys. Shares in word numbers, Bytewords or as a `ur:sskr` code have no cards.

## Share QR images

`--qr-dir NEW_FOLDER` saves one complete share per PNG in every share format, without a card design or PDF. Encode with `--sskr`, Re-encode with shares, `sskr-split` and `sskr-export` accept it; `stitch` with `--shares` saves the QR images of the patterns' legend lines the same way. Files are named `share-1-qr.png`, `share-2-qr.png` and so on. Each PNG is read back and compared with that share before publication; a failed check offers another try on the private screen. All shares are in one folder: separate them for storage. Restore reads each image with `--share-qr PATH`.

## Share cards

Color shares (`colors`, `colors-unicode`) support every card template. Unicode shares support every template except the enclosure and tile materials, which have too few samples for the longest share. Each card prints one code.

Word-number, Bytewords and UR shares have no code cards. Keep their text, save standalone [QR images](#share-qr-images), or use `sskr-export --format` to rewrite existing shares in a printable form. Rewriting never creates a new share set.

Without `--format`, each share keeps its own form. Before asking for input, MnemoCode therefore checks the design in every printable form; the enclosure and tile materials require an explicit `--format colors` or `colors-unicode`. For example, print the UR shares created above as colors:

```bash
mnemocode sskr-export --share-file ./shares.txt --format colors \
  --cards-dir ./share-cards --card-layout collection --template business-it
```

`encode --sskr` accepts the same options, so one command can make and print the shares. The card options are described in [Cards and QR codes](../README.md#cards-and-qr-codes).

The page size decides what is printed, as for ordinary cards. `--card-layout` is needed only for a QR card.

| `--page-size`                | `--card-layout` | Printed for each share                                           | What counts as one share                         |
| ---------------------------- | --------------- | ---------------------------------------------------------------- | ------------------------------------------------ |
| `a6` (default), `a5` or `a4` | `collection`    | One collection sheet; `--card-qr` adds a QR code                 | The first codes on the sheet, or its QR code     |
| `business`                   | `individual`    | Numbered cards without a QR code, in a business card design only | The first cards of that share, in numbered order |
| any                          | `qr`            | One document with a QR code                                      | The QR code                                      |

The cards of a share end with a few random codes that belong to nothing, so that every row of a sheet is full. A share says how long it is, so the restore stops at its end: the extra codes may be typed or left out. The sheet for heirs says how many codes each share has. A QR code holds one share alone, without the extra codes, in the form its cards print: Unicode codes as they are, `colors-unicode` as such, and `colors` as color codes. No QR code holds several shares.

In Unicode codes, the cards of one code have one color, and different codes get colors that look as different as possible. The colors only decorate the cards; the printed codes are the share.

Each file or folder in `--cards-dir` holds one share: keep them in different places. In the folder of a share's separate cards, each file is named after its card's number alone, such as `01.pdf`. A file written with `--pdf` and a folder written with `--images-dir` hold **all** shares. Existing files and folders are never replaced: a taken file name is numbered before its ending, as `cards_1.pdf`, and a taken folder name as `cards-1`.

The reference printed on a share sheet shows the numbers of the set, the group and the share.

## Recovery

`sskr-combine` needs complete shares: the text of a share, its QR image, or the files of its cards or its pattern, which keep it; the codes typed from a single card of a share are not enough:

```bash
mnemocode sskr-combine --ask-secrets
# Type the shares, separated by semicolons, on the private screen.

mnemocode sskr-combine \
  --share-file ./first-share.txt \
  --share-file ./second-share.txt

mnemocode sskr-combine --share-file ./selected-shares.txt
mnemocode sskr-combine --share-qr ./first.png --share-qr ./second.png
```

`--share-file` and `--share-qr` may be repeated and used together. A text file holds shares one per line or separated by `;`; one `--share-file -` can read standard input. Raw `--share` values are refused: type shares on the private screen or read them from files/QR images. `--share-file` also takes the PDF, PNG or JPEG files of share cards, a pattern's PDF, a QR image or a folder, read with the folders inside it; the shares of one set found there are read together, and a single file of a share finds the rest of its set in its folder. Shares from different folders are counted together, so name each file or folder. A damaged share, in a folder or named itself, is named and left out where enough whole ones remain, and so is a share of which only some cards are there. Files in which MnemoCode finds nothing are counted in a note. `--share-qr` reads a PNG image only, and the QR codes in it; one that cannot be read there is not noticed, so count the shares; give a PDF of share cards or of a pattern with `--share-file`. The format of each share is found automatically, so formats can be mixed. Shares that another program made in several groups are accepted.

On the private screen, enter the path to a saved text file in the share field, or paste the shares themselves. The file may hold any sufficient subset, such as shares 1 and 3 of a 2-of-3 set. When replacing just one unreadable share, give that share or a file containing only that share.

With `--mode seedshift` and the dates, the restored masked backup is shown in the form of the first share: word numbers, Unicode codes or colors for shares written that way, words for shares in Bytewords or `ur`. The original seed phrase follows as English words. Without Seedshift, only the original English words are shown, without a second code block.

MnemoCode refuses a damaged share, two different shares with the same member number, shares from different sets and too few shares. A share given twice is used once, with a note, so its copy does not count towards the threshold. From the command line such a problem ends the command. On the private screen it is named by the place of the share among those typed, and the other answers are kept: a share that cannot be read is typed again alone, a share beyond the threshold that disagrees with the others can be left out or typed again, and more shares can be added to too few.

When nothing tells which share is wrong, such as two different shares with the same member number, or as many shares of one set as of another, they are named together, and you choose which to change or leave out.

When the shares restore nothing, or no phrase matches the wallet, MnemoCode asks what to change: a share, the dates, the wallet, whether the phrase was masked with Seedshift, or Stop.

The share library also checks the restored secret against a hash stored in the shares. The 16-bit number of a set only tells sets apart. It does not prove that a share is genuine. Shares whose groups each restore from one share, under a group threshold of 1, keep no such hash. The command line never writes them; a split into groups through the library (`split_groups`) or the browser (`splitGroups`) can, as SSKR allows a group of one share. Restored from such a group alone, made there or elsewhere, MnemoCode says that the phrase is not checked (a complete group of two or more shares of the same set checks it), because a changed share would restore another phrase: compare it with the wallet or a fingerprint you kept.

Every supplied member of a complete group is checked for consistency, including surplus members and groups. Members of an incomplete group cannot be checked against its polynomial; the CLI names them as unchecked. The written-backup check warns rather than claiming the entire backup was checked.

The [library's restore contracts](LIBRARY.md#share-engine-contracts) distinguish strict restoration from results with unchecked shares or repair elements.

### Damaged shares

Replace each unreadable element of a share with `?`, keeping its place: a word number, a four-digit Unicode code, a color code, a color Unicode code or pair, a Bytewords word, or a two-letter pair inside `ur:sskr/...`. In Color Unicode codes run together, each `?` stands for one code or for a whole color, and both kinds may be mixed in one share; marks that fit more than 256 ways are refused, so read more of those codes. `sskr-combine`, `sskr-export` and the backup check fill them in. Spaces are needed around a missing word number; fixed-width codes, Bytewords, which all have four letters, and UR pairs may stay joined. Do not remove the element. Any of the shares may have marks, up to 64 on one share, and a share may be given twice when two damaged copies of it are kept. A share's cross-stitch legend takes no `?`: one misread row of it is corrected, as in [any legend](SEEDSTITCH.md#a-row-read-wrong).

In colors, in the four-digit Unicode codes of words and in the four-digit codes of Color Unicode, written apart by spaces, commas, semicolons or `#` (in a list of shares, a semicolon separates the shares), a `?` inside a code stands for one digit, and the digits that can be read are used: `#B5?0??` misses three digits of a color, `4E?0` one digit of a word's code. A lone `?` stands for the whole color or code, and so does a code all of whose digits are `?`, such as `??????` or `????`; a `?` joined to a whole code, as in `?4E00` or `#?#1F9121`, is still one whole element. A code with a `?` keeps all its symbols, six for a color and four for a Unicode code, or the share is refused with the code's place.

The digits of a color are bits of the share, so the digits read become equations of their own: two unreadable digits leave 8 bits open instead of 24.

The digits of a Unicode code are not bits of its word number: such a code is unknown as a whole, and only a word whose code fits the digits read can fill it. One unreadable digit leaves about 2.5 of the 2,048 words on average, two digits about 19, three about 200. Where that shortens the search, the codes with the fewest fitting words are also tried word by word, those in the first codes of a share first, since they tell the member numbers: up to 64 combinations of words over all the shares, and a bounded amount of work, so that the assessment takes seconds at most.

The digits of a Color Unicode code are not bits of its color either, which is a quotient and a remainder of 6,400: a color with a code read in part is unknown as a whole, and only a color whose two codes fit the digits read can fill it, at most 16 for one unreadable digit.

Word numbers, Bytewords and `ur` take a `?` only for a whole element, and a share that marks one of their digits is refused with the code's place.

In codes run together a `?` stands for a whole code, so a digit is marked only in codes written apart; the screen shows Unicode and Color Unicode codes apart beside the joined text, and a refusal of joined codes with a `?` among them says so.

### How joint repair works

All the shares are repaired together, as one system of linear equations over GF(2) in the bits of the marked elements (`crates/mnemocode/src/sskr/joint.rs`):

- every share has a CRC32 checksum, a version and a length, and the zero filling after it, which stay linear through the mixing;
- all shares of a set carry the same identifier and thresholds, and each has its member number;
- every share beyond the threshold lies on the polynomial of the others: each of its bytes is a fixed GF(256) combination of theirs, and multiplying by a fixed constant is linear over GF(2).

Elimination solves this without trying any value. What it leaves open is decided by the 32-bit digest that the SSKR library keeps with the secret. Only a set of threshold 2 or more keeps one, so only such a set is repaired jointly. Marked shares of a set whose shares each restore it alone are not: its phrase is not restored from them, and written again (entry 6 of the menu or `sskr-export`) each is repaired alone, by its own checksum, as below. Each combination is checked with HMAC-SHA256 in Gray code order, about 2.5 to 4.5 µs a try depending on the computer, and every one that passes is read as ordinary shares and restored by the SSKR library itself, which checks everything once more.

Before the search, MnemoCode shows how many combinations are open, how long they take, which marked elements would close the most if read again, and how many more shares would likely settle the rest. A search expected to take up to 12 hours starts at once, about 2^34 combinations, with its progress shown and Ctrl+C to stop it; a longer one needs `--max-tries` or a yes on the private screen, up to 2^40 combinations in all, about a month. Only sets of one group are repaired, which is all that the command line writes; sets of several groups, which the library's `split_groups` and the browser's `splitGroups` write, are restored whole but not repaired.

### Search estimates

The table retains TypeScript reference examples; it is not a Rust performance measurement. It records examples for a 2-of-3 set: each share had the stated number of marks at random positions in its secret portion, and the search met the column's bound in at least 18 of 20 trials. Marks in the identifier or thresholds cost less because other shares repeat that metadata. Search columns assume about 2.5 µs per attempt; they are not a timing guarantee for every computer.

| Phrase   | Shares given | Form                           | Settled at once | Within a minute | Longer search |
| -------- | ------------ | ------------------------------ | --------------- | --------------- | ------------- |
| 12 words | 2            | Word numbers and Unicode codes | 2               | 4               | 4             |
| 12 words | 2            | Colors                         | 1               | 1               | 2             |
| 12 words | 2            | Bytewords and `ur`             | 3               | 5               | 6             |
| 12 words | 3            | Word numbers and Unicode codes | 4               | 6               | 6             |
| 12 words | 3            | Colors                         | 1               | 2               | 3             |
| 12 words | 3            | Bytewords and `ur`             | 6               | 8               | 9             |
| 24 words | 2            | Word numbers and Unicode codes | 2               | 4               | 4             |
| 24 words | 3            | Word numbers and Unicode codes | 5               | 8               | 9             |
| 24 words | 3            | Colors                         | 2               | 3               | 3             |
| 24 words | 3            | Bytewords and `ur`             | 8               | 11              | 12            |

Marks at the same places on every share are the worst case: three shares then settle about as many as two.

With only as many shares as the threshold, each checksum settles 32 bits of its own share and the digest the rest. Each share beyond the threshold adds as many equations as the secret has bits, 128 for 12 words and 256 for 24. A share that cannot be read at all is rebuilt from the others, except for its member number, which is then reported as a guess.

Every phrase that passes is listed with its fingerprint, and none is chosen. Each combination tried passes by chance with a probability of 2^-32, so a search of 2^32 combinations is expected to let about one wrong phrase through; the assessment says so when the expected number is not small. A wallet check (`--master-fingerprint`, `--coin-address` and the other recovery checks) keeps only the matching phrase. `--candidates-file` saves the phrases as an encrypted [candidate list](CANDIDATES.md) for the Discovery Scanner of the multi-chain wallet tools. A `?` at a wrong place, or a misread element without `?`, usually leaves no solution, and the shares are refused; unmarked errors are never corrected.

### Checking and rewriting repaired shares

After a repair, MnemoCode names each filled-in element, by share and place, so that the written copy can be corrected. A joint repair proves that the shares fit their checksums and the secret digest. A share repaired alone, as below, is checked only by its own checksum, even where its set keeps a digest. Neither proves that the wallet is the intended one, so check the wallet that comes back.

To write repaired shares down again without seeing the seed phrase, use entry 6 of the menu, or `mnemocode sskr-export --ask-secrets`, and enter the shares with their marks; each comes back in its own form, unless `--format` names another. With the threshold of shares, they are repaired together, and when more than one set of shares fits, each is shown with the fingerprint of the phrase it holds and none is saved; a wallet check keeps the right one.

With fewer shares, each is repaired from its own checks alone: up to two word numbers or Unicode codes, one color, or three Bytewords or UR pairs (often four) on a share are repaired outright, and when several shares fit, each is shown and none is saved.

A share that nothing settles, such as one that could not be read at all, is left out instead of being written down as a guess.

On paper, one share may span several lines. A share file may keep those lines as they are: as with a paste, lines that read as a share only together are joined again. Word numbers need separators; four-digit Unicode codes, six-digit RGB codes and Bytewords, four letters each, can be joined without spaces.

## Transport details for implementers

This section describes the transport for compatible implementations. A share is written in colors in five steps:

1. Turn the Bytewords text of the single-part UR into bytes. The last four bytes are its CRC32 checksum; the bytes before them are the CBOR.
2. Write the checksum first. After it come the version byte `A1`, one byte with the length of the CBOR, and the CBOR.
3. Mix every byte after the checksum: XOR byte number `i` (counting from 0 at the version byte) with the low byte of the CRC32 of the four checksum bytes followed by `i` as two bytes, high byte first.
4. Add zero bytes until the length can be divided by three.
5. Write every three bytes as one `#RRGGBB` code, in order.

The mixing removes the constant prefix of the unmodified representation. Checksums and first codes can still coincide; distinct starts are not guaranteed. This is only a change of appearance, not concealment from someone who knows the format: anyone can undo the mixing and check whether the text is a share. Reading takes the checksum from the front, undoes the mixing, checks the version, the length and the zero bytes, and builds the standard `ur` form again, whose CRC32 and CBOR structure are then checked.

A share whose CBOR byte string has a longer head than it needs (`58` and a length below 24) is still read. It is written again with the shortest head and a new CRC32, as the SSKR library takes it, so that it restores like the share written the usual way and counts as a copy of it.

Word numbers and Unicode codes are made the same way with the version byte `A2`, but the bytes are cut into pieces of 11 bits instead of 3 bytes, the last piece filled with zero bits, and each piece is written as the word number (1 to 2048) or the Unicode code of that BIP39 word, as `--format 2` and `--format 3` write a phrase. `colors-unicode` writes the colors of a share as `--format 4` writes the colors of a phrase. Because every form carries a version, a length and a checksum, a share is read in whatever form it is written.

## Test data

`vectors/sskr-v1.json` holds the test shares published by Blockchain Commons in [BCR-2020-011](https://github.com/BlockchainCommons/Research/blob/master/papers/bcr-2020-011-sskr.md): the secret, all eight shares in the `ur` form, five of them, enough to restore the secret, also in Bytewords, the numbers of shares needed, and sets that do and do not restore the secret. The color codes of the first share were calculated separately from the published bytes with Python `zlib.crc32`.

Five more test sets cover phrases of 12, 15, 18, 21 and 24 words. MnemoCode made them itself with fixed public random numbers, so they only show that nothing has changed. They are **not an independent check of the cryptography**. Real shares always use the random numbers of the operating system.

The tests check all 30 smallest sets of the published shares that restore the secret, every pair of each 2-of-3 test set, 16 of 16 shares, and the refused inputs listed above.
