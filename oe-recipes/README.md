# OpenEmbedded layer

This layer packages the RustDesk extension for OneKVM. The integrating distro
must set `ONEKVM_COMPONENT_SRCREV`. The layer supports `wrynose` and depends
on the distro-owned `onekvm` layer.

## RustDesk compatibility and releases

The recipe filename sets `PV`. The runtime reads the same version from
`.github/rustdesk-upstream-version` at compile time for peer and relay responses.
The package contains OneKVM's protocol endpoint. It does not ship the desktop
client.

The daily check resolves the upstream release and its pinned `libs/hbb_common`
submodule. It checks the Git blob IDs of `libs/base/protos/message.proto` and
`hbb_common/protos/rendezvous.proto` against the reviewed definitions in
`scripts/check-rustdesk-version.py`. A mismatch stops the update before any
files change, including when only comments changed. Compare both files with
the last reviewed release, check affected fields in `src/protocol.rs` and
update the compatibility tests before accepting new IDs in `REVIEWED`.

Run these checks from the repository root. The first command verifies the
checked-in version. Use `--update` in its place to advance the marker and
rename the recipe together.

```sh
python3 scripts/check-rustdesk-version.py --pinned
python3 -m unittest discover -s tests
cargo test --locked
```

PRs run these checks, build IPKs for all four preview architectures, and
exercise signed installation, direct-IP login, H.264 streaming and removal
on the x86 QEMU image. The direct-IP test uses a protocol probe. Live ID and
relay tests require the separate setup in the [project README](../README.md).

Pushing a tag matching `v<PV>` triggers release signing and publication after
the builds and integration test pass. Configure `ONEKVM_SIGNING_PRIVATE_KEY`
and, if needed, `ONEKVM_SIGNING_PASSPHRASE` in GitHub Actions before tagging.
