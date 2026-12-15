# Contributing to Ghosthand

Thank you for your interest in Ghosthand. This guide explains how to report a problem and how to send a change.

## Report a bug

Open an issue with the Bug report template. Include your Windows version, the Ghosthand version, the steps that cause the problem, and what you expected.

## Suggest a feature

Open an issue with the Feature request template. Describe the test case that the feature helps with.

## Send a pull request

1. Fork the repository and create a branch from `main`.
2. Make your change. Keep each pull request to one topic.
3. Run the checks that CI runs:

   ```powershell
   cargo fmt --check
   cargo clippy --all-targets --locked -- -D warnings
   cargo test --locked
   ```

4. If you change the window, attach a screenshot. `GHOSTHAND_SNAPSHOT` in the README makes one without a manual capture.
5. Use a [Conventional Commits](https://www.conventionalcommits.org) subject, for example `feat: add a pause button`.

## Rules for changes

- A click must never happen while the mouse moves. Any change to the engine in `src/sim.rs` must keep this rule.
- Every text in the window must exist in English and Spanish. Add both with `Lang::pick` in `src/i18n.rs`.
- Ghosthand does not send data over the network. Changes that add network access will not be accepted.

## License

By contributing, you agree that your contribution is released under the MIT License of this project.
