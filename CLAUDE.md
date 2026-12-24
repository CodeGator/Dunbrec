# Dunbrec: instructions for Claude

Read `HANDOFF.md` before working here (status, decisions, traps) and `docs/development.md` (how the
code works). This file holds the rules that must never be missed, above all how to release.

## Always

- **Build on the current version branch** (`0.20.0` and so on). Make no feature branches and
  suggest none. New *version* branches are made only by a release (below).
- **Version branches stay separate.** Never merge, or suggest merging, an older version branch
  into a newer one.
- **Stage files by name** (`git add <paths>`), never `git add -A`: the owner's test projects sit
  inside the repo folder. Check `git status -s` first and leave untracked user folders alone.
- **Don't offer to push**, or say how many commits the branch is ahead. Push only when asked (a
  release is asked for as a whole, below).
- **The handoff stays short:** current status, open work, standing decisions and serious traps;
  replace lines rather than adding sections. The README stays a summary; how-to goes in the in-app
  guide (`guide.rs`), kept in step with what it describes.
- **Say "circuit file" and "project"**, never `.dbr` or `.dbrproj`, in chat and in text the user
  sees.
- **Use the latest stable Rust:** if the pin (`RUST_VERSION` in `check.yml` and `release.yml`) is
  behind `rustc --version`, raise the pin in both (and the handoff's line) rather than changing
  code for the older one.
- **No scripted mouse or keyboard** against the desktop, and no sweeps of personal folders
  (Desktop, Documents, OneDrive), without asking. Window screenshots are fine.
- **Explain technical options plainly and recommend one** before planning it.

## "Release to GitHub"

Means every step below, in order, **without stopping to ask in between**, and without asking for
the next version number. Stop only if a step fails, and say which, or at the signing stop in step 4. The user once found only an
unpublished draft after asking for a release: a release is not done until it is published and the
next branch exists. The steps:

1. **Check.** The tree is clean but for what is meant to go. `cargo fmt --all --check`,
   `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.
   `RUST_VERSION` in both workflows matches `rustc --version` (raise it if not).
2. **Merge the version branch into `main`** and push it as the release:
   `git switch main`, `git pull --ff-only`, `git merge --ff-only <version>`, `git push origin
   main`, then `git push origin main:release`. `main` is kept linear. These pushes use the admin
   bypass of GitHub's rules; Git reports that, which is expected. This starts the **Release**
   workflow.
3. **Wait for both workflows** (`gh run list`, `gh run watch <id>`): the **Release** build, which
   drafts `Dunbrec v<version>`, and the separate **Check** workflow on `main`. A dependency job
   once failed on a withdrawn crate there while the release build passed, so look at both.
4. **Check the draft's assets and checksums** (the installer, the portable zip and
   `SHA256SUMS.txt`): download them into a new, empty folder under `target/` and run
   `sha256sum -c SHA256SUMS.txt` there. Don't run what was downloaded; delete that folder once
   the check has passed.
   **Signing stop (the one place to stop and ask):** installed copies accept an update only if
   `SHA256SUMS.txt` is signed with the maintainer's minisign key, whose passphrase only the owner
   knows and Claude can't type. Ask the owner to run `./tools/sign-release.ps1` in a terminal at
   the repository root (minisign on PATH; `docs/development.md`, "Updates"), and to say when it
   is done. Never ask for the passphrase, and never put the key in CI. Then check that
   `gh release view v<version> --json assets` lists `SHA256SUMS.txt.minisig`. Re-running the
   workflow deletes the signature, so sign again after any rebuild.
5. **Publish it** (only once the signature is on the draft): `gh release edit v<version> --draft=false --latest`. Check the tag
   `v<version>` is on the pushed commit. A published release and its tag can't be changed; if
   something is wrong, raise the version.
6. **Start the next version branch** from `main`: `git switch -c <next> main`, where `<next>` is
   the next minor number unless told otherwise. As its first commit, bump the version without
   asking: `version` under `[workspace.package]` in `Cargo.toml`, `Cargo.lock` (cargo updates it
   on build; check with `cargo metadata --locked`) and the version and branch sentences at the top
   of `HANDOFF.md`. Stage those files by name and **commit** as "Start X.Y.Z: bump the version",
   then **push the branch to GitHub** (`git push -u origin <next>`). The release is not done until
   the bump commit is on GitHub: check with `git status -sb` that the branch is not ahead of
   `origin/<next>`. The release workflow refuses to build while `Cargo.toml` matches a published
   release.
7. **Move open pull requests** to the new branch: `gh pr list`, then `gh pr edit <number> --base
   <next>` for each (contributors open them against the current version branch; Dependabot's come
   to `main`).
8. **Delete the old version branch**, locally and on GitHub; the user has said both are part of
   the release. Only if no open pull request targets it and all its commits are in `main`
   (`git branch --merged main`). GitHub's ruleset "No force push or deletion" (id 28391821) blocks
   deleting it for everyone: add that one branch to the ruleset's exclusions
   (`conditions.ref_name.exclude`, with `gh api -X PUT repos/CodeGator/Dunbrec/rulesets/28391821`),
   delete it (`git push origin --delete <old>`), and **remove the exclusion again, even if
   deleting failed**.
   If the permission system denies editing the exclusions (it has several times), don't work
   around it: do everything else, then tell the user and ask them to say "try again", warning them
   to answer yes to the prompt.
9. **Report** what was published (the link), the checksum and workflow results, which branch is
   current, that the version-bump commit was pushed, and anything left undone.
