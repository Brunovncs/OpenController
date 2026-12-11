# Signing the Windows downloads

Unsigned programs make Windows SmartScreen say "Windows protected your PC" and hide the Run
button behind "More info". The release workflow can sign both programs and both installers
through [SignPath](https://about.signpath.io), whose foundation signs open source projects for
free. Until the two secrets below exist, the workflow skips every signing step and the release
goes out unsigned, as before.

## What the workflow does

In the `windows` job of `.github/workflows/release.yml`, for x64 and ARM64 each:

1. After the build and smoke test, `open-controller.exe` and `open-controller-ui.exe` are uploaded
   as a run artifact and sent to SignPath with the `programs` artifact configuration. The signed
   copies replace the built ones, so the zip and the installer carry them.
2. After Inno Setup builds the installer, it is uploaded and sent with the `installer`
   configuration, and the signed one replaces it in `dist/`.
3. The installer's `.sha256` is written only then, so it is the checksum of the file people
   download, which the app's updater checks.

Each request waits for approval in SignPath, for up to 30 minutes. That is four approvals per
release: two architectures, programs then installer. A tag uses the release policy; a run started
by hand (a rehearsal) uses the test policy, whose certificate Windows does not trust, so the
signing steps can be tried without a release.

The workflow reads:

| Name | Kind | Value |
|---|---|---|
| `SIGNPATH_API_TOKEN` | secret | API token of a SignPath user who may submit to the project |
| `SIGNPATH_ORGANIZATION_ID` | secret | The organization's id, from SignPath's settings |
| `SIGNPATH_PROJECT_SLUG` | variable, optional | The project's slug; `OpenController` when unset |
| `SIGNPATH_POLICY_SLUG` | variable, optional | The release policy's slug; `release-signing` when unset |

Both programs carry a version block (`assets/version.rc`) with the product name `OpenController`
and Cargo's version, which SignPath checks against the file metadata restrictions of the project.

What stays unsigned: the uninstaller Inno Setup writes into the installer (`unins000.exe`), which
Inno can only sign with a local `SignTool` while it compiles, and the macOS and Linux packages.

## Asking for the free plan

The SignPath Foundation's terms are at <https://signpath.org/terms>; read them first. As of
December 2026 they ask for:

- an OSI-approved license for every component, with no commercial dual license (MIT, fine);
- no malware or potentially unwanted programs, and an uninstaller (the installer has one);
- a project that is actively maintained and already released in the form to be signed;
- what the program does described on its download page;
- multi-factor authentication on GitHub and on SignPath for everyone on the team;
- builds made from the source in a verifiable way (GitHub Actions, from this repository), and a
  manual approval for every release.

The certificate is issued to SignPath Foundation, so Windows shows **SignPath Foundation** as the
publisher, not OpenController or a person.

Steps:

1. Turn on two-factor authentication on GitHub if it is not on already.
2. Publish a code signing policy on the website, linked from the home page and named "Code
   signing policy" on the download page. The terms ask for this text, with the team's roles:

   > Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by
   > [SignPath Foundation](https://signpath.org).
   >
   > Committers and reviewers: [Brunovncs](https://github.com/Brunovncs). Approvers:
   > [Brunovncs](https://github.com/Brunovncs).
   >
   > Privacy: the window asks GitHub whether there is a new version (Settings, "Check for
   > updates", on by default). Drivers are downloaded from their GitHub releases only when the
   > user installs one, and a report is sent only when the user sends it. Nothing else leaves the
   > computer.

   The terms offer a stock sentence instead ("will not transfer any information to other networked
   systems unless specifically requested"), but it would not be true while the update check is on
   by default, so the policy says what the app does.
3. Fill in the form at <https://signpath.org/apply> with the repository
   (`https://github.com/Brunovncs/OpenController`), the website and the release page.
4. Once accepted, in SignPath:
   - install the SignPath GitHub App on the repository and add it as a trusted build system for
     the project;
   - create the project with the slug `OpenController` (or set `SIGNPATH_PROJECT_SLUG`);
   - check that it has the `test-signing` and `release-signing` policies, and that the release one
     only accepts builds from tags of this repository;
   - add the two artifact configurations below;
   - create a CI user with submitter rights on both policies and copy its API token.
5. On GitHub, Settings, Secrets and variables, Actions: add `SIGNPATH_API_TOKEN` and
   `SIGNPATH_ORGANIZATION_ID`.
6. Run the Release workflow by hand on `main` (it publishes nothing) and approve its test requests
   in SignPath. Then the next tag is signed for real.

## Artifact configurations

The upload step zips what it uploads, so each configuration's root is a `zip-file`.

`programs`:

```xml
<?xml version="1.0" encoding="utf-8"?>
<artifact-configuration xmlns="http://signpath.io/artifact-configuration/v1">
  <zip-file>
    <pe-file path="open-controller.exe" product-name="OpenController">
      <authenticode-sign/>
    </pe-file>
    <pe-file path="open-controller-ui.exe" product-name="OpenController">
      <authenticode-sign/>
    </pe-file>
  </zip-file>
</artifact-configuration>
```

`installer`:

```xml
<?xml version="1.0" encoding="utf-8"?>
<artifact-configuration xmlns="http://signpath.io/artifact-configuration/v1">
  <zip-file>
    <pe-file path="open-controller-*-windows-*-setup.exe">
      <authenticode-sign/>
    </pe-file>
  </zip-file>
</artifact-configuration>
```

The installer's own version block comes from Inno Setup (`AppName`, `VersionInfoVersion`), so its
product name is `OpenController` as well.

## SmartScreen after signing

A signature tells Windows who published the file; SmartScreen also weighs how many people have
run files signed with that certificate. The warning can still show for a while after the first
signed release, and it goes away as downloads build that reputation.
