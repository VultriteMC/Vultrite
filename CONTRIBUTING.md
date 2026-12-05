# Contributing to Vultrite MC

Vultrite welcomes bug reports, documentation improvements, tests, and code changes. The [project README](README.md) explains how to build and run the server, and the [architecture guide](https://github.com/VultriteMC/Vultrite-Docs/blob/main/architecture.md) maps the main crates and their entry points.

## Report a bug or suggest a change

Check the [issue tracker](https://github.com/VultriteMC/Vultrite/issues) for related reports before opening a new issue. For a bug, include the Vultrite version or commit, your operating system, the Minecraft edition and version, steps to reproduce, and the expected and actual behavior. Include relevant logs and configuration excerpts with credentials and tokens removed. For a feature request, describe the use case and the behavior you would like to see.

## Set up a development checkout

Install Rust with [rustup](https://rustup.rs/). The repository's `rust-toolchain.toml` selects the toolchain. If you plan to contribute from a fork, fork the repository on GitHub and use your fork's URL in the clone command.

```sh
git clone https://github.com/VultriteMC/Vultrite.git
cd Vultrite
git switch -c describe-your-change
cargo build -p vultrite --bin vultrite
```

## Verify your changes

Start with the server check and run the tests relevant to the crates and behavior you changed. The [CI workflow](.github/workflows/ci.yml) lists the checks used on pull requests.

```sh
cargo check -p vultrite --bin vultrite
cargo test -p vultrite-config
```

The configuration tests above are relevant when changing settings or migrations. For gameplay or networking changes, verify the behavior with the affected Java or Bedrock client versions. For plugin changes, try loading a plugin built against the API or ABI you changed.

## Open a pull request

Commit related changes together and use messages that describe the behavior you changed. Push your branch and open a pull request against `VultriteMC/Vultrite` on `main`. Explain what changed and why, link any related issue, and list the tests or manual checks you ran. Call out changes that affect existing configurations or plugins so reviewers can assess migration needs.

See [LICENSE](LICENSE) and [NOTICE](NOTICE) for the project's license and attribution information.
