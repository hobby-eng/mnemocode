# 0013. Repair words

Status: accepted, 2026-11-26.

## Context

A backup in word numbers, Unicode codes or English words is read code by code. Before this
decision a wrong or unreadable code could only be found by a search against the BIP39 checksum and
the dates, which grows quickly with each unknown code and cannot say which code was wrong. Printed
cards and handwritten copies lose codes in exactly this way.

The design was agreed with a reviewer before any code (workspace `msg/mnemocode-repair/`, letters
001 to 007): the reviewer recomputed every vector independently and refuted two earlier rules, which
this one replaces. The Reed–Solomon code comes from `reed-solomon-core` (0.3.0 since 2026-12-01, 0.4.0 since 2026-12-07), the workspace's crate,
not from code of MnemoCode's own.

## Decision

A backup may carry r repair words after its k words, r = 3 or 6. A repair word is a word of the same
list of 2,048, so every form that writes one code per word writes repair words the same way. The
stored phrase is unchanged: its first k codes are exactly what a backup without repair words holds.

### The code

`reed-solomon-core`'s code by points over GF(2^11) with the polynomial x^11 + x^2 + 1 (0x805),
threshold k + 1:

| Symbol                                                       | Point    | Written                    |
| ------------------------------------------------------------ | -------- | -------------------------- |
| word i of the stored phrase, from 0                          | i        | yes                        |
| the profile 256·m + k, m = 1 for `direct`, 2 for `seedshift` | 1024     | no: the reader supplies it |
| repair word j, from 0                                        | 2047 − j | yes                        |

- The words are those the backup stores: after the dates in `seedshift`, the phrase itself in
  `direct`. A symbol is the word's index, 0 to 2047, in two bytes, the high byte first.
- The first three repair words are the same for r = 3 and r = 6.
- The profile names the mode and k but not r or the form. A reading in the wrong mode is then one
  wrong symbol of the code word, which the code finds when it has room for it.
- The Original Seedshift's modes have no repair words.

### Where they are written

- Codes in a saved file and in a QR code: the k + r codes apart, in the backup's form. On the
  screen the repair words come apart from the codes, under their own heading, in English words and
  then in the backup's form (owner, 2026-12-09).
  The forms in colours have no repair words, nor do Shamir shares or cross-stitch patterns.
- Printed cards hold the backup's codes alone, and the QR code of their sheets too; the repair words
  are shown apart for the person to write down (owner, 2026-12-09: the agreed design printed them
  on cards, which the first implementation left out without asking).
- The MNC2 record: `MNC2:<mode>:<form>:<k>+<r>:<codes>`, written only with repair words; a record
  without them stays MNC1. The numbers are decimal without a sign or leading zeros; an unknown value
  of any field is refused, never read as plain codes.
- The sheet for heirs names the words and the repair words.

### How they are read

1. The codes are taken place by place, k + r of them; `?` stands for one that cannot be read. The
   count must match. Without a record, the person names r (`decode --repair`, or the menu's question,
   asked only where the count of codes fits a layout with repair words) and the mode where it is
   not direct; the program never picks a layout.
   Codes that nobody named so, all of which agree with 3 or 6 repair words at their end in either
   mode, are not read whole as a phrase: one of 32 such lists passes the BIP39 checksum as another
   phrase. The command line refuses them and names the options; the library and the browser tell
   the host (`BackupReading::unsaid_repair`). The number of words said settles it. Other codes
   agree so by a chance of about one in 2^32.
2. `reed-solomon-core` corrects the code word with the profile supplied, then rebuilds the unreadable
   places of the phrase.
3. The first k words are the stored phrase; its BIP39 checksum and the dates follow as for any
   backup.

The result says what was done (places replaced, places filled) apart from what was checked: m of the
k + r places read, and the margin m − k − 2·d, d the places replaced. At m = k nothing was left to
check with; at a margin of zero after replacements the margin of correction is spent.

Refusals: fewer readable places than k; no list of words within the code's reach; a count that does
not match; a candidate that agrees with another mode. In the last case the program says which mode
the codes agree with and changes no setting: the same input arises when the repair words were
changed.

## Consequences

- Three repair words put right one wrong code and one unreadable, or three unreadable; six put right
  up to three wrong, or six unreadable, or a mix where twice the wrong and once the unreadable come
  to six at most.
- Repair words are as secret as the phrase: any k of the k + r codes give it back. They are not
  Shamir shares; each code reveals 11 bits.
- The code does not certify the header. A wrong mode is found when at least one place more than k
  is readable, and placed when at least two are. A wrong k with the same count of codes passes a clean
  check for exactly 2^−33 of uniformly chosen 12-word lists read as 15 + 3 (2^−66 the other way);
  these are not estimates for real phrases. Beyond the code's reach another list of words is
  possible; the BIP39 checksum adds 4 bits for 12 words and 8 for 24, and only a comparison with the
  wallet confirms the phrase.
- Hidden QR records, which use the same crate's cyclic code for QR's own correction, are unchanged.
- The vectors are in `vectors/repair-words-v1.json`; the startup self-test runs the first of them, the
  bound case and the wrong-mode case. The manual recovery guide carries a helper without
  dependencies.
