# WebAssembly API reference

What a page can call in MnemoCode's WebAssembly files, by module, each with its signature and what it does. A refusal is thrown as an error with a read-only `code`. The key-derivation pages take every module, the discovery-scanner page only `candidates`. How a page uses them: [the library guide](LIBRARY.md#browser-modules-and-features).

Written by `cargo xtask wasm reference` from the built files, and checked by `cargo xtask wasm verify`: do not edit it by hand.

## phrase

Encode a phrase into a backup, read a backup back, and look up seed words.

### `EncodedBackup`

A seed phrase encoded as a backup: its codes and its record, which hold the phrase masked or in another form, and both fingerprints.

```ts
codes(): string;
```

The codes, as the form writes them.

```ts
static encode(phrase: any, dates: any, form: any, mode: any): EncodedBackup;
```

`phrase` encoded in `form` (its name, as `--format` takes it) with `mode` and `dates`, the dates typed as a line of them (undefined: none); the Original Seedshift's codes end with a last word that keeps the checksum.

```ts
encodedFingerprint(): string | undefined;
```

The master fingerprint of the codes read as a phrase.

```ts
originalLastWord(): string | undefined;
```

The Original Seedshift's own last word, which Decode asks for to give the phrase back exactly; undefined in any other mode.

```ts
record(): string;
```

The MNC1 record, which names the mode and the form.

```ts
repairCodes(repair: number): string;
```

The codes followed by `repair` repair words (3 or 6), apart: for the modes direct and seedshift and the forms english, indexes and unicode.

```ts
repairRecord(repair: number): string;
```

The MNC2 record of the codes and `repair` repair words, which names the mode, the form, the words and the repair words.

```ts
readonly originalFingerprint: string;
```

The master fingerprint of the original phrase, with an empty BIP39 passphrase.

### `likelyForm`

```ts
function likelyForm(codes: any): string;
```

The form that typed `codes` most likely is, by its name; refused for codes that are not text.

### `masterFingerprint`

```ts
function masterFingerprint(phrase: any, passphrase: any): string;
```

The master fingerprint of `phrase` with the BIP39 `passphrase` (undefined: empty), eight hexadecimal digits.

### `selfCheckPhrase`

```ts
function selfCheckPhrase(full: boolean): void;
```

The phrase part's known answers: the startup cases, or with `full` every case.

### `WordRow`

A row of the word table.

```ts
readonly english: string;
```

The English word.

```ts
readonly index: number;
```

The word number, from 1.

```ts
readonly unicodeHex: string;
```

The Unicode code.

### `RecoverySet`

The files of the recovery set: the word lists and the guide for reading a backup by hand.

```ts
bytes(at: number): Uint8Array | undefined;
```

The bytes of the file at `at`; none past the last.

```ts
name(at: number): string | undefined;
```

The name of the file at `at`; none past the last.

```ts
constructor();
```

The set.

```ts
readonly count: number;
```

How many files it holds.

### `TypedHint`

What shows below a line being typed, and what Tab adds to it.

```ts
readonly letters: string;
```

The letters that Tab adds.

```ts
readonly said: string | undefined;
```

How many words begin with them, or that none does, as a person reads it.

```ts
readonly wordEnds: boolean;
```

Whether one word is left, so that the word ends and a space follows.

```ts
readonly words: string[];
```

The words that begin with the letters typed, in list order.

### `wordLookup`

```ts
function wordLookup(kind: any, value: any): WordRow;
```

The row of `value`, read as `kind` says: word, index or unicode.

### `wordTable`

```ts
function wordTable(format: string): string;
```

The numbered list in `format`, as `table --format` names it.

### `wordHint`

```ts
function wordHint(line: any, codes: boolean): TypedHint;
```

The hint below `line`, the text before the cursor, of a seed phrase; with `codes`, of codes in any form, which have words only where the line so far is English words.

## wallet

Check that a phrase gives a wallet: a fingerprint, an address or a key.

### `WalletEvidence`

The evidence of a wallet, checked when it was made.

```ts
static accountKey(text: string, network_name: string, account: number): WalletEvidence;
```

An account's extended public key at `account`, under the address profile its SLIP-132 form names, or every profile for an xpub or a tpub.

```ts
static bitcoinAddress(text: string, place: WalletPlace): WalletEvidence;
```

A Bitcoin address at `place`, under the address profile its type names.

```ts
check(phrase: any, passphrase: any): WalletCheck;
```

The evidence compared with the keys of `phrase` and its BIP39 `passphrase` (undefined: empty).

```ts
static coinAddress(coin: string, text: string, account: number, branch: number, index: number, count: number): WalletEvidence;
```

An address at its place: of the coin named `coin`, or with `coin` empty, of every coin of this build whose form it has, each on its own paths.

```ts
static masterFingerprint(text: string): WalletEvidence;
```

A master fingerprint, eight hexadecimal digits.

```ts
static masterKey(text: string, network_name: string): WalletEvidence;
```

A master extended public key of `network`, which every coin shares.

```ts
static publicKey(text: string, place: WalletPlace): WalletEvidence;
```

A compressed public key at `place`, under every address profile.

```ts
recovery(passphrase: any): Recovery;
```

The searches of recovery compared with this wallet and its BIP39 `passphrase` (undefined: empty).

```ts
static wif(key: any, network_name: any, account: number, branch: number, index: number, count: number): WalletEvidence;
```

The key of a WIF, a private key, under every address profile: only its public key is kept.

```ts
readonly coins: string[];
```

The ids of the coins an address was read as, in the order of [`walletCoins`]; empty for other evidence.

### `WalletCheck`

What a comparison found.

```ts
readonly derived: string | undefined;
```

What the matching key gives, as the evidence writes it; undefined where nothing matched.

```ts
readonly matched: boolean;
```

Whether the wallet matched.

```ts
readonly path: string | undefined;
```

The path of the key, m for the master key.

```ts
readonly warning: string | undefined;
```

What the match is worth, for a fingerprint.

### `walletCoins`

```ts
function walletCoins(): string[];
```

The ids of the coins this build holds.

### `selfCheckWallet`

```ts
function selfCheckWallet(full: boolean): void;
```

The wallet part's known answers: the startup cases, or with `full` every case.

## coin-bitcoin

The Bitcoin address types and paths that a wallet check takes.

### `WalletPlace`

Where a Bitcoin key is looked for: the network, the place of the first key and how many addresses from it are compared, checked when it is made.

```ts
constructor(network_name: string, account: number, branch: number, index: number, count: number);
```

The place on `network`, from `account`, `branch` and `index`, compared with `count` addresses (NaN: the scan's default).

```ts
readonly network: string;
```

Its network, by name.

## qr

Write and read QR images, plain or with a hidden record.

### `QrMatrix`

The modules of a QR symbol, without its quiet zone, which a page draws itself.

```ts
isDark(row: number, column: number): boolean;
```

Whether the module at `row` and `column`, each a whole number from 0, is dark: never one outside the matrix.

```ts
static of(payload: any): QrMatrix;
```

The matrix of `payload` at level M, read back before it is given out.

```ts
readonly size: number;
```

The modules on a side.

### `qrPng`

```ts
function qrPng(payload: any): Uint8Array;
```

The PNG image of `payload`, 720 pixels with the quiet zone of four modules, read back first.

### `readQrPng`

```ts
function readQrPng(bytes: Uint8Array | number[]): string;
```

The text of the QR code in the PNG file `bytes`, admitted and read as the library reads it; several codes of different texts are refused (`cli.qr-input.several-codes`).

### `hiddenQrPng`

```ts
function hiddenQrPng(visible: any, record: any): Uint8Array;
```

A PNG with visible text for ordinary scanners and an exact hidden UTF-8 record.

### `readHiddenQrPng`

```ts
function readHiddenQrPng(bytes: Uint8Array | number[]): string;
```

A hidden record from a PNG, refused when its format or check is invalid.

### `selfCheckQr`

```ts
function selfCheckQr(full: boolean): void;
```

The QR part's known answers: the startup cases, or with `full` every case.

## sskr

Split a phrase into Shamir shares, restore it, and rewrite or check a share.

### `SplitShares`

The shares of one split, each written in one form, in member order.

```ts
keepingNote(packaging: any): string;
```

The note the shares are kept with, saved as `packaging` ("file", "folder", "files", "folders" or "pages").

```ts
originalLastWord(): string | undefined;
```

With the Original Seedshift, the English word the page shows the person to remember: the restore asks for it to give the phrase back exactly.

```ts
shares(): string[];
```

The shares, each written in the form chosen, in member order, a split into groups group by group.

```ts
static splitGroups(phrase: any, group_threshold: number, groups: Uint32Array, format: any): SplitShares;
```

`phrase` itself split into groups, `group_threshold` of them needed: `groups` holds a threshold and a count for each group in turn, within SSKR's limits (up to 16 groups of up to 16 shares; a threshold of 1 only for a group of one share).

```ts
static split(phrase: any, dates: any, mode: any, threshold: number, count: number, format: any): SplitShares;
```

`phrase` masked in `mode` with `dates` (a typed line of them; undefined: none) and split into `count` shares, `threshold` of them needed, written in `format` (a share form's name); every new split is restored, each share checked, before it is given out.

### `RestoredShares`

The phrase that shares restore, with what checked it and what a repair filled in.

```ts
phrase(): string;
```

The phrase the shares hold: for a Seedshift backup, the masked phrase.

```ts
repairLines(): string[];
```

What a repair filled in, share by share, then the notes on guesses and on correcting the written copy.

```ts
static restore(shares: any[]): RestoredShares;
```

Restores the one phrase `shares` hold, each in any form, with elements marked with ? where unreadable; every share is checked against it.

```ts
shares(): string[];
```

The shares, as read or repaired, each written in its own form, in the order given.

```ts
uncheckedNote(): string | undefined;
```

The warning for shares that took no part, or for a phrase no digest checked.

```ts
readonly checked: boolean;
```

Whether every share took part, every element is settled, and a digest checked the phrase.

```ts
readonly groupThreshold: number;
```

Groups of the set that restore the phrase.

```ts
readonly wordCount: number;
```

Words of the phrase.

### `shareForm`

```ts
function shareForm(share: any): string;
```

The form `share` is written in, by its name.

### `writeShare`

```ts
function writeShare(share: any, format: any): string;
```

`share`, in any form, written in `format`.

### `checkShareQr`

```ts
function checkShareQr(colors: any, payload: any, labels: any): void;
```

Refuses a share QR code whose `payload` holds another share than the cards print: the share of `colors` or, where the cards print them, of `labels` (undefined: the colors alone).

### `selfCheckSskr`

```ts
function selfCheckSskr(full: boolean): void;
```

The shares part's known answers: the startup cases, or with `full` every case.

## candidates

Encrypted lists of candidate phrases for the Discovery Scanner.

### `SessionIdentity`

The Discovery Scanner's one-time key for a session; only its recipient leaves the WebAssembly, and `wipe()` or `free()` wipes the key.

```ts
static create(): SessionIdentity;
```

A new key from the browser's randomness, once the gate is open.

```ts
decrypt(file: Uint8Array | number[]): Uint8Array;
```

The candidate list in the age `file`, opened with this key; refused for a file of another lock or shape, one this key does not open, a damaged one, and once the key is wiped.

```ts
wipe(): void;
```

Wipes the key now, as `free()` does, and leaves an object that refuses every use.

```ts
readonly recipient: string;
```

Its recipient, age1…, which the writer of a list encrypts to; refused once wiped.

### `OpenedCandidateList`

A candidate list read from its MNCL bytes, one candidate on request.

```ts
passphrase(at: number): string;
```

The BIP39 passphrase that the candidate at `at` is checked with; refused past the last.

```ts
phrase(at: number): string;
```

The phrase of the candidate at `at`, a whole number from 0; refused past the last.

```ts
static read(bytes: Uint8Array | number[]): OpenedCandidateList;
```

The list in `bytes`; refused as the library refuses a damaged or foreign list.

```ts
readonly count: number;
```

How many candidates it holds.

```ts
readonly passphrases: string;
```

Which passphrases it holds: "none", "list" (one for all) or "records" (their own).

### `decryptWithPassphrase`

```ts
function decryptWithPassphrase(file: Uint8Array | number[], passphrase: any): Uint8Array;
```

The candidate list in the age `file`, opened with `passphrase`.

### `protectList`

```ts
function protectList(list: Uint8Array | number[], kind: any, secret: any): Uint8Array;
```

The file of `list` protected as `kind` says: "key" encrypts it to the Scanner's recipient in `secret`, "passphrase" under the passphrase in `secret` (at least 12 characters), and "none", only on the person's explicit request, leaves it in the open (`secret` undefined).

### `selfCheckCandidates`

```ts
function selfCheckCandidates(full: boolean): void;
```

The candidates part's known answers: the startup cases, or with `full` every case, scrypt's among them.

### `candidateFileLock`

```ts
function candidateFileLock(head: Uint8Array | number[]): string;
```

The lock of the candidate file that begins with `head`, its first 64 KiB or more: "X25519" for a Scanner's key, "scrypt" for a passphrase; refused where it is no list.

### `checkCandidateFileSize`

```ts
function checkCandidateFileSize(size: number): void;
```

Refuses a candidate file of `size` bytes larger than any list's, before it is read.

## recovery

Decode a backup, and search for forgotten words, dates or share codes.

### `ReadBackup`

A backup as given, before its dates.

```ts
decode(form: any, mode: any, dates: any, last_word: any): DecodedBackup;
```

The codes in `form`, read as `mode` holds them, with their master fingerprint where they are a valid phrase, and decoded under `dates`.

```ts
formConflict(given: any): string | undefined;
```

What the record says against `given`.

```ts
forms(given: any): string[];
```

The forms that fit the codes, by name; of 27 or 30 codes, those of codes that agree with the repair words at their end, which `codes` refuses and `repaired` reads.

```ts
markedCandidates(form: any, mode: any): number;
```

The codes marked with ? in `form`, as `mode` holds them: about how many candidates they leave.

```ts
markedForms(given: any): string[];
```

The forms that fit codes marked with ?.

```ts
modeConflict(given: any): string | undefined;
```

What the record says against `given`.

```ts
mode(given: any): string | undefined;
```

The mode the record or `given` names.

```ts
static read(backup: any, seedshift_only: boolean, share_reader: any, words: number): ReadBackup;
```

Reads `backup`, codes or a record; `share_reader` names where the page reads Shamir shares, and `words` (NaN: all) says how many words the phrase has, of codes that end with decoys; codes of fewer words are refused when they are read.

```ts
static repaired(backup: any, mode: any, form: any, words: number, repair: number): ReadBackup;
```

Reads `backup`, codes without a record that end with `repair` repair words (3 or 6) after `words` words, in `mode` and `form` as the person names them, put right by the repair words; a ? stands for a code that cannot be read.

```ts
unsaidRepairMode(form: any): string | undefined;
```

The mode of the codes that `unsaidRepair` tells of, for `repaired`: "direct" or "seedshift"; undefined where it tells of none.

```ts
unsaidRepair(form: any): number | undefined;
```

How many repair words, 3 or 6, the codes in `form` end with although neither a record nor the words given tell of any; undefined where they agree with none.

```ts
readonly hasRecord: boolean;
```

Whether the backup holds a record header.

```ts
readonly marked: boolean;
```

Whether some codes are marked with ?.

```ts
readonly repairFilled: Uint32Array | undefined;
```

The places the repair words filled, counted from 1; undefined without repair words.

```ts
readonly repairMargin: number | undefined;
```

The codes read beyond the words, less twice the places replaced: what was left to check the result with; undefined without repair words.

```ts
readonly repairRead: Uint32Array | undefined;
```

The codes read and all the codes, words and repair words; undefined without repair words.

```ts
readonly repairReplaced: Uint32Array | undefined;
```

The places the repair words replaced, counted from 1; undefined without repair words.

### `DecodedBackup`

The phrases that decoded codes give.

```ts
checksumValid(at: number): boolean;
```

Whether the phrase at `at` keeps the BIP39 checksum.

```ts
phrase(at: number): string | undefined;
```

The phrase at `at`.

```ts
readonly count: number;
```

How many phrases: two at most, only for Original Seedshift codes without the last word.

```ts
readonly encodedFingerprint: string | undefined;
```

The master fingerprint of the codes read as a phrase, where they are one.

### `BackupFinding`

What a written backup was found to be.

```ts
readonly message: string;
```

The verdict's line.

```ts
readonly notes: string[];
```

What was left out on the way, one line each.

```ts
readonly places: Uint32Array;
```

The places of the finding, from 1.

```ts
readonly verdict: string;
```

"restores", "differs", "unreadable" or "unchecked".

### `MarkedCodes`

Codes marked with ?, with what a page says of them before it searches.

```ts
static read(codes: any, form: any, mode: any): MarkedCodes;
```

Reads the marked `codes` in `form` and `mode`.

```ts
way(at: number): MarkedWay | undefined;
```

The way at `at` of those offered, in order; the search itself refuses a way that does not fit.

```ts
readonly many: string | undefined;
```

What to say where the candidates are too many to list; none where a list holds them.

```ts
readonly needsDates: boolean;
```

Whether the dates of these codes are needed: they were masked.

```ts
readonly question: string;
```

How the question of the ways is put.

```ts
readonly unreadable: string;
```

What cannot be read, and how many candidates that leaves.

```ts
readonly ways: number;
```

How many ways are offered.

### `MarkedWay`

A way to tell the right codes.

```ts
readonly label: string;
```

Its name in a list of choices.

```ts
readonly note: string;
```

What it needs or does, shown beside its label.

```ts
readonly way: string;
```

Which it is: "encoded", for `markedByFingerprint`, or "wallet" or "list", for `markedSearch`.

### `Recovery`

The wallet that the searches compare with, if any; [`Recovery::without_wallet`], or `WalletEvidence.recovery` with its BIP39 passphrase.

```ts
dateSearch(codes: any, form: any, mode: any, dates: any, max_shown: number, keep: number): RecoverySearch;
```

The search of the forgotten digits of `dates` of the backup `codes`, read in `form` and `mode`; `max_shown` and `keep` (NaN: the defaults) say what it keeps.

```ts
markedByFingerprint(codes: any, form: any, mode: any, fingerprint: any): RecoverySearch;
```

The search of the marked `codes` by their encoded `fingerprint`.

```ts
markedSearch(codes: any, form: any, mode: any, dates: any, list: boolean): RecoverySearch;
```

The search of the marked `codes`: by the wallet with `dates`, which may hold ?, or with `list` every candidate under complete `dates`, with its fingerprint.

```ts
repairShares(shares: any[], mode: any, dates: any, decode_entry: any, format: any): RecoverySearch;
```

As [`Recovery::restore_shares`], writing damaged shares again as sskr-export does, the phrase never given: each share in `format`, or in its own where it is undefined; "shares" holds them, or "variants" every set that fits where nothing tells which is the person's.

```ts
restoreShares(shares: any[], mode: any, dates: any, decode_entry: any, last_word: any): RecoverySearch;
```

The restore of `shares` as typed, each in any form, in `mode` with `dates`, which may hold ?, by the limits set.

```ts
setRestoreLimits(keep: number, most_tries: number, most_dates: number, confirmed: boolean): void;
```

What a restore of shares goes by: `keep` date matches for a list, the share combinations and the date combinations it tries without a question (NaN: the defaults), and whether the person said yes to the long search that its question announced.

```ts
static withoutWallet(): Recovery;
```

The searches compared with no wallet.

```ts
wordSearch(phrase: any, missing: boolean, max_shown: number, keep: number): RecoverySearch;
```

The search of the words `phrase` marks; with `missing`, of a word missing at any place.

### `RecoverySearch`

A search that the page steps: it times each part of the public pace sample, asks what `question` says where it must, and calls `step` until it gives false.

```ts
begin(seconds: Float64Array | number[]): void;
```

Reads the shares of a restore and settles its search, from the `seconds` each part of the sample took; nothing for another search.

```ts
finish(): SearchResult;
```

What it found.

```ts
paceSample(part: number): void;
```

Runs part `part` of the sample, for the page to time.

```ts
plan(seconds: Float64Array | number[], limit: number): SearchQuestion | undefined;
```

What is said before a date or marked-code search, from the `seconds` each part took and the person's `limit` (NaN: twelve hours); none for another search.

```ts
step(work: number): SearchProgress;
```

Tries at most `work` candidates.

```ts
readonly paceParts: number;
```

How many parts its public pace sample has.

### `SearchQuestion`

The size of a search and what is said of it before it starts.

```ts
readonly ask: boolean;
```

Whether it is asked for first.

```ts
readonly notice: string;
```

What it tries, for a notice.

```ts
readonly question: string;
```

What to ask.

```ts
readonly tell: boolean;
```

Whether its time is said.

### `SearchProgress`

How far a search has come.

```ts
readonly checked: number;
```

Tries made so far.

```ts
readonly found: number;
```

What passed its own check so far.

```ts
readonly matched: number;
```

What the wallet matched so far.

```ts
readonly running: boolean;
```

Whether it has more to try.

```ts
readonly total: number | undefined;
```

Tries in all, where the search knows them.

### `SearchResult`

What a search found, one row for each phrase or candidate.

```ts
candidateList(passphrase: any): Uint8Array | undefined;
```

The candidates kept as a list's bytes for `protectList`, each with the BIP39 `passphrase`, if any; none where it kept none.

```ts
codes(at: number): string | undefined;
```

The codes of the row at `at`.

```ts
dates(at: number): string | undefined;
```

The dates of the row at `at`.

```ts
fingerprint(at: number): string | undefined;
```

The fingerprint of the row at `at`.

```ts
format(at: number): string | undefined;
```

The form that the share of the row at `at` is written in.

```ts
matchedAt(at: number): string | undefined;
```

Where the wallet matched the row at `at`.

```ts
number(at: number): number | undefined;
```

The number of the candidate of the row at `at`, from 1, or the place of its share.

```ts
phrase(at: number): string | undefined;
```

The phrase of the row at `at`.

```ts
record(at: number): string | undefined;
```

The share of the row at `at` as an SSKR UR record.

```ts
repairs(at: number): string[] | undefined;
```

What a repair filled in of the row at `at`, a line for each share.

```ts
set(at: number): number | undefined;
```

Which set of "variants" the share of the row at `at` belongs to, from 0.

```ts
share(at: number): string | undefined;
```

The share of the row at `at`, written again in its form.

```ts
readonly code: string | undefined;
```

The stable code of a trouble that has one, such as core.share-restore.last-word-fits-no-phrase; undefined for the rest.

```ts
readonly count: number;
```

How many candidates a search counted.

```ts
readonly kind: string;
```

What kind of result: "dates", "words", "found", "list", "none", "several", "trouble", "question", "few", "phrases", "shares", "variants" or "stopped".

```ts
readonly lines: string[];
```

The lines of a report, said before the phrases.

```ts
readonly listFull: boolean;
```

Whether the search found more candidates than a list keeps, so that no list holds them all.

```ts
readonly matched: number;
```

How many the wallet matched in a search of dates or words; a search of dates without a wallet counts all that passed the checksum.

```ts
readonly message: string | undefined;
```

What the result says: its trouble, its question or why nothing fits.

```ts
readonly notes: string[];
```

The notes said with the phrases.

```ts
readonly others: number | undefined;
```

How many other sets of codes and dates give the phrase found, which no wallet tells apart.

```ts
readonly rows: number;
```

How many rows it holds.

```ts
readonly stopped: boolean;
```

Whether the page stopped the search, so that the result is partial.

```ts
readonly warning: string | undefined;
```

What the wallet check said of its matches.

### `shareKind`

```ts
function shareKind(backup: any): string | undefined;
```

What the text `text` given for the codes is: "share", "either", or undefined for neither.

### `isCodes`

```ts
function isCodes(backup: any): boolean;
```

Whether `text`, given for the words of a phrase, is codes.

### `checkBackup`

```ts
function checkBackup(phrase: any, form: any, mode: any, dates: any, backup: any, written_dates: any, repair?: number | null): BackupFinding;
```

The check of the backup written down as `backup` and `written_dates` against the result of `phrase` in `form` and `mode` under `dates`; `repair`, 3 or 6 where the result showed repair words after its codes, else undefined, has the codes read through them.

### `checkShareBackup`

```ts
function checkShareBackup(phrase: any, mode: any, threshold: number, dates: any, decode_entry: any, backup: any, written_dates: any): BackupFinding;
```

The check of the shares written down as `backup` against the split of `phrase` in `mode`, with `threshold` shares needed; `decode_entry` names where the page reads an encoded phrase.

### `selfCheckRecovery`

```ts
function selfCheckRecovery(full: boolean): void;
```

The recovery part's known answers: the startup cases, or with `full` every case.

### `ReEncoding`

The phrase of an old backup, to be confirmed before it is encoded again.

```ts
confirmByPerson(): void;
```

The person recognises the phrase.

```ts
confirmByWallet(recovery: Recovery): boolean;
```

Compares the phrase with the wallet of `recovery`; whether it matched, which confirms it.

```ts
confirmationLine(by: any): string;
```

What is said of the confirmation, by the way it came: "address", "key" or "fingerprint"; any other value, or none, is refused.

```ts
confirmedPhrase(): string;
```

The phrase, once it is confirmed; refused before.

```ts
constructor(codes: any, form: any, mode: any, dates: any, last_word: any);
```

The phrase that `codes`, written in `form` and masked in `mode`, give with `dates`; where Original Seedshift codes give two, the one that `last_word`, the word Encode named, gives.

```ts
phrase(): string;
```

The phrase, for the person to recognise.

## cards

Printable cards of a backup or of shares, and the sheet for heirs.

### `CardDesign`

One design of this file.

```ts
readonly description: string;
```

What it draws.

```ts
readonly drawsSeparateCards: boolean;
```

Whether it draws separate cards as well as sheets.

```ts
readonly id: string;
```

Its id, as a page names it.

```ts
readonly name: string;
```

Its name.

### `CardDocuments`

Drawn documents, each a PDF or images of its pages when a page asks for them.

```ts
image(at: number, page: number, format: string): Uint8Array;
```

The page `page` of the document at `at`, as an image in `format`: png or jpg.

```ts
name(at: number): string;
```

The name of the document at `at`.

```ts
pageCount(at: number): number;
```

How many pages the document at `at` has.

```ts
pdf(at: number): Uint8Array;
```

The document at `at` as a PDF file.

```ts
readonly count: number;
```

How many documents there are.

### `CardExport`

The page, the design and the details of the cards of one export, all public; what is left out is invented with the browser's randomness when the cards are planned.

```ts
backup(codes: any, form: any, mode: any): CardPlan;
```

The cards of the backup `codes`, written in the form `form` and masked in `mode`, planned once for every file of the export, so that each shows the same cards.

```ts
hiddenQrPng(record: any): Uint8Array;
```

A QR code image of `record` with hidden data alone, without cards: behind the contact this export's cards print, the one its session keeps, or one invented where none is kept yet.

```ts
constructor(template: string | null | undefined, page_size: string | null | undefined, orientation: string | null | undefined, card_qr: boolean);
```

The cards of the design `template`, on the page `page_size` turned to `orientation`, each the default where it is left out, with a QR code on a sheet where `card_qr` says so.

```ts
preview(words: number, every: boolean): CardDocuments;
```

Sample cards of a random phrase of `words` words (0: the default), of this design or of `every` design.

```ts
setDetail(field: string, value: string): void;
```

The `value` of the person's detail `field`: name, role, company, email, phone, website or location.

```ts
setHiddenQr(enabled: boolean): void;
```

Choose a contact in the sheet QR and the exact backup record in its filler bytes.

```ts
setText(part: string, value: string): void;
```

The text `part` of the design: studioName, slogan, subtitle, footer or referenceLabel; "-" hides its line.

```ts
setTitle(title: string): void;
```

The title of the sheet, in place of the studio name.

```ts
shares(records: any[], format: any, layout: any): ShareCards;
```

The cards of `records`, shares as written, in `format` and the layout `layout`, the default where it is left out.

```ts
useSession(session: CardSession): void;
```

Takes the details left out from `session`, so that this export repeats what it chose.

### `CardPlan`

The cards of a backup, planned once: its sheets and its separate cards show the same cards.

```ts
qrPng(): Uint8Array | undefined;
```

The QR code that the sheets print, as a PNG exactly as printed: a contact over the hidden backup, or the backup's codes; undefined where the sheets print none.

```ts
separate(): CardDocuments;
```

The separate cards: a document for each.

```ts
sheets(): CardDocuments;
```

The sheets: one document.

### `HeirPage`

The way through a page to the seed phrase, told by the page, for the sheet for heirs.

```ts
encodedSheet(form: string, words: number, mode: string, dates: number, repair?: number | null): Uint8Array;
```

The sheet for an encoded backup of `words` words in `form`, masked in `mode` with `dates` dates, whose codes `repair` repair words follow, where it has them: 3 or 6 (AUD-012-API005).

```ts
constructor(subtitle: string, address: string, start: string[], steps: string[], date_digit_help?: string | null, size?: string | null);
```

A route: the line under the title, the one address that the sheet prints, the steps that open the page, those that lead to the phrase (for a pattern they must name the Seedshift that was used, and for a backup with repair words tell the reader to type them with the codes), what to do with an unclear digit of a date, and the size of the sheet, the default where it is left out.

```ts
patternSharesSheet(threshold: number, count: number, mode: string, dates: number): Uint8Array;
```

The sheet for `count` cross-stitch patterns, a Shamir share in the legend of each, of which `threshold` restore the phrase, masked in `mode` with `dates` dates.

```ts
patternSheet(words: number, mode: string, dates: number): Uint8Array;
```

The sheet for a cross-stitch pattern whose legend holds a phrase of `words` words, masked in `mode` with `dates` dates.

```ts
sharesSheet(format: string, threshold: number, count: number, codes: number, mode: string, dates: number): Uint8Array;
```

The sheet for `count` shares in `format` of which `threshold` restore the phrase, each with `codes` codes on its cards (NaN: not said).

### `ShareCards`

The cards of a set of shares, planned once.

```ts
documents(at: number): CardDocuments;
```

The documents of the share at `at`, from 0.

```ts
qrPayload(at: number): string | undefined;
```

The QR code that the sheets of the share at `at` print, as its text; none on separate cards.

```ts
qrPng(at: number): Uint8Array | undefined;
```

The QR code that the sheets of the share at `at` print, as a PNG exactly as printed: a contact over the hidden share, or the share itself; undefined on separate cards.

```ts
readonly count: number;
```

How many shares the set holds.

### `cardDesign`

```ts
function cardDesign(at: number): CardDesign | undefined;
```

The design at `at`, from 0; none past the last.

### `cardDesignCount`

```ts
function cardDesignCount(): number;
```

How many designs this file holds.

### `ownShareCards`

```ts
function ownShareCards(record: any, format: any): number | undefined;
```

The codes of one share on its cards in `format`, before the decoys, for the sheet for heirs; none in a form without cards.

### `selfCheckCards`

```ts
function selfCheckCards(full: boolean): void;
```

The cards' known answers: the startup cases, or with `full` every case and a sheet of each family.

### `CardSession`

The details that a working session invented: one person, and one employer for each sector, kept across exports until the page frees it.

```ts
constructor();
```

A session with nothing chosen yet.

## embroidery

Cross-stitch patterns that hide a phrase, and their legends.

### `StitchPattern`

A pattern whose legend holds a phrase, and how near it looks to its picture.

```ts
legend(): string;
```

The legend as a person types it back: each row's symbol number, a colon and its stitches.

```ts
constructor(phrase: any, dates: any, picture: Uint8Array | number[], stitches_across: number, mode?: string | null);
```

`phrase`, masked with `dates` (a typed line) by Seedshift, hidden in the legend of a pattern of `picture` (PNG, JPEG or WebP), `stitchesAcross` wide (0: 200).

```ts
originalLastWord(): string | undefined;
```

With the Original Seedshift, the English word the page shows the person to remember: Decode asks for it to give the phrase back exactly.

```ts
pdf(fabric?: string | null): Uint8Array;
```

The pattern as a PDF dressed as a bought one: a cover, the floss key and the chart in colour, for `fabric`, as `stitch --fabric` names it ("14" or "linen-28"), 14-count Aida where a page leaves it out.

```ts
readonly height: number;
```

The stitches down.

```ts
readonly moved: number;
```

The stitches moved to set the counts.

```ts
readonly rows: number;
```

The rows of the legend.

```ts
readonly seenDifference: number;
```

How far the pattern is from the picture, seen from a little distance: the mean CIELAB difference of the two, each blurred.

```ts
readonly width: number;
```

The stitches across.

### `StitchLegend`

A legend line read back.

```ts
record(): string;
```

The word numbers of the phrase the legend holds, which the recovery part decodes with the mode and the dates the page asks for: the legend does not say whether or how it was masked.

```ts
readonly correctedRow: number | undefined;
```

The row, from 1, that did not fit and was read as the only change of it that gives a phrase, for the page to ask the person to check it; undefined where the line read as it is, or where changes of several rows give the phrase (see `corrected`).

```ts
readonly corrected: boolean;
```

Whether a row did not fit and was read as changed; true with no correctedRow where changes of several rows give the same phrase, and the page asks for all the rows to be checked.

### `StitchSizes`

How large a pattern of a picture may be on a fabric, as the menu offers it: the sheets from A6 to A2 that hold the picture, each with the stitches it takes there, and the widths the picture allows.

```ts
across(at: number): number | undefined;
```

The stitches across the picture takes in the sheet at `at`; none past the last.

```ts
centimetresAcross(at: number): number | undefined;
```

The centimetres across that the stitches of the sheet at `at` take on the fabric; none past the last.

```ts
centimetresDown(at: number): number | undefined;
```

The centimetres down that the stitches of the sheet at `at` take on the fabric; none past the last.

```ts
down(at: number): number | undefined;
```

The stitches down the picture takes in the sheet at `at`; none past the last.

```ts
longSide(at: number): number | undefined;
```

The long side of the sheet at `at`, in millimetres; none past the last.

```ts
name(at: number): string | undefined;
```

The name of the sheet at `at`, smallest first, as "A4"; none past the last.

```ts
constructor(picture: Uint8Array | number[], fabric?: string | null);
```

The sizes of `picture`, a PNG, JPEG or WebP file, on `fabric` ("14" or "linen-28"; 14-count Aida where a page leaves it out).

```ts
shortSide(at: number): number | undefined;
```

The short side of the sheet at `at`, in millimetres; none past the last.

```ts
typedWidth(centimetres: number): number | undefined;
```

The stitches across of a width of `centimetres` that a person typed; none where it is no number above 0 or its stitches are not within the widths the picture allows.

```ts
readonly count: number;
```

How many sheets hold the picture.

```ts
readonly detailedFrom: number;
```

The stitches across from which a photograph looks real, for the page to say why it selects [`StitchSizes::first`].

```ts
readonly fewestAcross: number;
```

The fewest stitches across the picture may have.

```ts
readonly fewestCentimetres: number | undefined;
```

The least width, to a millimetre, that [`StitchSizes::typed_width`] takes; none where no width in millimetres gives the stitches allowed, as for a few on fine linen: the page then asks for stitches only.

```ts
readonly first: number | undefined;
```

The place of the sheet a page selects first: the smallest that gives [`DETAILED_ACROSS`] stitches across, else the largest; none where no sheet holds the picture.

```ts
readonly mostAcross: number;
```

The most stitches across the picture may have.

```ts
readonly mostCentimetres: number | undefined;
```

The most width, to a millimetre, that [`StitchSizes::typed_width`] takes; none where [`StitchSizes::fewest_centimetres`] is none.

### `StitchShares`

The patterns of the Shamir shares of a phrase, one share to a pattern, all of the same picture so that they look alike, as `stitch --threshold --shares` makes them.

```ts
legend(at: number): string | undefined;
```

The legend of the pattern of share `at` (from 0) as a person types it back; none past the last.

```ts
constructor(phrase: any, dates: any, picture: Uint8Array | number[], stitches_across: number, mode: string | null | undefined, threshold: number, shares: number);
```

`phrase`, masked with `dates` as [`StitchPattern::new`] masks it in `mode`, split into `shares` Shamir shares of which `threshold` restore it, each hidden in a pattern of `picture`, `stitchesAcross` wide (0: 200).

```ts
originalLastWord(): string | undefined;
```

With the Original Seedshift, the English word the page shows the person to remember: the restore asks for it to give the phrase back exactly.

```ts
pdf(at: number, fabric?: string | null): Uint8Array | undefined;
```

The PDF of the pattern of share `at` for `fabric`, as [`StitchPattern::pdf`] makes it; none past the last.

```ts
rows(at: number): number | undefined;
```

The rows of the legend of the pattern of share `at` (from 0), as [`StitchPattern::rows`]; none past the last.

```ts
seenDifference(at: number): number | undefined;
```

How far the pattern of share `at` looks from the picture, as [`StitchPattern::seen_difference`]; none past the last.

```ts
readonly count: number;
```

How many patterns there are, one for each share.

```ts
readonly height: number;
```

The stitches down, the same in every pattern.

```ts
readonly width: number;
```

The stitches across, the same in every pattern.

### `StitchShareLegend`

One share read back from the legend line of its pattern, with whether a row was read as misread.

```ts
share(): string;
```

The share in the standard form, ur:sskr/…, which the restore from shares reads.

```ts
readonly correctedRow: number | undefined;
```

The row, from 1, read as misread, where only it explains the change.

```ts
readonly corrected: boolean;
```

Whether a row was read as misread.

```ts
readonly member: number;
```

Its member number, from 1.

```ts
readonly set: string;
```

The identifier of its set, four hexadecimal digits.

```ts
readonly threshold: number;
```

How many shares of its set restore the phrase.

### `readStitchLegend`

```ts
function readStitchLegend(line: any): StitchLegend | undefined;
```

The legend line `line` read back; undefined where the text is no legend line, such as codes or a record.

### `readStitchShareLegend`

```ts
function readStitchShareLegend(line: any): StitchShareLegend | undefined;
```

The legend line `line` of a share's pattern read back, typed as a person reads it from the key; undefined where the text is no legend line of a share.

### `readStitchPdf`

```ts
function readStitchPdf(pdf: Uint8Array | number[]): StitchLegend | undefined;
```

The legend line that the PDF `pdf` of a pattern keeps, read back as [`read_stitch_legend`] reads a typed one; undefined where the PDF keeps none, as when another program saved it again, and the page asks for the legend typed from the key instead.

### `stitchPdfMaxBytes`

```ts
function stitchPdfMaxBytes(): number;
```

The most bytes [`read_stitch_pdf`] reads.

### `selfCheckEmbroidery`

```ts
function selfCheckEmbroidery(full: boolean): void;
```

The embroidery part's known answers: the startup cases, or with `full` every case.

## files

Read the backups and shares that a page is given as files or folders.

### `BackupFile`

What one file holds: printed cards, a backup, or a share.

```ts
codes(): string | undefined;
```

The codes it holds as a person types them: a backup's codes or record, a legend line, a share's text; for cards, the codes of this file alone in the order of their numbers, decoys included.

```ts
readonly codesKind: string | undefined;
```

The kind of its codes: "words", "word numbers", "Unicode", "colors as text", "colors" or "legend"; undefined for cards.

```ts
readonly documentId: string | undefined;
```

The document ID (`xmpMM:DocumentID`) of the cards' set, the same in every file of one backup or share; undefined for anything but cards.

```ts
readonly form: string | undefined;
```

The `--format` name of its codes: english, indexes, unicode, colors-unicode or colors for a backup, a share's own form (ur, words, …), or legend; undefined where it is not told, as for cards that hold only part of a set's numbers.

```ts
readonly isShare: boolean;
```

Whether it holds one share of a set.

```ts
readonly kind: string;
```

What kind of file it is: "cards", "qr" or "pattern".

```ts
readonly shareMember: number | undefined;
```

The member number of a share, from 1; undefined for a backup and for cards.

```ts
readonly shareSet: string | undefined;
```

The identifier of the set of a share, four hexadecimal digits; undefined for a backup.

```ts
readonly shareThreshold: number | undefined;
```

How many shares of its set restore it; undefined for a backup and for cards.

```ts
readonly words: number | undefined;
```

The words of the phrase of a backup's codes, record or legend; undefined for cards, whose last codes are decoys, and for a share.

### `BackupFiles`

The files a person picked, taken in one by one, then listed as the backups and sets of shares they hold ([`BackupFiles::finish`]).

```ts
add(bytes: Uint8Array | number[], name: any): string | undefined;
```

Takes in the file of `bytes` named `name`, its path below the folder picked ("cards/a.pdf").

```ts
finish(root?: string | null): FoundBackups;
```

Everything taken in, each backup or set once: the sets of shares first, then the backups.

```ts
constructor();
```

No file taken yet.

### `FoundBackups`

The backups and sets of shares that the files picked hold, as Decode lists a folder: each with what it is, a note of what it holds and where, and why it cannot be read where it is not complete.

```ts
cards(at: number): number | undefined;
```

How many cards a backup's cards are, decoys included, which tells that the page asks for the phrase's words; undefined for anything else.

```ts
codesKind(at: number): string | undefined;
```

The kind of its codes, as [`BackupFile::codes_kind`] names it.

```ts
files(at: number): string[];
```

The names of its files, as they were given.

```ts
form(at: number): string | undefined;
```

The `--format` name of its codes, as [`BackupFile::form`] gives it; undefined where its files hold several.

```ts
groups(at: number): Uint32Array;
```

The group of each member found, from 1, in the order of [`FoundBackups::members`].

```ts
isShares(at: number): boolean;
```

Whether it is a set of shares.

```ts
kinds(at: number): string[];
```

The kinds of file it was read from: "cards", "qr" or "pattern", each once.

```ts
label(at: number): string | undefined;
```

What the item at `at` is, such as "Cards of a backup"; none past the last.

```ts
members(at: number): Uint32Array;
```

The members of its set that were found, from 1; a copy of one counts once.

```ts
needed(at: number): number | undefined;
```

How many shares of its group restore it, for a set of one group; undefined for a backup and for a set of several groups, whose note says how many groups.

```ts
note(at: number): string | undefined;
```

What it holds and where, such as "18 cards, colors, card-designs.pdf".

```ts
set(at: number): string | undefined;
```

The identifier of its set of shares; undefined for a backup.

```ts
shares(at: number): string[];
```

Its shares in the standard form, ur:sskr/…, one for each member found; empty for a backup.

```ts
short(at: number): boolean;
```

Whether it is a set of too few whole shares: a page may take them and count them with shares from other files.

```ts
text(at: number): string | undefined;
```

Its text as a person types it: a backup's codes, record or legend line, or its shares a line each, which Decode and the restore read; none past the last.

```ts
trouble(at: number): string | undefined;
```

Why it cannot be read, such as "1 share, 2 needed"; undefined where it is complete.

```ts
warning(at: number): string | undefined;
```

What is wrong with files of it that are left out, such as a damaged share beyond the threshold; undefined where nothing is, or where the set cannot be read at all.

```ts
readonly count: number;
```

How many there are.

```ts
readonly incomplete: boolean;
```

Whether the cards of the files held more codes than are read, so that a backup past them may be missing: a page then chooses none of these as the only one (AUD-024-FUN001).

```ts
readonly other: number;
```

How many files held nothing MnemoCode reads.

### `readBackupFile`

```ts
function readBackupFile(bytes: Uint8Array | number[]): BackupFile;
```

What the file of `bytes` holds.

### `backupFileMaxBytes`

```ts
function backupFileMaxBytes(): number;
```

The most bytes a file of a backup may have.

### `backupFolderMaxFiles`

```ts
function backupFolderMaxFiles(): number;
```

The most files of a folder that Decode reads.

### `backupFolderMaxDepth`

```ts
function backupFolderMaxDepth(): number;
```

How deep below a folder given its folders are read, as the command line does.
