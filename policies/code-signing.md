# Code signing policy

*Last updated January 1, 2027*

vibeEmu is an open-source Game Boy and Game Boy Color emulator distributed under the [MIT License](https://github.com/vulcandth/vibeEmu/blob/main/LICENSE).

## Windows code signing

The Windows downloads for [vibeEmu 1.0.0](https://github.com/vulcandth/vibeEmu/releases/tag/app-v1.0.0) are unsigned.
vibeEmu intends to use the [SignPath Foundation](https://signpath.org/) open-source code signing program for future Windows releases.

The following files are eligible for signing on x64 and ARM64.

- The Windows desktop executable (`vibeEmu.exe`).
- The Windows installer.

Only official releases built from the [vibeEmu source repository](https://github.com/vulcandth/vibeEmu) are eligible for signing.

## Team roles

| Role | Members |
| --- | --- |
| Authors | [vulcandth](https://github.com/vulcandth) |
| Reviewers | [vulcandth](https://github.com/vulcandth) |
| Signing approvers | [vulcandth](https://github.com/vulcandth) |

All team members with repository write access or signing privileges must use multi-factor authentication.

## Review and release process

1. A maintainer reviews contributions from external contributors before merging them.
2. [GitHub Actions](https://github.com/vulcandth/vibeEmu/actions/workflows/build-release-windows.yml) builds release binaries from the public source repository.
3. Automated checks verify the build and run the test suite.
4. The signing approver verifies the source revision, build origin and release version.
5. The signing approver manually approves each signing request.
6. The maintainer verifies the signatures before publishing the release.

vibeEmu does not use its signing privileges to sign unrelated software or third-party binaries.

## Other platforms

Android releases use a separate signing key maintained by the project.

This Windows code signing policy does not apply to macOS, Linux, Android or libretro distributions.

## Privacy

See the [Privacy policy](https://vulcandth.github.io/vibeEmu/privacy/) for information about local storage and network communication.
