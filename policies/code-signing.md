# Code signing policy

*Last updated January 2, 2027*

Download vibeEmu from [GitHub Releases](https://github.com/vulcandth/vibeEmu/releases). Version 1.0.0 includes checksums without an OpenPGP signature. For that release, skip to the checksum commands below. If your release includes `SHA256SUMS.txt.asc`, verify the signature first.

## Verify a download

1. Download the package, `SHA256SUMS.txt` and `SHA256SUMS.txt.asc` from the **same release**.
2. Save the [OpenPGP public key](https://vulcandth.github.io/vibeEmu/code-signing/vibeEmu-release.asc) in the same folder. You can also [check the key on GitHub](https://github.com/vulcandth.gpg).
3. In that folder, use [GnuPG](https://gnupg.org/) to display the key. Check the full primary fingerprint against a copy you trust.

```text
gpg --show-keys --fingerprint vibeEmu-release.asc
```

**Primary fingerprint**

`0405 457C FC0D 21B3 8A90 522C 0261 7209 A0F1 6F4E`

Import the key and check the signature.

```text
gpg --import vibeEmu-release.asc
gpg --verify SHA256SUMS.txt.asc SHA256SUMS.txt
```

Check for a good signature from the key above. GnuPG can warn that it cannot establish who owns a key. Verify its fingerprint before you rely on it.

Finally, calculate the SHA-256 checksum of your file. Replace `FILE` with its name.

| Platform | Command |
| --- | --- |
| Windows PowerShell | `Get-FileHash -Algorithm SHA256 FILE` |
| macOS | `shasum -a 256 FILE` |
| Linux | `sha256sum FILE` |

Compare the result with the line for that file in `SHA256SUMS.txt`. **Stop if the signature fails or the checksum differs.**

## Windows

The 1.0.0 Windows installers and portable players are unsigned. The project uses the certificate below for signed Windows files. Windows may report an unknown publisher and SmartScreen may warn about the download. You can check the signing certificate and checksums without changing your security settings.

**Windows certificate SHA-256**

`988FF791 B74A222D AEDC2092 229AFB21 7A1CE90C C354FE97 35B7CC15 1A90C9B5`

## Android

Android updates use the original signing certificate and package name, `io.github.vulcandth.vibeemu.preview`. The suffix applies to stable releases too. If Android asks you to uninstall first, stop and back up your library. Uninstalling removes local data.

**Android certificate SHA-256**

`FFEEE121 138F6648 C43B512F 7BB66402 7DBBA0DF B5036A70 AADFD889 A13286AE`

## macOS and Linux

The macOS app has an ad hoc signature. Apple has not notarized it. Check the Mac or Linux package against `SHA256SUMS.txt` before opening it.

## Team roles

| Role | Members |
| --- | --- |
| Authors | [vulcandth](https://github.com/vulcandth) |
| Reviewers | [vulcandth](https://github.com/vulcandth) |
| Signing approvers | [vulcandth](https://github.com/vulcandth) |

All team members with repository write access or signing privileges must use multi-factor authentication.

## Review and release process

1. A maintainer reviews contributions from external contributors before merging them.
2. [GitHub Actions](https://github.com/vulcandth/vibeEmu/actions/workflows/build-release-all.yml) builds the players and cores from the [public source repository](https://github.com/vulcandth/vibeEmu).
3. Automated checks verify the build and run the test suite.
4. The signing approver verifies the source revision, build origin and release version.
5. The signing approver checks the downloaded artifacts and authorizes local signing. The Windows installers bundle the signed players.
6. The maintainer verifies the signatures before publishing the release.

vibeEmu does not use its signing privileges to sign unrelated software or third-party binaries.

## Key changes

The maintainer publishes new fingerprints here. For a planned change, the maintainer signs the transition with the existing key when possible. If a key is compromised, the maintainer stops signing with it and posts a warning on the [project repository](https://github.com/vulcandth/vibeEmu).

## Privacy

See the [Privacy policy](https://vulcandth.github.io/vibeEmu/privacy/) for information about local storage and network communication.
