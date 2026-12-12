# Contributing

Small, focused changes are easiest to review: corrodex keeps to a KISS
architecture, and `AGENTS.md` spells out the rules the code follows.

## AI-assisted coding

AI tools are welcome here. You own what you submit: review it, keep the tests
passing, and be able to explain the change. An unreviewed diff nobody can
explain will be sent back.

## Set up

Rust stable is all you need. On Linux the window also needs
`libxkbcommon-dev` and `libwayland-dev` to build, and a Vulkan driver to run.

```sh
cargo run
cargo test
```

## Before sending a patch

- Start with the test: a behavior change gets a failing test that names the
  behavior, then the smallest implementation that passes it.
- Keep the diff small. Deletion before addition, std before crates - ask
  before adding a dependency.
- Run the whole check:

  ```sh
  cargo test
  cargo fmt --check
  cargo check
  ```

- A UI change also gets a headless snapshot:

  ```sh
  cargo run -- --snap /tmp/corrodex.png --scene files --scale 2
  ```

## Commits and pull requests

- Branch from `dev` and open the pull request against `dev`; `main` is the
  release line.
- Conventional Commits, imperative subject, scoped to the narrowest area:
  `fix(auth): ...`. One logical change per commit.
- Sign off and sign your commits: `git commit -s -S`.
- Describe what changed and why in the pull request; screenshots help for UI
  work.

## License

By contributing, you agree that your work is released under the GNU GPL v3
(see `LICENSE`).
