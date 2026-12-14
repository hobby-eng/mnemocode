# Releasing MnemoCode

A release is built and checked on GitHub and signed on the maintainer's computer. The OpenPGP key
never enters GitHub Actions.

## Release notes

Write `docs/releases/v<version>.md`. It becomes the text of the release; a tag without it fails the
canonical build at once, and no draft is made. In `CHANGELOG.md`, the `Unreleased` heading becomes
the version, as `## 0.3.0`.

## Version

Set the version in the workspace's `Cargo.toml` and run `cargo update --workspace`, so that
`Cargo.lock` follows it. The fuzz workspace and the library consumer keep lockfiles of their own,
which name the workspace's crates with that version too; update them the same way, which moves only
those entries and keeps every other version:

```sh
cargo update --workspace --manifest-path fuzz/Cargo.toml
cargo update --workspace --manifest-path examples/library-consumer/Cargo.toml
```

`cargo xtask check` then holds all three to their lockfiles: it fetches the fuzz workspace and
builds the consumer with `--locked`, and code-rules requires the consumer's lockfile to name each
package as `Cargo.lock` does. Replace the previous version where the documents write it by hand: README.md,
docs/CLI.md and the placeholders of `.github/ISSUE_TEMPLATE/bug_report.yml`. Add the new release
notes to the table of docs/README.md.

## Checks before the tag

Run the release-level checks, one at a time:

```sh
cargo xtask check
cargo xtask release build x86_64-unknown-linux-gnu
cargo xtask verify-executable dist/release/mnemocode-<version>-linux-x64
```

Then measure the line coverage of the tests on Linux with cargo-llvm-cov, using the same tests as
`cargo xtask check`, and record it. `docs/COVERAGE.md` gives the revision, the fingerprint of the
measured sources, the command, the totals for each crate and what the measurement leaves out. The
README states the total and links to that document. Write the profile at the exit, with `%p` and
without `%c` in `LLVM_PROFILE_FILE`: a profile written continuously stays open as a descriptor, which
the isolation refuses, so every command that reads a secret would stop before it. A command that has
closed its own file access by its end cannot write its profile then, so the command-line figure
leaves out what such commands run; `docs/COVERAGE.md` says so.

The canonical Dockerfile accepts an optional `CARGO_BUILD_JOBS` build argument. Set it with
`docker buildx build --build-arg CARGO_BUILD_JOBS=<jobs> ...` to choose Cargo parallelism for
toolchain installation and artifact compilation within the machine's available memory.

Last, push the release commit to a draft branch and run the release workflow on it by hand
(`gh workflow run release.yml --ref <branch>`). It runs everything the tag will run and makes no
draft: the ignored tests in a release build, the fuzzing, the canonical build and its rebuild.
Plain CI runs none of them, so tag only once this run is green.

## Signed tag

Make an annotated tag, signed like the commits with the SSH key that Git is set up with, and push
it:

```sh
TZ=UTC git tag -s v<version> -m "MnemoCode <version>"
git cat-file -p v<version>
git push origin v<version>
```

`git cat-file -p` must show an SSH signature at the end of the tag.

## The release workflow

The tag runs `.github/workflows/release.yml`: the RustSec audit of both lockfiles, which the builds
and the fuzzing wait for, the executables for Linux and Windows and every
page's WebAssembly file in the canonical container (`packaging/Dockerfile.reproducible`), a second
build from no cache compared byte for byte (`cargo xtask reproducible`), the macOS executables on
macOS runners, each of the five executables run on its own system, `cargo xtask features`, every
fuzz target of `fuzz/` for 90 seconds, every check of CI on the tagged commit, then a draft release with `SHA256SUMS` and build attestations. The
imports of the Windows executable are checked on the file that ships. Run by hand on another commit
(`workflow_dispatch`), the workflow does the same and makes no draft. To compare a release with a
build of your own, run `cargo xtask reproducible` on the tagged commit with its files in
`dist/release/`. It builds from the commit's tracked files alone, which `git archive` passes to
the container through a pipe, refuses a file missing from either folder or one more in the rebuilt
one, and checks the `.sha256` file of each job against the files it names, which a release need
not hold. Where `dist/release/` holds a job's `.sha256` file or `SHA256SUMS`, it checks them too,
and it names those it did not find.

## Signing

On the maintainer's computer, with the release key in GnuPG and `gh` logged in:

```sh
cargo xtask sign v<version>
cargo xtask sign v<version> --publish
```

`cargo xtask sign` needs the tag in this clone and a `gh` whose `attestation verify` takes
`--source-digest` (2.104.0 does). It refuses a draft of more than 32 files or with a file over 512
MiB and downloads it into `release-signing-v<version>/`. `SHA256SUMS` must list exactly the eleven
files of a release, each once: the five executables, their five licence files and
`mnemocode-<version>-wasm.tar`; the draft may hold nothing else but an earlier run's signature and
key. Every file must match `SHA256SUMS`. The tag here must name the same commit as GitHub's tag, and
every file and `SHA256SUMS` must have a build attestation of the release workflow for that tag and
commit, made on a GitHub-hosted runner. The task then signs `SHA256SUMS`, checks the signature and
uploads it with the public key. GnuPG asks for the passphrase in the terminal; the task never reads
a private key. Move the folder away before you run it again. The key's fingerprint is
`28FC 51B1 DB80 DF21 0112  8CB3 0EDD 4814 591D D095`.

The wallet-tools pages take their WebAssembly files from `mnemocode-<version>-wasm.tar`.
