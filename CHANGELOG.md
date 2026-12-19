# Changelog

## Unreleased · DotToRemote

- Renamed the project to DotToRemote and the command to `dotrm`. Existing configuration paths, environment variables and reserved protocol keys still work; no migration is triggered.

- Added the starting architecture and delivery plan, source-based CLI reference, security and contributing guides, integration status and an agent skill draft.
- Added offline `dotrm doctor --json`, a versioned build report that is independent of profile configuration and never contacts a service.
- No protocol, capability authorization, dependency, host service or transport configuration changes. See the [measured baseline](docs/baseline.md); two inherited unit failures keep the release gate open.

Dotlink 0.14.3 is the version listed in the extracted source, not a DotToRemote release tag.
