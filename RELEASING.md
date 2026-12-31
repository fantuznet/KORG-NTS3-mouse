# Releasing NTS-3 Mouse

The Desktop adapter workflow tests all three platforms. The Mac job builds
both slices, signs locally with an ad-hoc signature, unpacks the exact ZIP
and makes a temporary disk image. It copies the app off that image, ejects
the volume and opens isolated Mouse, Draw and Pad + FX previews from each download.
Pull requests need no Apple account. Never distribute the trial image.

## Developer ID release

1. Review the changes, including the signing scripts. After merging, check
   the successful **push** run on main and record its ID and commit. Check
   the version in Cargo.toml. Create a matching version tag at this exact
   commit and leave main there during signing.
2. Configure the GitHub environment `apple-signing` with a required reviewer,
   no administrator bypass and a deployment rule for the exact release tag
   only. Check the rule type is **tag**. Do this before installing secrets.
   Provide these as environment secrets only.

   | Name | Value |
   | --- | --- |
   | APPLE_CERTIFICATE_P12 | Base64 of an encrypted Developer ID Application identity |
   | APPLE_CERTIFICATE_PASSWORD | Password for that PKCS#12 |
   | APPLE_SIGN_ID | 40 hexadecimal characters identifying the certificate (SHA-1) |
   | APPLE_TEAM_ID | Developer team identifier |
   | APPLE_API_ISSUER | App Store Connect team key issuer UUID |
   | APPLE_API_KEY_ID | Team key identifier |
   | APPLE_API_KEY_P8 | App Store Connect private key in PEM or Base64 of PEM |

3. Run **Notarize NTS-3 Mouse** manually on the tag with the main build ID.
   Review the plan, tag, commit, CI run and Mac artifact digest before approving
   the environment. Only the signing step receives credentials. The job uses
   a temporary keychain and signs the universal app with hardened runtime.
   It waits for Apple acceptance, staples and checks the ticket, then makes
   the ZIP and a signed DMG from that same app. The disk image needs its
   own accepted submission and stapled ticket.
4. Remove temporary environment secrets after signing and confirm the secret
   list is empty. Verification runs separately without signing credentials.
   Check both native jobs, Intel and Apple Silicon, for successful Gatekeeper,
   ticket, mounted volume, file comparison and installed preview checks.
   Retry unavailable verification runners with the same signed artifact.
   An unassigned runner or a pending Apple result is not a pass.
5. Use the original Windows and Linux archives from the recorded build
   and **only** the verified ZIP and DMG from the notarization run.
   Check manifest.json against the tag, commit, run IDs, artifact digest,
   two Apple acceptance IDs and download hashes. Keep that manifest internal.
   Stage a draft release with the four versioned files and SHA256SUMS.
   Confirm the assets, hashes and links before publishing, then repeat the
   checks against public downloads.

The signing workflow has read-only repository access and cannot publish.
If a check fails, hold the release. Never replace the tag of a published
version. The simulator never grants Accessibility or exercises a physical
kit, so record hardware tests separately.
