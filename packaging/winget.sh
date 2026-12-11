#!/bin/sh
# Writes the three winget manifests for a release into a folder, ready for a pull request to
# microsoft/winget-pkgs (manifests/b/Brunovncs/OpenController/<version>/).
#   packaging/winget.sh 1.0.1 <x64 setup sha256> <arm64 setup sha256> 2026-12-09 out/
# The checksums are those of the installers on the GitHub release, as its .sha256 files give them.
# packaging/winget/ holds its output for the latest release.
set -eu
version=$1 x64=$2 arm64=$3 date=$4 out=$5
id=Brunovncs.OpenController
url=https://github.com/Brunovncs/OpenController/releases/download/v$version
schema=1.12.0
mkdir -p "$out"
upper() { printf '%s' "$1" | tr 'a-f' 'A-F'; }
for sum in "$x64" "$arm64"; do
    printf '%s' "$sum" | grep -Eqx '[0-9a-fA-F]{64}' || { echo "Not a SHA-256: $sum" >&2; exit 1; }
done

cat > "$out/$id.yaml" <<EOF
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.version.$schema.schema.json

PackageIdentifier: $id
PackageVersion: $version
DefaultLocale: en-US
ManifestType: version
ManifestVersion: $schema
EOF

# Inno Setup, for the current user without administrator rights (PrivilegesRequired=lowest in
# packaging/windows/open-controller.iss). The product code is the installer's AppId with "_is1".
cat > "$out/$id.installer.yaml" <<EOF
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.installer.$schema.schema.json

PackageIdentifier: $id
PackageVersion: $version
Platform:
- Windows.Desktop
MinimumOSVersion: 10.0.0.0
InstallerType: inno
Scope: user
UpgradeBehavior: install
ProductCode: '{6F3C2A1E-8B4D-4E7A-9C51-2D0B7A4F9E13}_is1'
ReleaseDate: $date
AppsAndFeaturesEntries:
- DisplayName: OpenController
  Publisher: Brunovncs
  DisplayVersion: $version
  ProductCode: '{6F3C2A1E-8B4D-4E7A-9C51-2D0B7A4F9E13}_is1'
Installers:
- Architecture: x64
  InstallerUrl: $url/open-controller-$version-windows-x64-setup.exe
  InstallerSha256: $(upper "$x64")
- Architecture: arm64
  InstallerUrl: $url/open-controller-$version-windows-arm64-setup.exe
  InstallerSha256: $(upper "$arm64")
ManifestType: installer
ManifestVersion: $schema
EOF

cat > "$out/$id.locale.en-US.yaml" <<EOF
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.defaultLocale.$schema.schema.json

PackageIdentifier: $id
PackageVersion: $version
PackageLocale: en-US
Publisher: Brunovncs
PublisherUrl: https://github.com/Brunovncs
PublisherSupportUrl: https://github.com/Brunovncs/OpenController/issues
Author: Brunovncs
PackageName: OpenController
PackageUrl: https://opencontroller.com.br
License: MIT
LicenseUrl: https://github.com/Brunovncs/OpenController/blob/main/LICENSE
Copyright: Copyright (c) 2026 Brunovncs
ShortDescription: Any controller, in any game. Shows every controller to games as an Xbox controller.
Description: |-
  OpenController turns every controller on your PC into an Xbox controller that games understand:
  a DualSense, a Switch Pro Controller, Joy-Cons and an 8BitDo, all at once, each as its own player.
  Back paddles and other extra buttons can press Xbox buttons, type keys or play macros, and a
  controller with a gyro can aim.
Moniker: opencontroller
Tags:
- controller
- gamepad
- xinput
- dualsense
- dualshock
- joy-con
- 8bitdo
- gyro
- vigembus
- hidhide
ReleaseNotesUrl: https://github.com/Brunovncs/OpenController/releases/tag/v$version
ManifestType: defaultLocale
ManifestVersion: $schema
EOF
echo "Wrote $out/$id.yaml, .installer.yaml and .locale.en-US.yaml for $version"
