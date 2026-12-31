//! The command line against MnemoCode TS 0.1.0 (RUST-14, CORE-33): every command that the TS
//! repository's `scripts/rust-parity/transcripts.mjs` ran on public inputs, run again, standard
//! output, standard error and the exit status the same byte for byte.

// Test code throughout, so that clippy's allow-*-in-tests keys cover the helpers too.
#![cfg(test)]
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the test writes its public inputs to a folder of its own and runs the program there"
)]

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::Value;

#[path = "common/colour.rs"]
mod colour;

const RECORDED: &str = include_str!("../../../vectors/ts-0.1.0/transcripts-v1.json");

/// What TS's help says that differs here, each by a decision of PLAN.md's "Parity with TS 0.1.0":
/// images need no other program, a missing folder is made, each text input has its own limit, and
/// re-encode asks the new backup first; the stitch command is new, and Decode reads the stitch PDF.
const WRITTEN_IN: [(&str, &str); 43] = [
    // Shares written again with nothing to repair are not called repaired.
    (
        "The repaired shares are the shares as written: they hold",
        "These shares are as they were split: they hold",
    ),
    // Decode names the form it read in the words of the menu.
    (
        "Detected input format: english.\n",
        "Read as English words.\n",
    ),
    (
        "Detected input format: indexes.\n",
        "Read as Word numbers.\n",
    ),
    // The consolidated recovery menu names its current entry in validation errors too.
    (
        "These are the codes of an encoded seed phrase, not its words: Decode numbers, codes or colors back into a seed phrase reads them, with ? for each unread code.",
        "These are the codes of an encoded seed phrase, not its words: Recover a seed phrase from a backup reads them, with ? for each unread code.",
    ),
    // An address names its coins, as every coin whose form it has, and a key's form its Bitcoin
    // profiles; --bitcoin-profile is gone.
    (
        "      --bitcoin-address <ADDRESS>\n          A Bitcoin address of the wallet, one of the --scan-gap from the\n          selected place.\n\n      --coin-address <ADDRESS>\n          An address of another coin, one of the --scan-gap from the place, with\n          --coin.\n\n          Single-key receiving addresses of the coins of mhfe, on their standard\n          paths: Bitcoin Cash, Cosmos, Dash (also Platform), Dogecoin, Ethereum\n          and EVM networks, Ethereum Classic, Injective, Litecoin, Tron, XRP and\n          Zcash (transparent). The address tells its type and network.\n\n      --coin <ID>\n          The coin of --coin-address, such as ethereum, litecoin or\n          bitcoin-cash.\n\n",
        "      --bitcoin-address <ADDRESS>\n          A Bitcoin address of the wallet, one of the --scan-gap from the\n          selected place.\n\n          Its form names its path: 1… BIP44, 3… BIP49, bc1q… BIP84 and bc1p…\n          BIP86.\n\n      --coin-address <ADDRESS>\n          An address of the wallet, of any coin, one of the --scan-gap from the\n          place.\n\n          Single-key receiving addresses on their standard paths: Bitcoin,\n          Bitcoin Cash, Cosmos, Dash (also Platform), Dogecoin, Ethereum and EVM\n          networks, Ethereum Classic, Injective, Litecoin, Tron, XRP and Zcash\n          (transparent). The address tells its coin, type and network. Where\n          coins share a form, as 1…, 3… and 0x… do, the paths of each are\n          searched.\n\n      --coin <ID>\n          Read --coin-address as this coin's alone, such as ethereum or\n          bitcoin-cash.\n\n",
    ),
    (
        "          The same forms as --master-xpub are accepted.\n\n      --compressed-public-key <HEX>\n          A 33-byte compressed public key, one of the --scan-gap from the\n          selected place.\n\n",
        "          The same forms as --master-xpub are accepted. A ypub or upub is looked\n          for at BIP49, a zpub or vpub at BIP84; any other form at BIP44, BIP49,\n          BIP84 and BIP86.\n\n      --compressed-public-key <HEX>\n          A 33-byte compressed public key, one of the --scan-gap from the\n          selected place.\n\n          It is looked for at BIP44, BIP49, BIP84 and BIP86, as a WIF is.\n\n",
    ),
    (
        "      --bitcoin-profile <NAME>\n          auto (default), or a comma-separated list of address types.\n\n          The types are legacy (BIP44), nested-segwit (BIP49), native-segwit\n          (BIP84) and taproot (BIP86), such as native-segwit,taproot, each named\n          once. auto tries all four at the selected place.\n\n",
        "",
    ),
    (
        "      --coin-address <ADDRESS>     An address of another coin, one of the\n                                   --scan-gap from the place, with --coin\n      --coin <ID>                  The coin of --coin-address, such as ethereum,\n                                   litecoin or bitcoin-cash\n",
        "      --coin-address <ADDRESS>     An address of the wallet, of any coin, one of\n                                   the --scan-gap from the place\n      --coin <ID>                  Read --coin-address as this coin's alone,\n                                   such as ethereum or bitcoin-cash\n",
    ),
    (
        "      --bitcoin-profile <NAME>     auto (default), or a comma-separated list of\n                                   address types\n",
        "",
    ),
    (
        "    --dates-file date-patterns.txt \\\n    --bitcoin-address bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu \\\n    --bitcoin-profile native-segwit\n",
        "    --dates-file date-patterns.txt \\\n    --coin-address bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu\n",
    ),
    // SeedStitch (ADR 0010): a command TS does not have.
    (
        "  sskr-export   Print existing Shamir shares as cards\n  preview",
        "  sskr-export   Print existing Shamir shares as cards\n  stitch        Hide a phrase in the legend of a cross-stitch pattern\n  preview",
    ),
    // The corrections of 2026-11-02 (PLAN.md, parity).
    (
        "Standard input must be the terminal; without one, or in a terminal\n          that says TERM=dumb, the command stops at once. Output sent to a file\n          goes there as before.",
        "Standard input and standard error must be the terminal; without them,\n          or in a terminal that says TERM=dumb, the command stops at once.\n          Output sent to a file goes there as before.",
    ),
    (
        "pixels on a side and 8 megapixels",
        "pixels on a side and 2 megapixels",
    ),
    (
        "Needs the Poppler program pdftocairo; PDF files do not. Pages are\n          drawn at 300 dpi. If pdftocairo is missing, MnemoCode says so before\n          it asks for a secret.",
        "Pages are drawn at 300 dpi.",
    ),
    (
        "The file is written into a folder that already exists.",
        "A folder of its path that is missing is made.",
    ),
    (
        "With --ask-secrets the codes are asked first, then at once their dates, then the\nphrase is shown to confirm; only then, unless options give it, the new backup is\nasked, with the questions of Encode in the menu. A backup of the original\nSeedshift with a valid last word keeps nothing of the original last word: give\nit, as you remember it.",
        "With --ask-secrets the new backup is asked first, with the questions of Encode\nin the menu, unless options give it; then the codes, then at once their dates,\nthen the phrase is shown to confirm. A backup of the original Seedshift with a\nvalid last word keeps nothing of the original last word: give it, as you\nremember it.",
    ),
    (
        "(else --ask-secrets asks for it once the phrase is confirmed):",
        "(else --ask-secrets asks for it first):",
    ),
    (
        "Text input may be up to 1 MiB.",
        "The file may be up to 256 bytes.",
    ),
    (
        "Read dates from a local UTF-8 file; - reads standard input.\n",
        "Read dates from a local UTF-8 file; - reads standard input.\n\n          The file may be up to 128 bytes.\n",
    ),
    (
        "Read dates with ? for forgotten digits from a file or -.\n",
        "Read dates with ? for forgotten digits from a file or -.\n\n          The file may be up to 4 KiB.\n",
    ),
    (
        "Read the old backup's dates from a file or -.\n",
        "Read the old backup's dates from a file or -.\n\n          The file may be up to 128 bytes.\n",
    ),
    (
        "Read the encoded record from a file; - reads standard input.\n",
        "Read the encoded record from a file; - reads standard input.\n\n          The file may be up to 64 KiB, or a cross-stitch pattern's PDF, which\n          keeps its legend, up to 64 MiB.\n",
    ),
    (
        "A private key in WIF form, read from a protected local file.\n",
        "A private key in WIF form, read from a protected local file.\n\n          The file may be up to 64 bytes.\n",
    ),
    (
        "The BIP39 passphrase of the wallet, if it has one; the file is secret.\n",
        "The BIP39 passphrase of the wallet, if it has one; the file is secret.\n\n          The file may be up to 4 KiB.\n",
    ),
    // A share file may be a pattern's PDF or hold legend lines; a share's legend says its mode.
    (
        "A file of shares, one per line or with ; between them; may be\n          repeated.\n\n          Use - to read standard input once. ur:sskr/..., Bytewords, word\n          numbers, Unicode codes, colors or colors as Unicode codes are detected\n          automatically; ? marks an unreadable element.\n",
        "A file of shares, one per line or with ; between them; may be\n          repeated.\n\n          Each file may be up to 64 KiB; the PDF of a cross-stitch pattern of a\n          share, up to 64 MiB, gives the share that its legend holds.\n\n          Use - to read standard input once. ur:sskr/..., Bytewords, word\n          numbers, Unicode codes, colors, colors as Unicode codes and the legend\n          lines of patterns of shares are detected automatically; ? marks an\n          unreadable element.\n",
    ),
    (
        "A PDF cannot be read; save the QR code as a PNG image first.\n",
        "A PDF cannot be read; save the QR code as a PNG image first.\n\n          A QR code of the legend line of a cross-stitch pattern of a share is\n          read too.\n",
    ),
    (
        "The mode and the dates are not stored in the shares; give the same\n          ones as for the split.\n",
        "The mode and the dates are not stored in the shares; give the same\n          ones as for the split. The legend of a cross-stitch pattern says\n          whether its phrase was masked, and a restore that says otherwise is\n          refused.\n",
    ),
    (
        "Encrypt the list with a passphrase of 12 characters or more, read from\n          a file.\n",
        "Encrypt the list with a passphrase of 12 characters or more, read from\n          a file.\n\n          The file may be up to 4 KiB.\n",
    ),
    (
        "The same key, read from a text file.\n",
        "The same key, read from a text file.\n\n          The file may be up to 4 KiB.\n",
    ),
    (
        "Read the original final word for seedshift-legacy-valid from a file or\n          -.\n",
        "Read the original final word for seedshift-legacy-valid from a file or\n          -.\n\n          The file may be up to 256 bytes.\n",
    ),
    // 0.2.0's hidden QR records (ADR 0012) and an underscore before a taken file name's number.
    (
        "          Refused material argument; use --mnemonic-file or --ask-secrets.\n\n      --mode <MODE>\n          direct, seedshift or seedshift-legacy; see mnemocode help modes.\n\n          Without --mode, MnemoCode uses seedshift when --dates-file is given\n          and direct otherwise.\n\n      --dates <DATE ...>\n          Refused material argument; use --dates-file or --ask-secrets.\n\n      --dates-file <PATH>\n          Read dates from a local UTF-8 file; - reads standard input.\n\n          The file may be up to 128 bytes.\n\n          Dates are separated by whitespace. recover-date also accepts date\n          patterns in this file. Do not combine it with --ask-secrets, which\n          asks for the dates itself.\n\n          YYYY-MM-DD is also accepted. The order does not matter: the dates are\n          sorted, oldest first. A year always has four digits, 0001 to 9999, so\n          the year 26 is written 0026.\n\n          DD-MM-YYYY, up to one date for every three words: 4, 5, 6, 7 or 8\n          dates for 12, 15, 18, 21 or 24 words. Dates are not written into the\n          encoded record; protect and keep the date file yourself.\n\n          Only one material file option may read standard input in one command;\n          use local files for the other sources.\n\n      --format <FORMAT>\n          The form of the result, 1 to 5 or its name; default 1 (english)\n\n          1 english words, 2 indexes, 3 unicode codes, 4 colors-unicode, 5\n          colors. Formats 1 and 2 need a Seedshift (--mode seedshift with its\n          dates): unmasked, they are the seed phrase itself. Cards need 3, 4 or\n          5. See mnemocode help formats. With --sskr and Seedshift, --format\n          alone shows the complete masked backup beside the shares. The original\n          phrase is shown only as English words, with --show-original words.\n\n      --legacy-valid-last-word\n          In seedshift-legacy mode, end with a last word that passes the\n          checksum.\n\n          A legacy result usually fails the BIP39 checksum. With this option\n          only the checksum bits of the last word are calculated again, as with\n          the same option of the original Seedshift; the record becomes\n          seedshift-legacy-valid. Its decoding lists every possible last word.\n\nWhere the result goes (it always appears in the terminal):\n      --output <PATH>\n          Also save a versioned MNC1 record file.\n\n          The record starts with MNC1:<mode>:<format>:, so decode needs only the\n          file and the dates. Dates are never stored. A taken name is numbered,\n          as record-1.txt, never replaced.\n\n      --cards\n          Show the color codes as colored cards in the terminal (formats 4 and\n          5)\n\n      --qr <PATH>\n          Save the result as a QR code in a PNG file.\n\n          The QR code holds only the encoded data in the selected format: no\n          header, mode, dates or fingerprints. decode --qr-file reads it back.\n\n      --heir-sheet <PATH>\n          Also save one sheet that tells heirs how to restore the backup.\n\n          A PDF of one sheet to print on both sides. The front says what the\n          backup looks like, how many shares restore it and how many dates it\n          needs, and leaves the rest of its room for a hint written by hand; the\n          back gives the steps in the menu and the basics for someone new to\n          wallets. It holds no secret: no codes, no dates, no fingerprint and no\n          places. Not with --legacy-valid-last-word. See Instructions for heirs\n          in the README.\n\n      --heir-sheet-size <a5|a6>\n          The size of that sheet; default a5.\n\n          a5 is the size of a notebook, 148 x 210 mm, with larger print; a6 is\n          the size of a postcard and of the cards, 105 x 148 mm, with small\n          print.\n\n      --backup-check <yes|no>\n          Answer whether to check the written-down backup on the private screen.\n\n          After the result, the private screen offers to type the backup again\n          from what you wrote down, with the dates, and says whether it restores\n          the same phrase. yes starts that check at once; no leaves it out.\n          Without the option it is asked. It needs a terminal, where the private\n          screen shows.\n\n      --show-masked-words\n          Also show the English words after Seedshift, beside the codes or\n          shares.\n\n          The original dates are still needed. In the english format the same\n          words are already shown once.\n\n      --show-original <words>\n          Also show the original seed phrase as English words for visual\n          checking.\n\n          Shown only on the screen, never as codes or added to encoded files, QR\n          images or share files. Keep the original words apart from the backup.\n\nCards (formats 3, 4 or 5):\n      --template <ID>\n          The card design, by name or number; mnemocode preview --list lists\n          them.\n\n      --pdf <PATH>\n          Save the cards as one PDF.\n\n          A folder of its path that is missing is made.\n\n      --cards-dir <NEW_FOLDER>\n          Save one file per card in a new folder.\n\n          Files are named after the number of their card alone, such as 01.pdf,\n          never after its code; each holds only its own code. Use it with\n          --page-size business or without a page size. A taken name is numbered,\n          as cards-1, never replaced; the folder is created only when every card\n          is ready.\n\n      --images-dir <NEW_FOLDER>\n          Save the pages as images in a new folder.\n\n          Pages are drawn at 300 dpi.\n\n      --image-format <png|jpg>\n          Image format for page images and separate cards when requested.\n\n          --images-dir defaults to PNG. --cards-dir defaults to one PDF per\n          card; --image-format selects images instead. jpeg is accepted for jpg.\n          PNG keeps text and QR codes sharp; JPEG uses quality 90. The rounded\n          corners of a separate card are transparent in PNG and white in JPEG.\n\n      --page-size <a6|a5|a4|business>\n          a6 (default), a5 or a4 for one sheet, business for separate cards.\n\n          a6 is 148 x 105 mm, a5 148 x 210 mm and a4 210 x 297 mm: the whole\n          collection on one sheet, scaled to the page, a design proposal that\n          cannot be cut into cards. business gives real 90 x 50 mm cards,\n          numbered, one per page or file. Print at 100% / actual size.\n\n      --orientation <portrait|landscape>\n          Page orientation; works with every page size.\n\n      --card-qr\n          Add one QR code with the whole encoded phrase to a collection sheet.\n\n          Off by default. The QR code holds only the encoded data in the\n          selected format: no header, mode, dates, names or fingerprints.\n          Separate cards never carry a QR code.\n\n          encode and the commands of shares also save the QR code as a PNG image\n          where the sheets go: beside the PDF (cards.pdf gives cards-qr.png), or\n          in their folder; one image per share for Shamir shares. Decode reads\n          it back with --qr-file, Restore with --share-qr. With encode alone,\n          --qr names the image instead. preview only draws it.\n\n      --title <TEXT>\n          Collection title; default the studio name.\n\nDetails on the cards (a decoy, random unless given; not needed for recovery):\n      --card-name <TEXT>\n          Name on the cards, in Latin letters; invented if omitted.\n\n          Spaces, apostrophes and hyphens are allowed. Material sheets print it\n          as the recipient.\n\n      --card-role <TEXT>\n          Role on the cards; a role that suits the company if omitted.\n\n      --card-company <TEXT>\n          Employer printed on the business cards.\n\n      --card-email <TEXT>\n          Email; default contact@ at the invented company domain.\n\n      --card-phone <TEXT>\n          Phone number, for designs with contact fields.\n\n      --card-website <TEXT>\n          Website; default the invented company domain.\n\n      --card-location <TEXT>\n          Location; default International.\n\n      --studio-name <TEXT>\n          Design studio named on a collection sheet.\n\n          Separate from the employer printed on the business cards.\n\n      --card-slogan <TEXT>\n          Slogan on the sheet; - hides it.\n\n      --card-subtitle <TEXT>\n          Subtitle on the sheet; - hides it.\n\n      --card-footer <TEXT>\n          Footer on the sheet; - hides it.\n\n      --card-reference-label <TEXT>\n          Label before each printed code; default Ref.; - hides it.\n\nShamir shares (see mnemocode help sskr-combine to restore):\n      --sskr\n          Split the result into Shamir shares (SSKR) as the last step.\n\n          The shares use the Blockchain Commons SSKR format. Fewer shares than\n          --threshold cannot restore the phrase, but each share still shows the\n          set identifier, the thresholds and the length of the phrase; keep\n          every share private. A BIP39 passphrase, the mode and the dates are\n          not stored in the shares. The legacy modes cannot be used with shares.\n\n          The card options then print the shares as sskr-split does: each file\n          or folder in --cards-dir holds one share, and --card-qr gives each\n          collection sheet a QR code of its own share.\n\n      --threshold <N>\n          Shares needed to restore the phrase, at least 2.\n\n      --shares <M>\n          Shares to make, N to 16.\n\n      --qr-dir <NEW_FOLDER>\n          Save each complete share as a separate PNG QR image.\n\n          Works with every share format without cards. Files are share-1-qr.png,\n          share-2-qr.png and so on; sskr-combine --share-qr reads them. The\n          folder contains all shares: separate them for storage. A taken folder\n          name is numbered, never replaced.\n\n      --share-format <FORMAT>\n          How the shares are shown: ur, words, indexes, unicode, colors,\n          colors-unicode.\n\n          ur (the default) is the standard short form, ur:sskr/...; words writes\n          the same share in standard Bytewords, one English word per byte. Other\n          SSKR programs read both. indexes, unicode, colors and colors-unicode\n          write a share with the signs of --format 2, 3, 5 and 4, so that it\n          looks like that form; sskr-combine then shows the restored backup in\n          that form again. Only MnemoCode reads these. A saved text file holds\n          the shares in the same form.\n\n      --card-layout <qr|collection|individual>\n          How each share is printed; follows the page size if omitted.\n\n          qr: one document with a QR code per share, in any page size.\n          collection: one sheet per share (a6, a5 or a4); --card-qr adds a QR\n          code. individual: numbered business cards without a QR code. Every\n          real card of one share is needed, in numbered order, to rebuild that\n          share; its last card is a decoy and may be left out.\n\n          Cards print shares written in colors or in Unicode codes, one code to\n          a card, with a few decoys after them: a share in colors as its colors,\n          a share in Unicode codes as its codes on cards whose colors only\n          decorate them. Shares in word numbers, Bytewords or ur:sskr have no\n          cards.\n\n",
        "          Refused material argument; use --mnemonic-file or --ask-secrets.\n\n      --mode <MODE>\n          direct, seedshift or seedshift-legacy; see mnemocode help modes.\n\n          Without --mode, MnemoCode uses seedshift when --dates-file is given\n          and direct otherwise.\n\n      --dates <DATE ...>\n          Refused material argument; use --dates-file or --ask-secrets.\n\n      --dates-file <PATH>\n          Read dates from a local UTF-8 file; - reads standard input.\n\n          The file may be up to 128 bytes.\n\n          Dates are separated by whitespace. recover-date also accepts date\n          patterns in this file. Do not combine it with --ask-secrets, which\n          asks for the dates itself.\n\n          YYYY-MM-DD is also accepted. The order does not matter: the dates are\n          sorted, oldest first. A year always has four digits, 0001 to 9999, so\n          the year 26 is written 0026.\n\n          DD-MM-YYYY, up to one date for every three words: 4, 5, 6, 7 or 8\n          dates for 12, 15, 18, 21 or 24 words. Dates are not written into the\n          encoded record; protect and keep the date file yourself.\n\n          Only one material file option may read standard input in one command;\n          use local files for the other sources.\n\n      --format <FORMAT>\n          The form of the result, 1 to 5 or its name; default 1 (english)\n\n          1 english words, 2 indexes, 3 unicode codes, 4 colors-unicode, 5\n          colors. Formats 1 and 2 need a Seedshift (--mode seedshift with its\n          dates): unmasked, they are the seed phrase itself. Cards need 3, 4 or\n          5. See mnemocode help formats. With --sskr and Seedshift, --format\n          alone shows the complete masked backup beside the shares. The original\n          phrase is shown only as English words, with --show-original words.\n\n      --legacy-valid-last-word\n          In seedshift-legacy mode, end with a last word that passes the\n          checksum.\n\n          A legacy result usually fails the BIP39 checksum. With this option\n          only the checksum bits of the last word are calculated again, as with\n          the same option of the original Seedshift; the record becomes\n          seedshift-legacy-valid. Its decoding lists every possible last word.\n\nWhere the result goes (it always appears in the terminal):\n      --output <PATH>\n          Also save a versioned MNC1 record file.\n\n          The record starts with MNC1:<mode>:<format>:, so decode needs only the\n          file and the dates. Dates are never stored. A taken name is numbered,\n          as record_1.txt, never replaced.\n\n      --cards\n          Show the color codes as colored cards in the terminal (formats 4 and\n          5)\n\n      --qr <PATH>\n          Save the result as a QR code in a PNG file.\n\n          Without --qr-hidden, the QR code holds only the encoded data in the\n          selected format: no header, mode, dates or fingerprints. decode\n          --qr-file reads it back.\n\n      --heir-sheet <PATH>\n          Also save one sheet that tells heirs how to restore the backup.\n\n          A PDF of one sheet to print on both sides. The front says what the\n          backup looks like, how many shares restore it and how many dates it\n          needs, and leaves the rest of its room for a hint written by hand; the\n          back gives the steps in the menu and the basics for someone new to\n          wallets. It holds no secret: no codes, no dates, no fingerprint and no\n          places. Not with --legacy-valid-last-word. See Instructions for heirs\n          in the README.\n\n      --heir-sheet-size <a5|a6>\n          The size of that sheet; default a5.\n\n          a5 is the size of a notebook, 148 x 210 mm, with larger print; a6 is\n          the size of a postcard and of the cards, 105 x 148 mm, with small\n          print.\n\n      --backup-check <yes|no>\n          Answer whether to check the written-down backup on the private screen.\n\n          After the result, the private screen offers to type the backup again\n          from what you wrote down, with the dates, and says whether it restores\n          the same phrase. yes starts that check at once; no leaves it out.\n          Without the option it is asked. It needs a terminal, where the private\n          screen shows.\n\n      --show-masked-words\n          Also show the English words after Seedshift, beside the codes or\n          shares.\n\n          The original dates are still needed. In the english format the same\n          words are already shown once.\n\n      --show-original <words>\n          Also show the original seed phrase as English words for visual\n          checking.\n\n          Shown only on the screen, never as codes or added to encoded files, QR\n          images or share files. Keep the original words apart from the backup.\n\nCards (formats 3, 4 or 5):\n      --template <ID>\n          The card design, by name or number; mnemocode preview --list lists\n          them.\n\n      --pdf <PATH>\n          Save the cards as one PDF.\n\n          A folder of its path that is missing is made.\n\n      --cards-dir <NEW_FOLDER>\n          Save one file per card in a new folder.\n\n          Files are named after the number of their card alone, such as 01.pdf,\n          never after its code; each holds only its own code. Use it with\n          --page-size business or without a page size. A taken name is numbered,\n          as cards-1, never replaced; the folder is created only when every card\n          is ready.\n\n      --images-dir <NEW_FOLDER>\n          Save the pages as images in a new folder.\n\n          Pages are drawn at 300 dpi.\n\n      --image-format <png|jpg>\n          Image format for page images and separate cards when requested.\n\n          --images-dir defaults to PNG. --cards-dir defaults to one PDF per\n          card; --image-format selects images instead. jpeg is accepted for jpg.\n          PNG keeps text and QR codes sharp; JPEG uses quality 90. The rounded\n          corners of a separate card are transparent in PNG and white in JPEG.\n\n      --page-size <a6|a5|a4|business>\n          a6 (default), a5 or a4 for one sheet, business for separate cards.\n\n          a6 is 148 x 105 mm, a5 148 x 210 mm and a4 210 x 297 mm: the whole\n          collection on one sheet, scaled to the page, a design proposal that\n          cannot be cut into cards. business gives real 90 x 50 mm cards,\n          numbered, one per page or file. Print at 100% / actual size.\n\n      --orientation <portrait|landscape>\n          Page orientation; works with every page size.\n\n      --card-qr\n          Add one QR code with the whole encoded phrase to a collection sheet.\n\n          Off by default. Without --qr-hidden, the QR code holds only the\n          encoded data in the selected format: no header, mode, dates, names or\n          fingerprints. Separate cards never carry a QR code.\n\n          encode and the commands of shares also save the QR code as a PNG image\n          where the sheets go: beside the PDF (cards.pdf gives cards-qr.png), or\n          in their folder; one image per share for Shamir shares. Decode reads\n          it back with --qr-file, Restore with --share-qr. With encode alone,\n          --qr names the image instead. preview only draws it.\n\n      --qr-hidden\n          Store the codes after the QR terminator; ordinary scanners show a\n          contact or --qr-text.\n\n          This hides the record from ordinary scanning, not from raw-byte\n          analysis. It adds no encryption. Hidden bytes require the original\n          code: re-encoding the visible text loses them.\n\n      --qr-text <TEXT>\n          Public text for a separate hidden QR PNG.\n\n          Do not put masking dates or private material here. PDF codes use the\n          printed contact. Without this option a separate PNG shows a generic\n          contact.\n\n      --title <TEXT>\n          Collection title; default the studio name.\n\nDetails on the cards (a decoy, random unless given; not needed for recovery):\n      --card-name <TEXT>\n          Name on the cards, in Latin letters; invented if omitted.\n\n          Spaces, apostrophes and hyphens are allowed. Material sheets print it\n          as the recipient.\n\n      --card-role <TEXT>\n          Role on the cards; a role that suits the company if omitted.\n\n      --card-company <TEXT>\n          Employer printed on the business cards.\n\n      --card-email <TEXT>\n          Email; default contact@ at the invented company domain.\n\n      --card-phone <TEXT>\n          Phone number, for designs with contact fields.\n\n      --card-website <TEXT>\n          Website; default the invented company domain.\n\n      --card-location <TEXT>\n          Location; default International.\n\n      --studio-name <TEXT>\n          Design studio named on a collection sheet.\n\n          Separate from the employer printed on the business cards.\n\n      --card-slogan <TEXT>\n          Slogan on the sheet; - hides it.\n\n      --card-subtitle <TEXT>\n          Subtitle on the sheet; - hides it.\n\n      --card-footer <TEXT>\n          Footer on the sheet; - hides it.\n\n      --card-reference-label <TEXT>\n          Label before each printed code; default Ref.; - hides it.\n\nShamir shares (see mnemocode help sskr-combine to restore):\n      --sskr\n          Split the result into Shamir shares (SSKR) as the last step.\n\n          The shares use the Blockchain Commons SSKR format. Fewer shares than\n          --threshold cannot restore the phrase, but each share still shows the\n          set identifier, the thresholds and the length of the phrase; keep\n          every share private. A BIP39 passphrase, the mode and the dates are\n          not stored in the shares. The legacy modes cannot be used with shares.\n\n          The card options then print the shares as sskr-split does: each file\n          or folder in --cards-dir holds one share, and --card-qr gives each\n          collection sheet a QR code of its own share.\n\n      --threshold <N>\n          Shares needed to restore the phrase, at least 2.\n\n      --shares <M>\n          Shares to make, N to 16.\n\n      --qr-dir <NEW_FOLDER>\n          Save each complete share as a separate PNG QR image.\n\n          Works with every share format without cards. Files are share-1-qr.png,\n          share-2-qr.png and so on; sskr-combine --share-qr reads them. The\n          folder contains all shares: separate them for storage. A taken folder\n          name is numbered, never replaced.\n\n      --share-format <FORMAT>\n          How the shares are shown: ur, words, indexes, unicode, colors,\n          colors-unicode.\n\n          ur (the default) is the standard short form, ur:sskr/...; words writes\n          the same share in standard Bytewords, one English word per byte. Other\n          SSKR programs read both. indexes, unicode, colors and colors-unicode\n          write a share with the signs of --format 2, 3, 5 and 4, so that it\n          looks like that form; sskr-combine then shows the restored backup in\n          that form again. Only MnemoCode reads these. A saved text file holds\n          the shares in the same form.\n\n      --card-layout <qr|collection|individual>\n          How each share is printed; follows the page size if omitted.\n\n          qr: one document with a QR code per share, in any page size.\n          collection: one sheet per share (a6, a5 or a4); --card-qr adds a QR\n          code. individual: numbered business cards without a QR code. Every\n          real card of one share is needed, in numbered order, to rebuild that\n          share; its last card is a decoy and may be left out.\n\n          Cards print shares written in colors or in Unicode codes, one code to\n          a card, with a few decoys after them: a share in colors as its colors,\n          a share in Unicode codes as its codes on cards whose colors only\n          decorate them. Shares in word numbers, Bytewords or ur:sskr have no\n          cards.\n\n",
    ),
    (
        "                                or --ask-secrets\n      --mode <MODE>             direct, seedshift or seedshift-legacy; see\n                                mnemocode help modes\n      --dates <DATE ...>        Refused material argument; use --dates-file or\n                                --ask-secrets\n      --dates-file <PATH>       Read dates from a local UTF-8 file; - reads\n                                standard input\n      --format <FORMAT>         The form of the result, 1 to 5 or its name;\n                                default 1 (english)\n      --legacy-valid-last-word  In seedshift-legacy mode, end with a last word\n                                that passes the checksum\n\nWhere the result goes (it always appears in the terminal):\n      --output <PATH>            Also save a versioned MNC1 record file\n      --cards                    Show the color codes as colored cards in the\n                                 terminal (formats 4 and 5)\n      --qr <PATH>                Save the result as a QR code in a PNG file\n      --heir-sheet <PATH>        Also save one sheet that tells heirs how to\n                                 restore the backup\n      --heir-sheet-size <a5|a6>  The size of that sheet; default a5\n      --backup-check <yes|no>    Answer whether to check the written-down backup\n                                 on the private screen\n      --show-masked-words        Also show the English words after Seedshift,\n                                 beside the codes or shares\n      --show-original <words>    Also show the original seed phrase as English\n                                 words for visual checking\n\nCards (formats 3, 4 or 5):\n      --template <ID>            The card design, by name or number; mnemocode\n                                 preview --list lists them\n      --pdf <PATH>               Save the cards as one PDF\n      --cards-dir <NEW_FOLDER>   Save one file per card in a new folder\n      --images-dir <NEW_FOLDER>  Save the pages as images in a new folder\n      --image-format <png|jpg>   Image format for page images and separate cards\n                                 when requested\n      --page-size <a6|a5|a4|business>\n                                 a6 (default), a5 or a4 for one sheet, business\n                                 for separate cards\n      --orientation <portrait|landscape>\n                                 Page orientation; works with every page size\n      --card-qr                  Add one QR code with the whole encoded phrase\n                                 to a collection sheet\n",
        "                                or --ask-secrets\n      --mode <MODE>             direct, seedshift or seedshift-legacy; see\n                                mnemocode help modes\n      --dates <DATE ...>        Refused material argument; use --dates-file or\n                                --ask-secrets\n      --dates-file <PATH>       Read dates from a local UTF-8 file; - reads\n                                standard input\n      --format <FORMAT>         The form of the result, 1 to 5 or its name;\n                                default 1 (english)\n      --legacy-valid-last-word  In seedshift-legacy mode, end with a last word\n                                that passes the checksum\n\nWhere the result goes (it always appears in the terminal):\n      --output <PATH>            Also save a versioned MNC1 record file\n      --cards                    Show the color codes as colored cards in the\n                                 terminal (formats 4 and 5)\n      --qr <PATH>                Save the result as a QR code in a PNG file\n      --heir-sheet <PATH>        Also save one sheet that tells heirs how to\n                                 restore the backup\n      --heir-sheet-size <a5|a6>  The size of that sheet; default a5\n      --backup-check <yes|no>    Answer whether to check the written-down backup\n                                 on the private screen\n      --show-masked-words        Also show the English words after Seedshift,\n                                 beside the codes or shares\n      --show-original <words>    Also show the original seed phrase as English\n                                 words for visual checking\n\nCards (formats 3, 4 or 5):\n      --template <ID>            The card design, by name or number; mnemocode\n                                 preview --list lists them\n      --pdf <PATH>               Save the cards as one PDF\n      --cards-dir <NEW_FOLDER>   Save one file per card in a new folder\n      --images-dir <NEW_FOLDER>  Save the pages as images in a new folder\n      --image-format <png|jpg>   Image format for page images and separate cards\n                                 when requested\n      --page-size <a6|a5|a4|business>\n                                 a6 (default), a5 or a4 for one sheet, business\n                                 for separate cards\n      --orientation <portrait|landscape>\n                                 Page orientation; works with every page size\n      --card-qr                  Add one QR code with the whole encoded phrase\n                                 to a collection sheet\n      --qr-hidden                Store the codes after the QR terminator;\n                                 ordinary scanners show a contact or --qr-text\n      --qr-text <TEXT>           Public text for a separate hidden QR PNG\n",
    ),
    (
        "The new backup (else --ask-secrets asks for it first):\n      --mode <MODE>\n          direct, seedshift or seedshift-legacy; see mnemocode help modes.\n\n          Without --mode, MnemoCode uses seedshift when --dates-file is given\n          and direct otherwise.\n\n      --dates <DATE ...>\n          Refused material argument; use --dates-file or --ask-secrets.\n\n      --dates-file <PATH>\n          Read dates from a local UTF-8 file; - reads standard input.\n\n          The file may be up to 128 bytes.\n\n          Dates are separated by whitespace. recover-date also accepts date\n          patterns in this file. Do not combine it with --ask-secrets, which\n          asks for the dates itself.\n\n          YYYY-MM-DD is also accepted. The order does not matter: the dates are\n          sorted, oldest first. A year always has four digits, 0001 to 9999, so\n          the year 26 is written 0026.\n\n          DD-MM-YYYY, up to one date for every three words: 4, 5, 6, 7 or 8\n          dates for 12, 15, 18, 21 or 24 words. Dates are not written into the\n          encoded record; protect and keep the date file yourself.\n\n          Only one material file option may read standard input in one command;\n          use local files for the other sources.\n\n      --format <FORMAT>\n          The form of the result, 1 to 5 or its name; default 1 (english)\n\n          1 english words, 2 indexes, 3 unicode codes, 4 colors-unicode, 5\n          colors. Formats 1 and 2 need a Seedshift (--mode seedshift with its\n          dates): unmasked, they are the seed phrase itself. Cards need 3, 4 or\n          5. See mnemocode help formats. With --sskr and Seedshift, --format\n          alone shows the complete masked backup beside the shares. The original\n          phrase is shown only as English words, with --show-original words.\n\n      --legacy-valid-last-word\n          In seedshift-legacy mode, end with a last word that passes the\n          checksum.\n\n          A legacy result usually fails the BIP39 checksum. With this option\n          only the checksum bits of the last word are calculated again, as with\n          the same option of the original Seedshift; the record becomes\n          seedshift-legacy-valid. Its decoding lists every possible last word.\n\nWhere the result goes (it always appears in the terminal):\n      --output <PATH>\n          Also save a versioned MNC1 record file.\n\n          The record starts with MNC1:<mode>:<format>:, so decode needs only the\n          file and the dates. Dates are never stored. A taken name is numbered,\n          as record-1.txt, never replaced.\n\n      --cards\n          Show the color codes as colored cards in the terminal (formats 4 and\n          5)\n\n      --qr <PATH>\n          Save the result as a QR code in a PNG file.\n\n          The QR code holds only the encoded data in the selected format: no\n          header, mode, dates or fingerprints. decode --qr-file reads it back.\n\n      --heir-sheet <PATH>\n          Also save one sheet that tells heirs how to restore the backup.\n\n          A PDF of one sheet to print on both sides. The front says what the\n          backup looks like, how many shares restore it and how many dates it\n          needs, and leaves the rest of its room for a hint written by hand; the\n          back gives the steps in the menu and the basics for someone new to\n          wallets. It holds no secret: no codes, no dates, no fingerprint and no\n          places. Not with --legacy-valid-last-word. See Instructions for heirs\n          in the README.\n\n      --heir-sheet-size <a5|a6>\n          The size of that sheet; default a5.\n\n          a5 is the size of a notebook, 148 x 210 mm, with larger print; a6 is\n          the size of a postcard and of the cards, 105 x 148 mm, with small\n          print.\n\n      --backup-check <yes|no>\n          Answer whether to check the written-down backup on the private screen.\n\n          After the result, the private screen offers to type the backup again\n          from what you wrote down, with the dates, and says whether it restores\n          the same phrase. yes starts that check at once; no leaves it out.\n          Without the option it is asked. It needs a terminal, where the private\n          screen shows.\n\n      --show-masked-words\n          Also show the English words after Seedshift, beside the codes or\n          shares.\n\n          The original dates are still needed. In the english format the same\n          words are already shown once.\n\n      --show-original <words>\n          Also show the original seed phrase as English words for visual\n          checking.\n\n          Shown only on the screen, never as codes or added to encoded files, QR\n          images or share files. Keep the original words apart from the backup.\n\nCards (formats 3, 4 or 5):\n      --template <ID>\n          The card design, by name or number; mnemocode preview --list lists\n          them.\n\n      --pdf <PATH>\n          Save the cards as one PDF.\n\n          A folder of its path that is missing is made.\n\n      --cards-dir <NEW_FOLDER>\n          Save one file per card in a new folder.\n\n          Files are named after the number of their card alone, such as 01.pdf,\n          never after its code; each holds only its own code. Use it with\n          --page-size business or without a page size. A taken name is numbered,\n          as cards-1, never replaced; the folder is created only when every card\n          is ready.\n\n      --images-dir <NEW_FOLDER>\n          Save the pages as images in a new folder.\n\n          Pages are drawn at 300 dpi.\n\n      --image-format <png|jpg>\n          Image format for page images and separate cards when requested.\n\n          --images-dir defaults to PNG. --cards-dir defaults to one PDF per\n          card; --image-format selects images instead. jpeg is accepted for jpg.\n          PNG keeps text and QR codes sharp; JPEG uses quality 90. The rounded\n          corners of a separate card are transparent in PNG and white in JPEG.\n\n      --page-size <a6|a5|a4|business>\n          a6 (default), a5 or a4 for one sheet, business for separate cards.\n\n          a6 is 148 x 105 mm, a5 148 x 210 mm and a4 210 x 297 mm: the whole\n          collection on one sheet, scaled to the page, a design proposal that\n          cannot be cut into cards. business gives real 90 x 50 mm cards,\n          numbered, one per page or file. Print at 100% / actual size.\n\n      --orientation <portrait|landscape>\n          Page orientation; works with every page size.\n\n      --card-qr\n          Add one QR code with the whole encoded phrase to a collection sheet.\n\n          Off by default. The QR code holds only the encoded data in the\n          selected format: no header, mode, dates, names or fingerprints.\n          Separate cards never carry a QR code.\n\n          encode and the commands of shares also save the QR code as a PNG image\n          where the sheets go: beside the PDF (cards.pdf gives cards-qr.png), or\n          in their folder; one image per share for Shamir shares. Decode reads\n          it back with --qr-file, Restore with --share-qr. With encode alone,\n          --qr names the image instead. preview only draws it.\n",
        "The new backup (else --ask-secrets asks for it first):\n      --mode <MODE>\n          direct, seedshift or seedshift-legacy; see mnemocode help modes.\n\n          Without --mode, MnemoCode uses seedshift when --dates-file is given\n          and direct otherwise.\n\n      --dates <DATE ...>\n          Refused material argument; use --dates-file or --ask-secrets.\n\n      --dates-file <PATH>\n          Read dates from a local UTF-8 file; - reads standard input.\n\n          The file may be up to 128 bytes.\n\n          Dates are separated by whitespace. recover-date also accepts date\n          patterns in this file. Do not combine it with --ask-secrets, which\n          asks for the dates itself.\n\n          YYYY-MM-DD is also accepted. The order does not matter: the dates are\n          sorted, oldest first. A year always has four digits, 0001 to 9999, so\n          the year 26 is written 0026.\n\n          DD-MM-YYYY, up to one date for every three words: 4, 5, 6, 7 or 8\n          dates for 12, 15, 18, 21 or 24 words. Dates are not written into the\n          encoded record; protect and keep the date file yourself.\n\n          Only one material file option may read standard input in one command;\n          use local files for the other sources.\n\n      --format <FORMAT>\n          The form of the result, 1 to 5 or its name; default 1 (english)\n\n          1 english words, 2 indexes, 3 unicode codes, 4 colors-unicode, 5\n          colors. Formats 1 and 2 need a Seedshift (--mode seedshift with its\n          dates): unmasked, they are the seed phrase itself. Cards need 3, 4 or\n          5. See mnemocode help formats. With --sskr and Seedshift, --format\n          alone shows the complete masked backup beside the shares. The original\n          phrase is shown only as English words, with --show-original words.\n\n      --legacy-valid-last-word\n          In seedshift-legacy mode, end with a last word that passes the\n          checksum.\n\n          A legacy result usually fails the BIP39 checksum. With this option\n          only the checksum bits of the last word are calculated again, as with\n          the same option of the original Seedshift; the record becomes\n          seedshift-legacy-valid. Its decoding lists every possible last word.\n\nWhere the result goes (it always appears in the terminal):\n      --output <PATH>\n          Also save a versioned MNC1 record file.\n\n          The record starts with MNC1:<mode>:<format>:, so decode needs only the\n          file and the dates. Dates are never stored. A taken name is numbered,\n          as record_1.txt, never replaced.\n\n      --cards\n          Show the color codes as colored cards in the terminal (formats 4 and\n          5)\n\n      --qr <PATH>\n          Save the result as a QR code in a PNG file.\n\n          Without --qr-hidden, the QR code holds only the encoded data in the\n          selected format: no header, mode, dates or fingerprints. decode\n          --qr-file reads it back.\n\n      --heir-sheet <PATH>\n          Also save one sheet that tells heirs how to restore the backup.\n\n          A PDF of one sheet to print on both sides. The front says what the\n          backup looks like, how many shares restore it and how many dates it\n          needs, and leaves the rest of its room for a hint written by hand; the\n          back gives the steps in the menu and the basics for someone new to\n          wallets. It holds no secret: no codes, no dates, no fingerprint and no\n          places. Not with --legacy-valid-last-word. See Instructions for heirs\n          in the README.\n\n      --heir-sheet-size <a5|a6>\n          The size of that sheet; default a5.\n\n          a5 is the size of a notebook, 148 x 210 mm, with larger print; a6 is\n          the size of a postcard and of the cards, 105 x 148 mm, with small\n          print.\n\n      --backup-check <yes|no>\n          Answer whether to check the written-down backup on the private screen.\n\n          After the result, the private screen offers to type the backup again\n          from what you wrote down, with the dates, and says whether it restores\n          the same phrase. yes starts that check at once; no leaves it out.\n          Without the option it is asked. It needs a terminal, where the private\n          screen shows.\n\n      --show-masked-words\n          Also show the English words after Seedshift, beside the codes or\n          shares.\n\n          The original dates are still needed. In the english format the same\n          words are already shown once.\n\n      --show-original <words>\n          Also show the original seed phrase as English words for visual\n          checking.\n\n          Shown only on the screen, never as codes or added to encoded files, QR\n          images or share files. Keep the original words apart from the backup.\n\nCards (formats 3, 4 or 5):\n      --template <ID>\n          The card design, by name or number; mnemocode preview --list lists\n          them.\n\n      --pdf <PATH>\n          Save the cards as one PDF.\n\n          A folder of its path that is missing is made.\n\n      --cards-dir <NEW_FOLDER>\n          Save one file per card in a new folder.\n\n          Files are named after the number of their card alone, such as 01.pdf,\n          never after its code; each holds only its own code. Use it with\n          --page-size business or without a page size. A taken name is numbered,\n          as cards-1, never replaced; the folder is created only when every card\n          is ready.\n\n      --images-dir <NEW_FOLDER>\n          Save the pages as images in a new folder.\n\n          Pages are drawn at 300 dpi.\n\n      --image-format <png|jpg>\n          Image format for page images and separate cards when requested.\n\n          --images-dir defaults to PNG. --cards-dir defaults to one PDF per\n          card; --image-format selects images instead. jpeg is accepted for jpg.\n          PNG keeps text and QR codes sharp; JPEG uses quality 90. The rounded\n          corners of a separate card are transparent in PNG and white in JPEG.\n\n      --page-size <a6|a5|a4|business>\n          a6 (default), a5 or a4 for one sheet, business for separate cards.\n\n          a6 is 148 x 105 mm, a5 148 x 210 mm and a4 210 x 297 mm: the whole\n          collection on one sheet, scaled to the page, a design proposal that\n          cannot be cut into cards. business gives real 90 x 50 mm cards,\n          numbered, one per page or file. Print at 100% / actual size.\n\n      --orientation <portrait|landscape>\n          Page orientation; works with every page size.\n\n      --card-qr\n          Add one QR code with the whole encoded phrase to a collection sheet.\n\n          Off by default. Without --qr-hidden, the QR code holds only the\n          encoded data in the selected format: no header, mode, dates, names or\n          fingerprints. Separate cards never carry a QR code.\n\n          encode and the commands of shares also save the QR code as a PNG image\n          where the sheets go: beside the PDF (cards.pdf gives cards-qr.png), or\n          in their folder; one image per share for Shamir shares. Decode reads\n          it back with --qr-file, Restore with --share-qr. With encode alone,\n          --qr names the image instead. preview only draws it.\n\n      --qr-hidden\n          Store the codes after the QR terminator; ordinary scanners show a\n          contact or --qr-text.\n\n          This hides the record from ordinary scanning, not from raw-byte\n          analysis. It adds no encryption. Hidden bytes require the original\n          code: re-encoding the visible text loses them.\n\n      --qr-text <TEXT>\n          Public text for a separate hidden QR PNG.\n\n          Do not put masking dates or private material here. PDF codes use the\n          printed contact. Without this option a separate PNG shows a generic\n          contact.\n",
    ),
    (
        "The new backup (else --ask-secrets asks for it first):\n      --mode <MODE>             direct, seedshift or seedshift-legacy; see\n                                mnemocode help modes\n      --dates <DATE ...>        Refused material argument; use --dates-file or\n                                --ask-secrets\n      --dates-file <PATH>       Read dates from a local UTF-8 file; - reads\n                                standard input\n      --format <FORMAT>         The form of the result, 1 to 5 or its name;\n                                default 1 (english)\n      --legacy-valid-last-word  In seedshift-legacy mode, end with a last word\n                                that passes the checksum\n\nWhere the result goes (it always appears in the terminal):\n      --output <PATH>            Also save a versioned MNC1 record file\n      --cards                    Show the color codes as colored cards in the\n                                 terminal (formats 4 and 5)\n      --qr <PATH>                Save the result as a QR code in a PNG file\n      --heir-sheet <PATH>        Also save one sheet that tells heirs how to\n                                 restore the backup\n      --heir-sheet-size <a5|a6>  The size of that sheet; default a5\n      --backup-check <yes|no>    Answer whether to check the written-down backup\n                                 on the private screen\n      --show-masked-words        Also show the English words after Seedshift,\n                                 beside the codes or shares\n      --show-original <words>    Also show the original seed phrase as English\n                                 words for visual checking\n\nCards (formats 3, 4 or 5):\n      --template <ID>            The card design, by name or number; mnemocode\n                                 preview --list lists them\n      --pdf <PATH>               Save the cards as one PDF\n      --cards-dir <NEW_FOLDER>   Save one file per card in a new folder\n      --images-dir <NEW_FOLDER>  Save the pages as images in a new folder\n      --image-format <png|jpg>   Image format for page images and separate cards\n                                 when requested\n      --page-size <a6|a5|a4|business>\n                                 a6 (default), a5 or a4 for one sheet, business\n                                 for separate cards\n      --orientation <portrait|landscape>\n                                 Page orientation; works with every page size\n      --card-qr                  Add one QR code with the whole encoded phrase\n                                 to a collection sheet\n",
        "The new backup (else --ask-secrets asks for it first):\n      --mode <MODE>             direct, seedshift or seedshift-legacy; see\n                                mnemocode help modes\n      --dates <DATE ...>        Refused material argument; use --dates-file or\n                                --ask-secrets\n      --dates-file <PATH>       Read dates from a local UTF-8 file; - reads\n                                standard input\n      --format <FORMAT>         The form of the result, 1 to 5 or its name;\n                                default 1 (english)\n      --legacy-valid-last-word  In seedshift-legacy mode, end with a last word\n                                that passes the checksum\n\nWhere the result goes (it always appears in the terminal):\n      --output <PATH>            Also save a versioned MNC1 record file\n      --cards                    Show the color codes as colored cards in the\n                                 terminal (formats 4 and 5)\n      --qr <PATH>                Save the result as a QR code in a PNG file\n      --heir-sheet <PATH>        Also save one sheet that tells heirs how to\n                                 restore the backup\n      --heir-sheet-size <a5|a6>  The size of that sheet; default a5\n      --backup-check <yes|no>    Answer whether to check the written-down backup\n                                 on the private screen\n      --show-masked-words        Also show the English words after Seedshift,\n                                 beside the codes or shares\n      --show-original <words>    Also show the original seed phrase as English\n                                 words for visual checking\n\nCards (formats 3, 4 or 5):\n      --template <ID>            The card design, by name or number; mnemocode\n                                 preview --list lists them\n      --pdf <PATH>               Save the cards as one PDF\n      --cards-dir <NEW_FOLDER>   Save one file per card in a new folder\n      --images-dir <NEW_FOLDER>  Save the pages as images in a new folder\n      --image-format <png|jpg>   Image format for page images and separate cards\n                                 when requested\n      --page-size <a6|a5|a4|business>\n                                 a6 (default), a5 or a4 for one sheet, business\n                                 for separate cards\n      --orientation <portrait|landscape>\n                                 Page orientation; works with every page size\n      --card-qr                  Add one QR code with the whole encoded phrase\n                                 to a collection sheet\n      --qr-hidden                Store the codes after the QR terminator;\n                                 ordinary scanners show a contact or --qr-text\n      --qr-text <TEXT>           Public text for a separate hidden QR PNG\n",
    ),
    (
        "          A taken name is numbered, as shares-1.pdf, never replaced.\n",
        "          A taken name is numbered, as shares_1.pdf, never replaced.\n",
    ),
    (
        "          The card design; default business-it.\n\n      --page-size <a6|a5|a4|business>\n          a6 (default), a5 or a4 for one sheet, business for separate cards.\n\n          a6 is 148 x 105 mm, a5 148 x 210 mm and a4 210 x 297 mm: the whole\n          collection on one sheet, scaled to the page, a design proposal that\n          cannot be cut into cards. business gives real 90 x 50 mm cards,\n          numbered, one per page or file. Print at 100% / actual size.\n\n      --orientation <portrait|landscape>\n          Page orientation; works with every page size.\n\n      --card-qr\n          Add a QR code of its own share to each collection sheet.\n\n          Each QR code holds only its own share: word numbers, Unicode codes or\n          colors, according to the chosen form.\n",
        "          The card design; default business-it.\n\n      --page-size <a6|a5|a4|business>\n          a6 (default), a5 or a4 for one sheet, business for separate cards.\n\n          a6 is 148 x 105 mm, a5 148 x 210 mm and a4 210 x 297 mm: the whole\n          collection on one sheet, scaled to the page, a design proposal that\n          cannot be cut into cards. business gives real 90 x 50 mm cards,\n          numbered, one per page or file. Print at 100% / actual size.\n\n      --orientation <portrait|landscape>\n          Page orientation; works with every page size.\n\n      --card-qr\n          Add a QR code of its own share to each collection sheet.\n\n          Each QR code holds only its own share: word numbers, Unicode codes or\n          colors, according to the chosen form.\n\n      --qr-hidden\n          Store the codes after the QR terminator; ordinary scanners show a\n          contact or --qr-text.\n\n          This hides the record from ordinary scanning, not from raw-byte\n          analysis. It adds no encryption. Hidden bytes require the original\n          code: re-encoding the visible text loses them.\n\n      --qr-text <TEXT>\n          Public text for a separate hidden QR PNG.\n\n          Do not put masking dates or private material here. PDF codes use the\n          printed contact. Without this option a separate PNG shows a generic\n          contact.\n",
    ),
    (
        "      --template <ID>            The card design; default business-it\n      --page-size <a6|a5|a4|business>\n                                 a6 (default), a5 or a4 for one sheet, business\n                                 for separate cards\n      --orientation <portrait|landscape>\n                                 Page orientation; works with every page size\n      --card-qr                  Add a QR code of its own share to each\n                                 collection sheet\n",
        "      --template <ID>            The card design; default business-it\n      --page-size <a6|a5|a4|business>\n                                 a6 (default), a5 or a4 for one sheet, business\n                                 for separate cards\n      --orientation <portrait|landscape>\n                                 Page orientation; works with every page size\n      --card-qr                  Add a QR code of its own share to each\n                                 collection sheet\n      --qr-hidden                Store the codes after the QR terminator;\n                                 ordinary scanners show a contact or --qr-text\n      --qr-text <TEXT>           Public text for a separate hidden QR PNG\n",
    ),
    (
        "          them.\n\n      --page-size <a6|a5|a4|business>\n          a6 (default), a5 or a4 for one sheet, business for separate cards.\n\n          a6 is 148 x 105 mm, a5 148 x 210 mm and a4 210 x 297 mm: the whole\n          collection on one sheet, scaled to the page, a design proposal that\n          cannot be cut into cards. business gives real 90 x 50 mm cards,\n          numbered, one per page or file. Print at 100% / actual size.\n\n      --orientation <portrait|landscape>\n          Page orientation; works with every page size.\n\n      --card-qr\n          Add a QR code of its own share to each collection sheet.\n\n          Each QR code holds only its own share: word numbers, Unicode codes or\n          colors, according to the chosen form.\n\n",
        "          them.\n\n      --page-size <a6|a5|a4|business>\n          a6 (default), a5 or a4 for one sheet, business for separate cards.\n\n          a6 is 148 x 105 mm, a5 148 x 210 mm and a4 210 x 297 mm: the whole\n          collection on one sheet, scaled to the page, a design proposal that\n          cannot be cut into cards. business gives real 90 x 50 mm cards,\n          numbered, one per page or file. Print at 100% / actual size.\n\n      --orientation <portrait|landscape>\n          Page orientation; works with every page size.\n\n      --card-qr\n          Add a QR code of its own share to each collection sheet.\n\n          Each QR code holds only its own share: word numbers, Unicode codes or\n          colors, according to the chosen form.\n\n      --qr-hidden\n          Store the codes after the QR terminator; ordinary scanners show a\n          contact or --qr-text.\n\n          This hides the record from ordinary scanning, not from raw-byte\n          analysis. It adds no encryption. Hidden bytes require the original\n          code: re-encoding the visible text loses them.\n\n      --qr-text <TEXT>\n          Public text for a separate hidden QR PNG.\n\n          Do not put masking dates or private material here. PDF codes use the\n          printed contact. Without this option a separate PNG shows a generic\n          contact.\n\n",
    ),
    (
        "                                 preview --list lists them\n      --page-size <a6|a5|a4|business>\n                                 a6 (default), a5 or a4 for one sheet, business\n                                 for separate cards\n      --orientation <portrait|landscape>\n                                 Page orientation; works with every page size\n      --card-qr                  Add a QR code of its own share to each\n                                 collection sheet\n",
        "                                 preview --list lists them\n      --page-size <a6|a5|a4|business>\n                                 a6 (default), a5 or a4 for one sheet, business\n                                 for separate cards\n      --orientation <portrait|landscape>\n                                 Page orientation; works with every page size\n      --card-qr                  Add a QR code of its own share to each\n                                 collection sheet\n      --qr-hidden                Store the codes after the QR terminator;\n                                 ordinary scanners show a contact or --qr-text\n      --qr-text <TEXT>           Public text for a separate hidden QR PNG\n",
    ),
    (
        "          Length of the sample phrase; default 12.\n\n      --pdf <PATH>\n          Save the cards as one PDF.\n\n          A folder of its path that is missing is made.\n\n      --cards-dir <NEW_FOLDER>\n          Save one file per card in a new folder.\n\n          Files are named after the number of their card alone, such as 01.pdf,\n          never after its code; each holds only its own code. Use it with\n          --page-size business or without a page size. A taken name is numbered,\n          as cards-1, never replaced; the folder is created only when every card\n          is ready.\n\n      --images-dir <NEW_FOLDER>\n          Save the pages as images in a new folder.\n\n          Pages are drawn at 300 dpi.\n\n      --image-format <png|jpg>\n          Image format for page images and separate cards when requested.\n\n          --images-dir defaults to PNG. --cards-dir defaults to one PDF per\n          card; --image-format selects images instead. jpeg is accepted for jpg.\n          PNG keeps text and QR codes sharp; JPEG uses quality 90. The rounded\n          corners of a separate card are transparent in PNG and white in JPEG.\n\n      --page-size <a6|a5|a4|business>\n          a6 (default), a5 or a4 for one sheet, business for separate cards.\n\n          a6 is 148 x 105 mm, a5 148 x 210 mm and a4 210 x 297 mm: the whole\n          collection on one sheet, scaled to the page, a design proposal that\n          cannot be cut into cards. business gives real 90 x 50 mm cards,\n          numbered, one per page or file. Print at 100% / actual size.\n\n      --orientation <portrait|landscape>\n          Page orientation; works with every page size.\n\n      --card-qr\n          Add one QR code with the whole encoded phrase to a collection sheet.\n\n          Off by default. The QR code holds only the encoded data in the\n          selected format: no header, mode, dates, names or fingerprints.\n          Separate cards never carry a QR code.\n",
        "          Length of the sample phrase; default 12.\n\n      --pdf <PATH>\n          Save the cards as one PDF.\n\n          A folder of its path that is missing is made.\n\n      --cards-dir <NEW_FOLDER>\n          Save one file per card in a new folder.\n\n          Files are named after the number of their card alone, such as 01.pdf,\n          never after its code; each holds only its own code. Use it with\n          --page-size business or without a page size. A taken name is numbered,\n          as cards-1, never replaced; the folder is created only when every card\n          is ready.\n\n      --images-dir <NEW_FOLDER>\n          Save the pages as images in a new folder.\n\n          Pages are drawn at 300 dpi.\n\n      --image-format <png|jpg>\n          Image format for page images and separate cards when requested.\n\n          --images-dir defaults to PNG. --cards-dir defaults to one PDF per\n          card; --image-format selects images instead. jpeg is accepted for jpg.\n          PNG keeps text and QR codes sharp; JPEG uses quality 90. The rounded\n          corners of a separate card are transparent in PNG and white in JPEG.\n\n      --page-size <a6|a5|a4|business>\n          a6 (default), a5 or a4 for one sheet, business for separate cards.\n\n          a6 is 148 x 105 mm, a5 148 x 210 mm and a4 210 x 297 mm: the whole\n          collection on one sheet, scaled to the page, a design proposal that\n          cannot be cut into cards. business gives real 90 x 50 mm cards,\n          numbered, one per page or file. Print at 100% / actual size.\n\n      --orientation <portrait|landscape>\n          Page orientation; works with every page size.\n\n      --card-qr\n          Add one QR code with the whole encoded phrase to a collection sheet.\n\n          Off by default. Without --qr-hidden, the QR code holds only the\n          encoded data in the selected format: no header, mode, dates, names or\n          fingerprints. Separate cards never carry a QR code.\n",
    ),
    (
        "  encode        Write a phrase in another form, masked with dates if given\n",
        "  encode        Write a phrase in another form, masked with dates if given\n  qr-hide       Save an existing record in hidden QR filler bytes\n  qr-open       Extract an exact hidden record from a QR PNG\n",
    ),
    (
        "          Save the list without encryption; it then holds the seed phrases in\n          the open.\n",
        "          Save the list without encryption; anyone with access to it can read\n          the seed phrases.\n",
    ),
    (
        "      --plaintext-candidates        Save the list without encryption; it then\n                                    holds the seed phrases in the open\n",
        "      --plaintext-candidates        Save the list without encryption; anyone\n                                    with access to it can read the seed phrases\n",
    ),
];

/// Whether `args` ask for help: none at all, `help`, `--help` or `-h`.
fn is_help(args: &[&str]) -> bool {
    args.is_empty()
        || args.first() == Some(&"help")
        || args.contains(&"--help")
        || args.contains(&"-h")
}

/// The manual recovery guide as this program bundles it.
const GUIDE: &str = include_str!("../../mnemocode/assets/MANUAL_RECOVERY.md");

/// The anchors of the warnings about the machine itself, which the one that recorded TS did not
/// give: swap that is not encrypted, and memory that the system did not lock.
const MACHINE_WARNINGS: [&str; 2] = ["#unencrypted-swap", "#memory-lock"];

/// Standard error without the warnings about the machine that runs the test, each with its
/// "More:" line, as a CI runner gives them; what the command itself writes stays.
fn without_machine_warnings(text: &str) -> String {
    let mut kept = Vec::new();
    let mut lines = text.split_inclusive('\n').peekable();
    while let Some(line) = lines.next() {
        let next = lines.peek().map_or("", |next| next.trim_end());
        if next.starts_with("More: ")
            && MACHINE_WARNINGS.iter().any(|anchor| next.ends_with(anchor))
        {
            lines.next();
            continue;
        }
        kept.push(line);
    }
    kept.concat()
}

/// What TS wrote for `args`, with this program's version in place of TS's own and the differences
/// written in; recover-word's phrase may be a pattern, which has a limit of its own.
fn expected(args: &[&str], text: &str) -> String {
    let version = env!("CARGO_PKG_VERSION");
    let mut text = text
        .replace("MnemoCode 0.1.0", &format!("MnemoCode {version}"))
        .replace("mnemocode 0.1.0", &format!("mnemocode {version}"));
    if args.contains(&"recover-word") {
        text = text.replace(
            "Text input may be up to 1 MiB.",
            "The file may be up to 32 KiB.",
        );
    }
    // Protected setup, its dates last, is new in Rust; the recorded TS vectors remain unchanged.
    if args.contains(&"encode") {
        text = text.replace(
            "      --mnemonic-file <PATH>    ",
            concat!(
                "      --configure               Answer the settings on the private screen, the\n",
                "                                Seedshift dates last\n",
                "      --mnemonic-file <PATH>    ",
            ),
        );
        text = text.replace(
            "      --mnemonic-file <PATH>\n",
            concat!(
                "      --configure\n",
                "          Answer the settings on the private screen, the Seedshift dates last.\n\n",
                "          Requires --ask-secrets. Encode also accepts --format, or --sskr for\n",
                "          share setup; all remaining settings are asked. The dates come after\n",
                "          where the result is saved, once every other folder is closed to\n",
                "          writing. The start menu uses this order too.\n\n",
                "      --mnemonic-file <PATH>\n",
            ),
        );
    }
    for (recorded, written) in WRITTEN_IN {
        text = text.replace(recorded, written);
    }
    text
}

/// The commands changed on purpose since, each with its standard output, standard error and exit
/// status now. Of the Original Seedshift: a 0.1.0 record named seedshift-legacy-valid reads as the
/// Original Seedshift, --legacy-valid-last-word is gone, and a date search of codes that pass the
/// checksum needs the wallet, as MnemoCode Seedshift's does. A QR code for separate cards, which
/// never carry one, is refused. Shares restored without a mode are said to be read as not masked.
const CHANGED: [(&str, &str, &str, i64); 8] = [
    (
        "sskr-combine --share-file shares.txt",
        RESTORED,
        concat!(
            "No mode was given for these shares: they are read as not masked. If Seedshift was used, this is the masked phrase (decoy), not the wallet's.\n",
            "Original BIP32 master fingerprint (empty BIP39 passphrase): 73c5da0a\n",
        ),
        0,
    ),
    (
        "sskr-combine --share-file marked-shares.txt",
        RESTORED,
        concat!(
            "✓ Marked elements: settled by the shares together\n",
            "No mode was given for these shares: they are read as not masked. If Seedshift was used, this is the masked phrase (decoy), not the wallet's.\n",
            "Share 1: element 4 is 705.\n",
            "Correct the written copy; then check the wallet that comes back.\n",
            "Original BIP32 master fingerprint (empty BIP39 passphrase): 73c5da0a\n",
        ),
        0,
    ),
    (
        "recover-date --input-file masked.txt --mode seedshift-legacy --dates-file pattern.txt --progress-every 2",
        "",
        WALLET_NEEDED,
        1,
    ),
    (
        "decode --input-file legacy-valid.txt --dates-file date.txt",
        "name drip hero method return journey help monitor room earn flavor zoo\n",
        "BIP39 checksum: invalid — dates or input may be wrong.\n",
        0,
    ),
    (
        "recover-date --input-file masked.txt --mode seedshift-legacy --dates-file pattern.txt --max-results 1",
        "",
        WALLET_NEEDED,
        1,
    ),
    (
        "recover-word --mnemonic-file masked.txt --legacy-valid-last-word",
        "",
        LAST_WORD_GONE,
        1,
    ),
    (
        "recover-word --mnemonic-file masked.txt --legacy-valid-last-word --missing-word",
        "",
        LAST_WORD_GONE,
        1,
    ),
    (
        "encode --mnemonic-file phrase.txt --mode direct --format colors --cards-dir out --card-qr",
        "",
        QR_WITHOUT_SHEET,
        1,
    ),
];

/// What a restore of the recorded shares writes.
const RESTORED: &str = "Seed phrase of these shares:\nabandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about\n";

/// The refusal of a date search without the wallet where every date gives a valid phrase.
const WALLET_NEEDED: &str = "mnemocode: This recovery mode can produce checksum-valid candidates for every date. Provide a master fingerprint, address, public key, extended public key, or WIF to identify the intended wallet.\n";

/// The refusal of a QR code for cards that carry none, which TS left out in silence.
const QR_WITHOUT_SHEET: &str = "mnemocode: Separate cards never carry a QR code: add --pdf or --images-dir for a sheet with it.\n";

/// The refusal of the option that is gone.
const LAST_WORD_GONE: &str = "mnemocode: --legacy-valid-last-word is gone: Encode writes the Original Seedshift with a last word that passes the checksum and names the word to remember; Decode takes it with --last-word-file.\n";

// The guide a reader finds in docs/ is the one the program hands out.
#[test]
fn the_bundled_guide_is_the_guide_of_the_documentation() {
    assert!(
        GUIDE == include_str!("../../../docs/MANUAL_RECOVERY.md"),
        "copy docs/MANUAL_RECOVERY.md to crates/mnemocode/assets/"
    );
}

#[test]
fn every_command_writes_what_ts_writes() {
    let recorded: Value = serde_json::from_str(RECORDED).expect("the recorded file is JSON");
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("transcripts");
    // The commands that save need their names free, as they were for TS, on every run.
    let _absent = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("a folder");
    for (name, text) in recorded["files"].as_object().expect("the files") {
        let text = text.as_str().expect("a text");
        fs::write(folder.join(name), text).expect("a file");
    }
    let mut differences = Vec::new();
    for entry in recorded["commands"].as_array().expect("the commands") {
        let args: Vec<&str> = entry["args"]
            .as_array()
            .expect("the arguments")
            .iter()
            .map(|argument| argument.as_str().expect("an argument"))
            .collect();
        let output = colour::plain(&mut Command::new(env!("CARGO_BIN_EXE_mnemocode")))
            .args(&args)
            .current_dir(&folder)
            .stdin(Stdio::null())
            .output()
            .expect("the program runs");
        let name = args.join(" ");
        let written_out = String::from_utf8_lossy(&output.stdout).into_owned();
        // The help of every command was written anew for this version: it keeps TS's first line,
        // the command's summary, and its exit status.
        if is_help(&args) {
            let recorded = expected(&args, entry["stdout"].as_str().expect("standard output"));
            if written_out.lines().next() != recorded.lines().next()
                || !output.stderr.is_empty()
                || output.status.code().map(i64::from) != entry["status"].as_i64()
            {
                differences.push(format!(
                    "{name}: another summary, an error or another status"
                ));
            }
            continue;
        }
        // The recovery guide is the bundled one, which the test above holds to the documentation.
        if name == "table --recovery-guide" {
            if written_out != GUIDE || !output.status.success() {
                differences.push(format!("{name}: not the bundled guide"));
            }
            continue;
        }
        let (out, err, status) = match CHANGED.iter().find(|(changed, ..)| *changed == name) {
            Some(&(_, out, err, status)) => (out.to_owned(), err.to_owned(), Some(status)),
            None => (
                expected(&args, entry["stdout"].as_str().expect("standard output")),
                expected(&args, entry["stderr"].as_str().expect("standard error")),
                entry["status"].as_i64(),
            ),
        };
        // A saved folder is named in full; TS named it as given.
        let err = err.replace(
            "Saved 9 individual card files to: out\n",
            &format!(
                "Saved 9 individual card files to: {}\n",
                folder.join("out").display()
            ),
        );
        let written = (
            written_out,
            without_machine_warnings(&String::from_utf8_lossy(&output.stderr)),
            output.status.code().map(i64::from),
        );
        if written != (out.clone(), err.clone(), status) {
            differences.push(format!(
                "{name}\nwritten: {written:?}\nexpected: {:?}",
                (out, err, status)
            ));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n\n"));
}
