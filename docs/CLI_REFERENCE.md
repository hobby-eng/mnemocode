# Command reference

Each command of `mnemocode` with its usage, options and examples, in short; `mnemocode <command> --help` says more. Written from the program's help by its test (`MNEMOCODE_WRITE_REFERENCE=1 cargo test -p mnemocode-cli --lib command_reference`): do not edit it by hand.

## Commands

- [`encode`](#encode): Write a phrase in another form, masked with dates if given
- [`qr-hide`](#qr-hide): Save an existing record in hidden QR filler bytes
- [`qr-open`](#qr-open): Extract an exact hidden record from a QR PNG
- [`decode`](#decode): Turn an encoded record back into the phrase
- [`re-encode`](#re-encode): Make an encoded backup again, with other dates or in another form
- [`recover-date`](#recover-date): Find a forgotten digit of a date
- [`recover-word`](#recover-word): Find forgotten words of a phrase
- [`sskr-combine`](#sskr-combine): Restore a phrase from Shamir shares
- [`sskr-export`](#sskr-export): Print existing Shamir shares as cards
- [`sskr-split`](#sskr-split): encode --sskr, with --format for the share format
- [`stitch`](#stitch): Hide a phrase in the legend of a cross-stitch pattern
- [`preview`](#preview): Print card designs with a random sample phrase
- [`table`](#table): Look up a word, its number or its Unicode code
- [`self-test`](#self-test): Run the self-test
- `version`: Print the version
- `help`: Print this help, or that of a command or topic

Topics, with `mnemocode help <topic>`:

- `modes`: Transformation modes: direct, seedshift and seedshift-legacy
- `formats`: The five forms a phrase can be written in (--format)
- `cards`: Printing the encoded phrase as cards or material samples

## `encode`

Write a phrase in another form, masked with dates if given

```text
mnemocode encode [OPTIONS] (--ask-secrets | --mnemonic-file <PATH>)
```

The phrase and the transformation:

- `--ask-secrets`: Ask for the secrets on a private screen
- `--configure`: Answer the settings on the private screen, the Seedshift dates last
- `--mnemonic-file <PATH>`: Read the phrase from a file; - reads standard input
- `--mnemonic <TEXT>`: Refused material argument; use --mnemonic-file or --ask-secrets
- `--mode <MODE>`: direct, seedshift or seedshift-legacy; see mnemocode help modes
- `--dates <DATE ...>`: Refused material argument; use --dates-file or --ask-secrets
- `--dates-file <PATH>`: Read dates from a local UTF-8 file; - reads standard input
- `--format <FORMAT>`: The form of the result, 1 to 5 or its name; default 1 (english)
- `--repair <3|6>`: Add 3 or 6 repair words after the codes

Where the result goes (it always appears in the terminal):

- `--output <PATH>`: Also save the codes in a text file
- `--cards`: Show the color codes as colored cards in the terminal (formats 4 and 5)
- `--qr <PATH>`: Save the result as a QR code in a PNG file
- `--heir-sheet <PATH>`: Also save one sheet that tells heirs how to restore the backup
- `--heir-sheet-size <a5|a6>`: The size of that sheet; default a5
- `--backup-check <yes|no>`: Answer whether to check the written-down backup on the private screen
- `--show-masked-words`: Also show the English words after Seedshift, beside the codes or shares
- `--show-original <words>`: Also show the original seed phrase as English words for visual checking

Cards (formats 3, 4 or 5):

- `--template <ID>`: The card design, by name or number; mnemocode preview --list lists them
- `--pdf <PATH>`: Save the cards as one PDF
- `--cards-dir <NEW_FOLDER>`: Save one file per card in a new folder
- `--images-dir <NEW_FOLDER>`: Save the pages as images in a new folder
- `--image-format <png|jpg>`: Image format for page images and separate cards when requested
- `--page-size <a6|a5|a4|business>`: a6 (default), a5 or a4 for one sheet, business for separate cards
- `--orientation <portrait|landscape>`: Page orientation; works with every page size
- `--card-qr`: Add one QR code with the whole encoded phrase to a collection sheet
- `--card-qr-png`: Also save the QR code of the sheets as a PNG image
- `--qr-hidden`: Store the codes after the QR terminator; ordinary scanners show a contact or --qr-text
- `--qr-text <TEXT>`: Public text for a separate hidden QR PNG
- `--title <TEXT>`: Collection title; default the studio name

Details on the cards (a decoy, random unless given; not needed for recovery):

- `--card-name <TEXT>`: Name on the cards, in Latin letters; invented if omitted
- `--card-role <TEXT>`: Role on the cards; a role that suits the company if omitted
- `--card-company <TEXT>`: Employer printed on the business cards
- `--card-email <TEXT>`: Email; default contact@ at the invented company domain
- `--card-phone <TEXT>`: Phone number, for designs with contact fields
- `--card-website <TEXT>`: Website; default the invented company domain
- `--card-location <TEXT>`: Location; default International
- `--studio-name <TEXT>`: Design studio named on a collection sheet
- `--card-slogan <TEXT>`: Slogan on the sheet; - hides it
- `--card-subtitle <TEXT>`: Subtitle on the sheet; - hides it
- `--card-footer <TEXT>`: Footer on the sheet; - hides it
- `--card-reference-label <TEXT>`: Label before each printed code; default Ref.; - hides it

Shamir shares (see mnemocode help sskr-combine to restore):

- `--sskr`: Split the result into Shamir shares (SSKR) as the last step
- `--threshold <N>`: Shares needed to restore the phrase, at least 2
- `--shares <M>`: Shares to make, N to 16
- `--qr-dir <NEW_FOLDER>`: Save each complete share as a separate PNG QR image
- `--share-format <FORMAT>`: How the shares are shown: ur, words, indexes, unicode, colors, colors-unicode
- `--card-layout <qr|collection|individual>`: How each share is printed; follows the page size if omitted

Examples:

```sh
# A real phrase, dates asked for, as Unicode
mnemocode encode --mode seedshift --ask-secrets --format 3
# Save the test phrase in a file
printf '%s\n' "$TEST_PHRASE" > test-phrase.txt
# The test phrase as colors, shown as cards on the private screen
mnemocode encode --mode direct --mnemonic-file test-phrase.txt --format 5 --cards
# Mask the phrase with dates, both typed on the private screen
mnemocode encode --mode seedshift --ask-secrets --format 1
# Use protected local files and save the codes; Decode needs the mode and the dates too
mnemocode encode --mnemonic-file phrase.txt --dates-file dates.txt --format 5 --output shifted.txt
# Use the Original Seedshift with private inputs
mnemocode encode --mode seedshift-legacy --ask-secrets --format 1
# Print the masked phrase as business-card samples on an A4 sheet
mnemocode encode --mode seedshift --ask-secrets --format 5 --template business-it --page-size a4 --pdf cards.pdf
# One PNG image per card, in a new folder
mnemocode encode --ask-secrets --format 5 --template business-it --cards-dir ./my-cards --image-format png
# Split the phrase into 3 shares, any 2 of which restore it
mnemocode encode --sskr --ask-secrets --threshold 2 --shares 3 --output ./shares.txt
# Each share as its own QR document
mnemocode encode --sskr --ask-secrets --threshold 2 --shares 3 --share-format colors --cards-dir ./share-cards --card-layout qr
# 5 shares in words, any 3 restore it, and an A6 sheet for heirs
mnemocode encode --sskr --ask-secrets --threshold 3 --shares 5 --share-format words --heir-sheet heirs.pdf --heir-sheet-size a6
```

## `qr-hide`

Save an existing record in hidden QR filler bytes

```text
mnemocode qr-hide --input-file PATH --qr PATH [--qr-text TEXT]
```

Files and visible text:

- `--input-file <PATH>`: Exact UTF-8 backup codes, share or SeedStitch legend, up to 4096 bytes
- `--qr <PATH>`: Save the QR with hidden data as a verified PNG
- `--qr-text <TEXT>`: Public text for a separate hidden QR PNG

Examples:

```sh
# Save a protected record with a public note
mnemocode qr-hide --input-file record.txt --qr backup.png --qr-text 'Material samples'
```

## `qr-open`

Extract an exact hidden record from a QR PNG

```text
mnemocode qr-open --qr-file PATH --output PATH
```

Files:

- `--qr-file <PATH>`: PNG containing a hidden record
- `--output <PATH>`: Private file for the exact extracted UTF-8 record

Examples:

```sh
# Extract the original codes
mnemocode qr-open --qr-file backup.png --output record.txt
```

## `decode`

Turn an encoded record back into the phrase

```text
mnemocode decode [OPTIONS] (--ask-secrets | --input-file <PATH> | --qr-file <PNG>)
```

Options:

- `--ask-secrets`: Ask for the secrets on a private screen
- `--input-file <PATH>`: Read the encoded backup from a file or a folder; - reads standard input
- `--qr-file <PNG>`: Read the encoded record from a QR code in a PNG image
- `--input <TEXT>`: Refused material argument; use --input-file, --qr-file or --ask-secrets
- `--dates <DATE ...>`: Refused material argument; use --dates-file or --ask-secrets
- `--dates-file <PATH>`: Read dates from a local UTF-8 file; - reads standard input
- `--mode <MODE>`: direct, seedshift or seedshift-legacy
- `--format <FORMAT>`: The record format, 1 to 5 or its name; usually found automatically
- `--words <12|15|18|21|24>`: The words of the seed phrase: read only the codes of so many words
- `--repair <3|6>`: The codes end with 3 or 6 repair words
- `--find <all|patterns|qr|cards>`: What a folder given as --input-file is searched for
- `--last-word-file <PATH>`: Read the last word Encode named for seedshift-legacy codes from a file or -

Answers for the private screen (--ask-secrets), where dates or codes hold ?:

- `--input-kind <codes|share>`: What a text that may be a Shamir share is read as
- `--encoded-fingerprint <HEX>`: Tell codes marked with ? by the encoded fingerprint that encode showed
- `--list-candidates`: List the candidates instead of telling them by the wallet
- `--max-candidates <N>`: Most combinations a search of codes marked with ? or of dates tries without asking
- `--max-results <N>`: Most date matches shown; default 100
- `--max-tries <N>`: Combinations a share repair may try without asking, after a share typed here

Wallet check (for dates, codes with ?, and shares typed here):

- `--master-fingerprint <HEX>`: The BIP32 master fingerprint, eight hexadecimal digits
- `--bitcoin-address <ADDRESS>`: A Bitcoin address of the wallet, one of the --scan-gap from the selected place
- `--coin-address <ADDRESS>`: An address of the wallet, of any coin, one of the --scan-gap from the place
- `--coin <ID>`: Read --coin-address as this coin's alone, such as ethereum or bitcoin-cash
- `--master-xpub <XPUB>`: The master extended public key
- `--account-xpub <XPUB>`: The extended public key of the selected account
- `--compressed-public-key <HEX>`: A 33-byte compressed public key, one of the --scan-gap from the selected place
- `--wif-file <PATH>`: A private key in WIF form, read from a protected local file
- `--bip39-passphrase-file <PATH>`: The BIP39 passphrase of the wallet, if it has one; the file is secret
- `--network <mainnet|testnet>`: Network of the address or key; default mainnet
- `--account <N>`: Account number; default 0
- `--branch <N>`: 0 for receiving, 1 for change; default 0
- `--index <N>`: The first address number compared; default 0
- `--scan-gap <N>`: Scan N addresses from --index on; default 20

Examples:

```sh
# Record and dates on the private screen
mnemocode decode --ask-secrets
# Only the dates on the private screen, ? for a forgotten digit
mnemocode decode --ask-secrets --input-file shifted.txt
# Codes saved by encode --output, with their mode and dates
mnemocode decode --mode seedshift --input-file notes.txt --dates-file dates.txt
# Every backup and set of shares in a folder, one chosen from the list
mnemocode decode --ask-secrets --input-file ./backups
# The cards of a 12-word Seedshift backup in colors, found in a folder, without questions
mnemocode decode --input-file ./backups --find cards --words 12 --mode seedshift --format colors --dates-file dates.txt
# Original Seedshift codes with the last word Encode named to remember
mnemocode decode --mode seedshift-legacy --input-file notes.txt --dates-file dates.txt --last-word-file last-word.txt
# Type the Seedshift backup and its dates privately
mnemocode decode --mode seedshift --ask-secrets
# Read a QR code saved by encode --qr
mnemocode decode --mode seedshift --qr-file my-qr.png --dates-file dates.txt
# Type an Original Seedshift backup in Unicode codes and its dates privately
mnemocode decode --mode seedshift-legacy --ask-secrets --format 3
```

## `re-encode`

Make an encoded backup again, with other dates or in another form

```text
mnemocode re-encode [OPTIONS] (--ask-secrets | --input-file <PATH> | --qr-file <PNG>)
```

The old backup:

- `--ask-secrets`: Ask for the secrets on a private screen
- `--input-file <PATH>`: Read the encoded backup from a file or a folder; - reads standard input
- `--qr-file <PNG>`: Read the encoded record from a QR code in a PNG image
- `--input <TEXT>`: Refused material argument; use --input-file, --qr-file or --ask-secrets
- `--old-dates <DATE ...>`: Refused material argument; use --old-dates-file or --ask-secrets
- `--old-dates-file <PATH>`: Read the old backup's dates from a file or -
- `--old-mode <MODE>`: The mode of the old backup: direct, seedshift or seedshift-legacy
- `--old-format <FORMAT>`: The format of the old backup, 1 to 5 or its name; usually found automatically
- `--words <12|15|18|21|24>`: The words of the seed phrase: read only the codes of so many words
- `--last-word <WORD>`: Refused material argument; use --last-word-file or --ask-secrets
- `--last-word-file <PATH>`: Read the last word Encode named for a seedshift-legacy backup from a file or -

The new backup (else --ask-secrets asks for it first):

- `--mode <MODE>`: direct, seedshift or seedshift-legacy; see mnemocode help modes
- `--dates <DATE ...>`: Refused material argument; use --dates-file or --ask-secrets
- `--dates-file <PATH>`: Read dates from a local UTF-8 file; - reads standard input
- `--format <FORMAT>`: The form of the result, 1 to 5 or its name; default 1 (english)
- `--repair <3|6>`: Add 3 or 6 repair words after the codes

Where the result goes (it always appears in the terminal):

- `--output <PATH>`: Also save the codes in a text file
- `--cards`: Show the color codes as colored cards in the terminal (formats 4 and 5)
- `--qr <PATH>`: Save the result as a QR code in a PNG file
- `--heir-sheet <PATH>`: Also save one sheet that tells heirs how to restore the backup
- `--heir-sheet-size <a5|a6>`: The size of that sheet; default a5
- `--backup-check <yes|no>`: Answer whether to check the written-down backup on the private screen
- `--show-masked-words`: Also show the English words after Seedshift, beside the codes or shares
- `--show-original <words>`: Also show the original seed phrase as English words for visual checking

Cards (formats 3, 4 or 5):

- `--template <ID>`: The card design, by name or number; mnemocode preview --list lists them
- `--pdf <PATH>`: Save the cards as one PDF
- `--cards-dir <NEW_FOLDER>`: Save one file per card in a new folder
- `--images-dir <NEW_FOLDER>`: Save the pages as images in a new folder
- `--image-format <png|jpg>`: Image format for page images and separate cards when requested
- `--page-size <a6|a5|a4|business>`: a6 (default), a5 or a4 for one sheet, business for separate cards
- `--orientation <portrait|landscape>`: Page orientation; works with every page size
- `--card-qr`: Add one QR code with the whole encoded phrase to a collection sheet
- `--card-qr-png`: Also save the QR code of the sheets as a PNG image
- `--qr-hidden`: Store the codes after the QR terminator; ordinary scanners show a contact or --qr-text
- `--qr-text <TEXT>`: Public text for a separate hidden QR PNG
- `--title <TEXT>`: Collection title; default the studio name

Details on the cards (a decoy, random unless given; not needed for recovery):

- `--card-name <TEXT>`: Name on the cards, in Latin letters; invented if omitted
- `--card-role <TEXT>`: Role on the cards; a role that suits the company if omitted
- `--card-company <TEXT>`: Employer printed on the business cards
- `--card-email <TEXT>`: Email; default contact@ at the invented company domain
- `--card-phone <TEXT>`: Phone number, for designs with contact fields
- `--card-website <TEXT>`: Website; default the invented company domain
- `--card-location <TEXT>`: Location; default International
- `--studio-name <TEXT>`: Design studio named on a collection sheet
- `--card-slogan <TEXT>`: Slogan on the sheet; - hides it
- `--card-subtitle <TEXT>`: Subtitle on the sheet; - hides it
- `--card-footer <TEXT>`: Footer on the sheet; - hides it
- `--card-reference-label <TEXT>`: Label before each printed code; default Ref.; - hides it

Shamir shares (see mnemocode help sskr-combine to restore):

- `--sskr`: Split the result into Shamir shares (SSKR) as the last step
- `--threshold <N>`: Shares needed to restore the phrase, at least 2
- `--shares <M>`: Shares to make, N to 16
- `--qr-dir <NEW_FOLDER>`: Save each complete share as a separate PNG QR image
- `--share-format <FORMAT>`: How the shares are shown: ur, words, indexes, unicode, colors, colors-unicode
- `--card-layout <qr|collection|individual>`: How each share is printed; follows the page size if omitted

Confirmation of the seed phrase of the old backup:

- `--recognised`: Answer that you recognise the seed phrase shown, instead of a wallet check

Wallet check that the seed phrase of the old backup must match:

- `--master-fingerprint <HEX>`: The BIP32 master fingerprint, eight hexadecimal digits
- `--bitcoin-address <ADDRESS>`: A Bitcoin address of the wallet, one of the --scan-gap from the selected place
- `--coin-address <ADDRESS>`: An address of the wallet, of any coin, one of the --scan-gap from the place
- `--coin <ID>`: Read --coin-address as this coin's alone, such as ethereum or bitcoin-cash
- `--master-xpub <XPUB>`: The master extended public key
- `--account-xpub <XPUB>`: The extended public key of the selected account
- `--compressed-public-key <HEX>`: A 33-byte compressed public key, one of the --scan-gap from the selected place
- `--wif-file <PATH>`: A private key in WIF form, read from a protected local file
- `--bip39-passphrase-file <PATH>`: The BIP39 passphrase of the wallet, if it has one; the file is secret
- `--network <mainnet|testnet>`: Network of the address or key; default mainnet
- `--account <N>`: Account number; default 0
- `--branch <N>`: 0 for receiving, 1 for change; default 0
- `--index <N>`: The first address number compared; default 0
- `--scan-gap <N>`: Scan N addresses from --index on; default 20

Examples:

```sh
# Dates, the phrase and the new backup asked on the private screen
mnemocode re-encode --ask-secrets --qr-file my-qr.png --old-mode seedshift
# Saved codes masked again with new dates, as colors
mnemocode re-encode --ask-secrets --input-file shifted.txt --mode seedshift --format 5
# The test phrase unmasked as Unicode codes, accepted by its fingerprint (a filter, not proof)
mnemocode re-encode --input-file shifted.txt --old-mode seedshift --old-dates-file old-dates.txt --mode direct --format 3 --master-fingerprint 73c5da0a
# A typed backup split into 3 shares, any 2 of which restore it
mnemocode re-encode --ask-secrets --mode seedshift --sskr --threshold 2 --shares 3
```

## `recover-date`

Find a forgotten digit of a date

```text
mnemocode recover-date [OPTIONS] (--ask-secrets | --dates-file <PATH>) [<RECOVERY CHECK>]
```

The record and the dates:

- `--ask-secrets`: Ask for the secrets on a private screen
- `--input-file <PATH>`: Read the encoded backup from a file or a folder; - reads standard input
- `--qr-file <PNG>`: Read the encoded record from a QR code in a PNG image
- `--input <TEXT>`: Refused material argument; use --input-file, --qr-file or --ask-secrets
- `--dates <PATTERN ...>`: Refused material argument; put patterns in --dates-file or use --ask-secrets
- `--dates-file <PATH>`: Read dates with ? for forgotten digits from a file or -
- `--mode <MODE>`: seedshift or seedshift-legacy
- `--format <FORMAT>`: The record format, 1 to 5 or its name; usually found automatically
- `--words <12|15|18|21|24>`: The words of the seed phrase: read only the codes of so many words

Recovery checks (one of them finds the wallet among the candidates):

- `--master-fingerprint <HEX>`: The BIP32 master fingerprint, eight hexadecimal digits
- `--bitcoin-address <ADDRESS>`: A Bitcoin address of the wallet, one of the --scan-gap from the selected place
- `--coin-address <ADDRESS>`: An address of the wallet, of any coin, one of the --scan-gap from the place
- `--coin <ID>`: Read --coin-address as this coin's alone, such as ethereum or bitcoin-cash
- `--master-xpub <XPUB>`: The master extended public key
- `--account-xpub <XPUB>`: The extended public key of the selected account
- `--compressed-public-key <HEX>`: A 33-byte compressed public key, one of the --scan-gap from the selected place
- `--wif-file <PATH>`: A private key in WIF form, read from a protected local file
- `--bip39-passphrase-file <PATH>`: The BIP39 passphrase of the wallet, if it has one; the file is secret
- `--network <mainnet|testnet>`: Network of the address or key; default mainnet
- `--account <N>`: Account number; default 0
- `--branch <N>`: 0 for receiving, 1 for change; default 0
- `--index <N>`: The first address number compared; default 0
- `--scan-gap <N>`: Scan N addresses from --index on; default 20

Search limits:

- `--max-candidates <N>`: Most combinations a search of dates tries without asking
- `--max-results <N>`: Most candidates shown; default 100
- `--progress-every <N>`: Report progress after every N attempts; default 1000

Candidate list for the Discovery Scanner (docs/CANDIDATES.md):

- `--candidates-file <NEW_FILE>`: Save the candidates as a list: record N is candidate N
- `--candidates-key <AGE1_KEY>`: Encrypt the list to the one-time key the Scanner shows, age1…
- `--candidates-key-file <PATH>`: The same key, read from a text file
- `--candidates-passphrase-file <PATH>`: Encrypt the list with a passphrase of 12 characters or more, read from a file
- `--plaintext-candidates`: Save the list without encryption; anyone with access to it can read the seed phrases

Examples:

```sh
# Record and date patterns on the private screen
mnemocode recover-date --mode seedshift --ask-secrets --format 1 --master-fingerprint 73c5da0a
# Find the forgotten day with the fingerprint
mnemocode recover-date --mode seedshift --input-file shifted.txt --dates-file date-patterns.txt --master-fingerprint 73c5da0a
# The same with the first native SegWit receiving address, m/84'/0'/0'/0/0
mnemocode recover-date --mode seedshift --input-file shifted.txt --dates-file date-patterns.txt --coin-address bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu
```

## `recover-word`

Find forgotten words of a phrase

```text
mnemocode recover-word [OPTIONS] (--ask-secrets | --mnemonic-file <PATH>)
```

The phrase:

- `--ask-secrets`: Ask for the secrets on a private screen
- `--mnemonic-file <PATH>`: Read the phrase from a file; - reads standard input
- `--mnemonic <TEXT>`: Refused material argument; use --mnemonic-file or --ask-secrets
- `--missing-word`: One word is missing, and where is not known

Recovery checks (one of them finds the wallet among the candidates):

- `--master-fingerprint <HEX>`: The BIP32 master fingerprint, eight hexadecimal digits
- `--bitcoin-address <ADDRESS>`: A Bitcoin address of the wallet, one of the --scan-gap from the selected place
- `--coin-address <ADDRESS>`: An address of the wallet, of any coin, one of the --scan-gap from the place
- `--coin <ID>`: Read --coin-address as this coin's alone, such as ethereum or bitcoin-cash
- `--master-xpub <XPUB>`: The master extended public key
- `--account-xpub <XPUB>`: The extended public key of the selected account
- `--compressed-public-key <HEX>`: A 33-byte compressed public key, one of the --scan-gap from the selected place
- `--wif-file <PATH>`: A private key in WIF form, read from a protected local file
- `--bip39-passphrase-file <PATH>`: The BIP39 passphrase of the wallet, if it has one; the file is secret
- `--network <mainnet|testnet>`: Network of the address or key; default mainnet
- `--account <N>`: Account number; default 0
- `--branch <N>`: 0 for receiving, 1 for change; default 0
- `--index <N>`: The first address number compared; default 0
- `--scan-gap <N>`: Scan N addresses from --index on; default 20

Candidate list for the Discovery Scanner (docs/CANDIDATES.md):

- `--candidates-file <NEW_FILE>`: Save the candidates as a list: record N is candidate N
- `--candidates-key <AGE1_KEY>`: Encrypt the list to the one-time key the Scanner shows, age1…
- `--candidates-key-file <PATH>`: The same key, read from a text file
- `--candidates-passphrase-file <PATH>`: Encrypt the list with a passphrase of 12 characters or more, read from a file
- `--plaintext-candidates`: Save the list without encryption; anyone with access to it can read the seed phrases

Examples:

```sh
# The phrase with ? on the private screen
mnemocode recover-word --ask-secrets
# Every word that passes the checksum
mnemocode recover-word --mnemonic-file words-with-marks.txt
# Mark the candidate with this fingerprint
mnemocode recover-word --ask-secrets --master-fingerprint 73c5da0a
# A word missing at an unknown place
mnemocode recover-word --ask-secrets --missing-word
# Every candidate, encrypted for the Discovery Scanner
mnemocode recover-word --ask-secrets --candidates-file ./candidates.age --candidates-key age1…
```

## `sskr-combine`

Restore a phrase from Shamir shares

```text
mnemocode sskr-combine [OPTIONS] (--ask-secrets | --share-file <PATH> | --share-qr <PNG>)
```

Options:

- `--share <TEXT>`: Refused material argument; use --share-file, --share-qr or --ask-secrets
- `--share-file <PATH>`: A file of shares, one per line or with ; between them; may be repeated
- `--share-qr <PNG>`: A QR code of one share in a PNG image; may be repeated
- `--ask-secrets`: Type the shares on the private screen, separated by ;
- `--mode <MODE>`: seedshift or seedshift-legacy, when the phrase was masked before splitting
- `--dates <DATE ...>`: Refused material argument; use --dates-file or --ask-secrets
- `--dates-file <PATH>`: Read dates from a local UTF-8 file; - reads standard input
- `--last-word-file <PATH>`: Read the last word Encode named for seedshift-legacy codes from a file or -
- `--max-tries <N>`: Combinations a share repair may try without asking
- `--max-candidates <N>`: Most combinations a search of dates tries without asking

Wallet check (one of them keeps only the matching phrases):

- `--master-fingerprint <HEX>`: The BIP32 master fingerprint, eight hexadecimal digits
- `--bitcoin-address <ADDRESS>`: A Bitcoin address of the wallet, one of the --scan-gap from the selected place
- `--coin-address <ADDRESS>`: An address of the wallet, of any coin, one of the --scan-gap from the place
- `--coin <ID>`: Read --coin-address as this coin's alone, such as ethereum or bitcoin-cash
- `--master-xpub <XPUB>`: The master extended public key
- `--account-xpub <XPUB>`: The extended public key of the selected account
- `--compressed-public-key <HEX>`: A 33-byte compressed public key, one of the --scan-gap from the selected place
- `--wif-file <PATH>`: A private key in WIF form, read from a protected local file
- `--bip39-passphrase-file <PATH>`: The BIP39 passphrase of the wallet, if it has one; the file is secret
- `--network <mainnet|testnet>`: Network of the address or key; default mainnet
- `--account <N>`: Account number; default 0
- `--branch <N>`: 0 for receiving, 1 for change; default 0
- `--index <N>`: The first address number compared; default 0
- `--scan-gap <N>`: Scan N addresses from --index on; default 20

Candidate list for the Discovery Scanner (docs/CANDIDATES.md):

- `--candidates-file <NEW_FILE>`: Save the candidates as a list: record N is candidate N
- `--candidates-key <AGE1_KEY>`: Encrypt the list to the one-time key the Scanner shows, age1…
- `--candidates-key-file <PATH>`: The same key, read from a text file
- `--candidates-passphrase-file <PATH>`: Encrypt the list with a passphrase of 12 characters or more, read from a file
- `--plaintext-candidates`: Save the list without encryption; anyone with access to it can read the seed phrases

Examples:

```sh
# Shares on the private screen
mnemocode sskr-combine --ask-secrets
# Shares and dates on the private screen, ? for a forgotten digit
mnemocode sskr-combine --ask-secrets --mode seedshift
# Two shares from separate protected files
mnemocode sskr-combine --share-file ./first-share.txt --share-file ./second-share.txt
# Shares from a file
mnemocode sskr-combine --share-file ./selected-shares.txt
# Shares from QR images
mnemocode sskr-combine --share-qr ./first.png --share-qr ./second.png
# Shares of a phrase masked before splitting
mnemocode sskr-combine --share-file ./shares.txt --mode seedshift --dates-file dates.txt
```

## `sskr-export`

Print existing Shamir shares as cards

```text
mnemocode sskr-export [OPTIONS] (--ask-secrets | --share-file <PATH> | --share-qr <PNG>)
```

The shares:

- `--share <TEXT>`: Refused material argument; use --share-file, --share-qr or --ask-secrets
- `--share-file <PATH>`: A file of shares, one per line or with ; between them; may be repeated
- `--share-qr <PNG>`: A QR code of one share in a PNG image; may be repeated
- `--ask-secrets`: Type the shares on the private screen, separated by ;
- `--max-tries <N>`: Combinations a share repair may try without asking
- `--max-candidates <N>`: Most combinations a search of dates tries without asking

Output:

- `--format <FORMAT>`: How the shares are shown (see encode --share-format)
- `--output <NEW_FILE>`: Save the shares, one complete share per line
- `--pdf <PATH>`: Save all shares in one multi-page PDF
- `--cards-dir <NEW_FOLDER>`: Save each share as its own file or folder in a new folder
- `--qr-dir <NEW_FOLDER>`: Save each complete share as a separate PNG QR image
- `--images-dir <NEW_FOLDER>`: Save the pages of all shares as images in a new folder
- `--image-format <png|jpg>`: Image format for page images and separate cards when requested
- `--card-layout <qr|collection|individual>`: How each share is printed; follows the page size if omitted
- `--template <ID>`: The card design; default business-it
- `--page-size <a6|a5|a4|business>`: a6 (default), a5 or a4 for one sheet, business for separate cards
- `--orientation <portrait|landscape>`: Page orientation; works with every page size
- `--card-qr`: Add a QR code of its own share to each collection sheet
- `--card-qr-png`: Also save the QR code of the sheets as a PNG image
- `--qr-hidden`: Store the codes after the QR terminator; ordinary scanners show a contact or --qr-text
- `--qr-text <TEXT>`: Public text for a separate hidden QR PNG

Details on the cards (a decoy, random unless given; not needed for recovery):

- `--card-name <TEXT>`: Name on the cards, in Latin letters; invented if omitted
- `--card-role <TEXT>`: Role on the cards; a role that suits the company if omitted
- `--card-company <TEXT>`: Employer printed on the business cards
- `--card-email <TEXT>`: Email; default contact@ at the invented company domain
- `--card-phone <TEXT>`: Phone number, for designs with contact fields
- `--card-website <TEXT>`: Website; default the invented company domain
- `--card-location <TEXT>`: Location; default International
- `--studio-name <TEXT>`: Design studio named on a collection sheet
- `--card-slogan <TEXT>`: Slogan on the sheet; - hides it
- `--card-subtitle <TEXT>`: Subtitle on the sheet; - hides it
- `--card-footer <TEXT>`: Footer on the sheet; - hides it
- `--card-reference-label <TEXT>`: Label before each printed code; default Ref.; - hides it

Wallet check (one of them keeps only the matching phrases):

- `--master-fingerprint <HEX>`: The BIP32 master fingerprint, eight hexadecimal digits
- `--bitcoin-address <ADDRESS>`: A Bitcoin address of the wallet, one of the --scan-gap from the selected place
- `--coin-address <ADDRESS>`: An address of the wallet, of any coin, one of the --scan-gap from the place
- `--coin <ID>`: Read --coin-address as this coin's alone, such as ethereum or bitcoin-cash
- `--master-xpub <XPUB>`: The master extended public key
- `--account-xpub <XPUB>`: The extended public key of the selected account
- `--compressed-public-key <HEX>`: A 33-byte compressed public key, one of the --scan-gap from the selected place
- `--wif-file <PATH>`: A private key in WIF form, read from a protected local file
- `--bip39-passphrase-file <PATH>`: The BIP39 passphrase of the wallet, if it has one; the file is secret
- `--network <mainnet|testnet>`: Network of the address or key; default mainnet
- `--account <N>`: Account number; default 0
- `--branch <N>`: 0 for receiving, 1 for change; default 0
- `--index <N>`: The first address number compared; default 0
- `--scan-gap <N>`: Scan N addresses from --index on; default 20
- `--mode <MODE>`: seedshift or seedshift-legacy, when the phrase was masked before splitting: check the wallet after the dates
- `--dates <DATE ...>`: Refused material argument; use --dates-file or --ask-secrets
- `--dates-file <PATH>`: Read dates from a local UTF-8 file; - reads standard input
- `--last-word-file <PATH>`: Read the last word Encode named for seedshift-legacy codes from a file or -

Examples:

```sh
# One collection sheet per share
mnemocode sskr-export --share-file ./shares.txt --format colors --cards-dir ./share-cards --card-layout collection --template business-it
# The same on portrait A6 sheets
mnemocode sskr-export --share-file ./shares.txt --format colors --cards-dir ./sskr-a6 --page-size a6 --orientation portrait
# One QR document per share
mnemocode sskr-export --share-file ./shares.txt --format colors --cards-dir ./share-qr --card-layout qr
```

## `sskr-split`

encode --sskr, with --format for the share format

```text
mnemocode sskr-split [OPTIONS] --threshold <N> --shares <M> (--ask-secrets | --mnemonic-file <PATH>)
```

Options:

- `--ask-secrets`: Ask for the secrets on a private screen
- `--mnemonic-file <PATH>`: Read the phrase from a file; - reads standard input
- `--mnemonic <TEXT>`: Refused material argument; use --mnemonic-file or --ask-secrets
- `--mode <MODE>`: direct, seedshift or seedshift-legacy; see mnemocode help modes
- `--dates <DATE ...>`: Refused material argument; use --dates-file or --ask-secrets
- `--dates-file <PATH>`: Read dates from a local UTF-8 file; - reads standard input
- `--threshold <N>`: Shares needed to restore the phrase, at least 2
- `--shares <M>`: Shares to make, N to 16
- `--format <FORMAT>`: The share format; default ur (see encode --share-format)
- `--output <NEW_FILE>`: Save the shares, one per line; never replaces a file
- `--pdf <PATH>`: Save all shares in one PDF
- `--cards-dir <NEW_FOLDER>`: Save each share as its own file or folder in a new folder
- `--qr-dir <NEW_FOLDER>`: Save each complete share as a separate PNG QR image
- `--images-dir <NEW_FOLDER>`: Save the pages as images in a new folder
- `--image-format <png|jpg>`: Image format for page images and separate cards when requested
- `--card-layout <qr|collection|individual>`: How each share is printed; follows the page size if omitted
- `--template <ID>`: The card design, by name or number; mnemocode preview --list lists them
- `--page-size <a6|a5|a4|business>`: a6 (default), a5 or a4 for one sheet, business for separate cards
- `--orientation <portrait|landscape>`: Page orientation; works with every page size
- `--card-qr`: Add a QR code of its own share to each collection sheet
- `--card-qr-png`: Also save the QR code of the sheets as a PNG image
- `--qr-hidden`: Store the codes after the QR terminator; ordinary scanners show a contact or --qr-text
- `--qr-text <TEXT>`: Public text for a separate hidden QR PNG
- `--heir-sheet <PATH>`: Also save one sheet that tells heirs how to restore the backup
- `--heir-sheet-size <a5|a6>`: The size of that sheet; default a5
- `--backup-check <yes|no>`: Answer whether to check the written-down backup on the private screen

Details on the cards (a decoy, random unless given; not needed for recovery):

- `--card-name <TEXT>`: Name on the cards, in Latin letters; invented if omitted
- `--card-role <TEXT>`: Role on the cards; a role that suits the company if omitted
- `--card-company <TEXT>`: Employer printed on the business cards
- `--card-email <TEXT>`: Email; default contact@ at the invented company domain
- `--card-phone <TEXT>`: Phone number, for designs with contact fields
- `--card-website <TEXT>`: Website; default the invented company domain
- `--card-location <TEXT>`: Location; default International
- `--studio-name <TEXT>`: Design studio named on a collection sheet
- `--card-slogan <TEXT>`: Slogan on the sheet; - hides it
- `--card-subtitle <TEXT>`: Subtitle on the sheet; - hides it
- `--card-footer <TEXT>`: Footer on the sheet; - hides it
- `--card-reference-label <TEXT>`: Label before each printed code; default Ref.; - hides it

Examples:

```sh
# The same as encode --sskr with these options
mnemocode sskr-split --ask-secrets --threshold 2 --shares 3 --output ./shares.txt
```

## `stitch`

Hide a phrase in the legend of a cross-stitch pattern

```text
mnemocode stitch (--configure --ask-secrets | --picture <PATH> [--pdf <PATH> | --threshold <N> --shares <M> [--pdf-dir <NEW_FOLDER>]] [OPTIONS] (--ask-secrets | --mnemonic-file <PATH>))
```

The phrase and the dates:

- `--ask-secrets`: Ask for the secrets on a private screen
- `--configure`: Answer the settings on the private screen, the Seedshift dates last
- `--mode <NAME>`: seedshift (default), seedshift-legacy or direct
- `--mnemonic-file <PATH>`: Read the phrase from a file; - reads standard input
- `--mnemonic <TEXT>`: Refused material argument; use --mnemonic-file or --ask-secrets
- `--dates <DATE ...>`: Refused material argument; use --dates-file or --ask-secrets
- `--dates-file <PATH>`: Read dates from a local UTF-8 file; - reads standard input

The pattern:

- `--picture <PATH>`: The picture of the pattern: a PNG, JPEG or WebP file, such as a photograph
- `--stitches-across <N>`: The width of the pattern in stitches, 40 to 500; 200 unless given
- `--fabric <FABRIC>`: Aida's stitches an inch, 6 to 28, or linen-N, linen of N threads an inch stitched over one, N from 20 to 40; 14 (Aida 14) unless given
- `--pdf <PATH>`: Save the pattern: a cover, the floss key and the chart in colour

Shamir shares, a pattern each (see mnemocode help sskr-combine to restore):

- `--threshold <N>`: Shares needed to restore the phrase, at least 2
- `--shares <M>`: Shares to make, N to 16
- `--pdf-dir <NEW_FOLDER>`: With --shares, save one pattern a share in a new folder
- `--qr-dir <NEW_FOLDER>`: With --shares, save each share's legend line as a PNG QR image in a new folder

What else is saved and shown, as for every new backup:

- `--output <PATH>`: Also save the legend as Decode reads it back, one line of text
- `--qr <PATH>`: Save the result as a QR code in a PNG file
- `--qr-hidden`: Store the codes after the QR terminator; ordinary scanners show a contact or --qr-text
- `--qr-text <TEXT>`: Public text for a separate hidden QR PNG
- `--show-original <words>`: Also show the original seed phrase as English words for visual checking
- `--show-masked-words`: Also show the English words after Seedshift, beside the codes or shares
- `--heir-sheet <PATH>`: Also save one sheet that tells heirs how to restore the backup
- `--heir-sheet-size <a5|a6>`: The size of that sheet; default a5

Examples:

```sh
# A pattern of 200 stitches across
mnemocode stitch --ask-secrets --picture cat.jpg --pdf cat-pattern.pdf
# Three patterns, any two of which restore the phrase
mnemocode stitch --ask-secrets --picture cat.jpg --threshold 2 --shares 3 --pdf-dir cat-patterns
# Type the legend's rows, such as 28:1725 25:2163, then the dates
mnemocode decode --ask-secrets
```

## `preview`

Print card designs with a random sample phrase

```text
mnemocode preview (--list | --template <ID> | --all) [OPTIONS]
```

Options:

- `--list`: List the installed designs with their numbers
- `--template <ID>`: The design to draw, by name or number
- `--all`: Draw every design
- `--words <12|15|18|21|24>`: Length of the sample phrase; default 12
- `--pdf <PATH>`: Save the cards as one PDF
- `--cards-dir <NEW_FOLDER>`: Save one file per card in a new folder
- `--images-dir <NEW_FOLDER>`: Save the pages as images in a new folder
- `--image-format <png|jpg>`: Image format for page images and separate cards when requested
- `--page-size <a6|a5|a4|business>`: a6 (default), a5 or a4 for one sheet, business for separate cards
- `--orientation <portrait|landscape>`: Page orientation; works with every page size
- `--card-qr`: Add one QR code with the whole encoded phrase to a collection sheet
- `--title <TEXT>`: Collection title; default the studio name

Details on the cards (a decoy, random unless given; not needed for recovery):

- `--card-name <TEXT>`: Name on the cards, in Latin letters; invented if omitted
- `--card-role <TEXT>`: Role on the cards; a role that suits the company if omitted
- `--card-company <TEXT>`: Employer printed on the business cards
- `--card-email <TEXT>`: Email; default contact@ at the invented company domain
- `--card-phone <TEXT>`: Phone number, for designs with contact fields
- `--card-website <TEXT>`: Website; default the invented company domain
- `--card-location <TEXT>`: Location; default International
- `--studio-name <TEXT>`: Design studio named on a collection sheet
- `--card-slogan <TEXT>`: Slogan on the sheet; - hides it
- `--card-subtitle <TEXT>`: Subtitle on the sheet; - hides it
- `--card-footer <TEXT>`: Footer on the sheet; - hides it
- `--card-reference-label <TEXT>`: Label before each printed code; default Ref.; - hides it

Examples:

```sh
# List the designs
mnemocode preview --list
# Every design in one PDF
mnemocode preview --all --pdf all-previews.pdf
# Every design with a 24-word phrase on A4
mnemocode preview --all --words 24 --page-size a4 --pdf print-previews.pdf
# One design with your own details
mnemocode preview --template business-it --card-name "Alex Morgan" --card-email "alex@example.com" --page-size a6 --pdf my-preview.pdf
# Real 90 x 50 mm cards, one per page
mnemocode preview --template business-it --words 24 --page-size business --pdf card-designs.pdf
# One file per card
mnemocode preview --template business-it --words 24 --cards-dir ./sample-cards
# Every design as JPEG images
mnemocode preview --all --images-dir ./preview-images --image-format jpg
```

## `table`

Look up a word, its number or its Unicode code

```text
mnemocode table (--word <WORD> | --index <N> | --unicode <HEX> | --all | --recovery-guide | --word-lists-dir <PATH>) [--table-format <NAME>] [--output <PATH>]
```

Options (exactly one):

- `--word <WORD>`: An English BIP39 word
- `--index <N>`: A word number, 1 to 2048
- `--unicode <HEX>`: A four-digit Unicode code, such as 5BF6
- `--all`: The whole table: number, word and code, tab-separated for a script
- `--recovery-guide`: Standalone English instructions for manual recovery
- `--word-lists-dir <PATH>`: Full set in a new folder: numbered lists, full mapping and guide

Export:

- `--table-format <NAME>`: With --all: english, chinese (Traditional), unicode or mapping; numbered from 1, its columns lined up with spaces
- `--output <PATH>`: Save the full word list or recovery guide as a UTF-8 text file

Examples:

```sh
# The row of abandon
mnemocode table --word abandon
# The first word
mnemocode table --index 1
# The word with this code
mnemocode table --unicode 5BF6
# All 2,048 rows
mnemocode table --all
# Save the complete English/Chinese/Unicode mapping
mnemocode table --all --table-format mapping --output bip39-mapping.txt
# Save the printable English recovery guide
mnemocode table --recovery-guide --output manual-recovery.md
# Save all dictionaries and the guide in one folder
mnemocode table --word-lists-dir ./recovery-pack
```

## `self-test`

Run the self-test

```text
mnemocode self-test 
```

Examples:

```sh
# Run every check and print the result of each group
mnemocode self-test
```
