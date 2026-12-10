# Roadmap

Plans, not promises. Current capabilities are distinguished from future work below.

## The pages of the wallet tools

Each release carries the WebAssembly files of the pages of the [multi-chain wallet tools](https://github.com/hobby-eng/multi-chain-wallet-tools), one for each page and edition: the transformations, records, cards, cross-stitch patterns, hidden QR records, backups read from the files a page is given, the wallet checks of the twelve coins, and recovery of a forgotten word, of forgotten digits of the dates and of damaged Shamir shares, with the list of candidate phrases for the Discovery Scanner. The pages run these files, so the program and the pages run the same compiled code.

## Repair words in more places

- repair words for a cross-stitch pattern: asked after Seedshift as for codes, never written in the PDF or the legend, so that the pattern still looks like any other; the result shows them apart, in English words and word numbers, to be written down and kept elsewhere, and Decode takes them beside a legend read from a PDF or typed, a row that cannot be read standing for the words it carries;
- repair words for the color forms (Colors, Colors as text): a block of their own, numbered apart, so that the colors of a backup stay as they are and backups made earlier read as before; a color must never read two ways;
- the sheet for heirs names repair words that were written down apart from printed cards;
- the check of a backup just written may take its codes alone as well as the codes with their repair words.

## Shamir shares in groups on the command line

- split a phrase into several groups of shares from the command line and the menu, as the Rust library's `split_groups` and the browser's `splitGroups` already do: a threshold of groups, and each group's own threshold and count.

## Test coverage

- measure the command-line program with its protections on: a profile written continuously stays open, which the isolation refuses, and one written at the exit is lost where the command has closed its file access.

## Faster searches and larger workloads

- speed up recovery of several forgotten words, with the same wallet checks for every supported coin;
- hand very large lists of candidates to the scanner.

## Mobile applications

Android and, where feasible, iOS applications are future work using the same host-neutral Rust library for transformations and recovery; platform adapters provide input, files, randomness, execution and protection. Before implementation, assess each system's memory and process limits, long-running search behaviour, and secret cleanup when the application pauses, stops or is terminated. Establish supported workloads, devices and available memory and process protections from those checks before making compatibility claims. These applications are not part of the current command-line release.
