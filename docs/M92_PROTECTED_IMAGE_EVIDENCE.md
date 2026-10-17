# M92 protected image evidence

This milestone packages the bounded private playtest binaries and exact locked
dependency notices into a local protected image. It does not qualify or execute a
server. No container was created or run.

## Source and context

- The image context was prepared from package commit
  `079ed794693d04c89fb1413ea21d86ac3e75a46a`, tree
  `fdc0dd4d7bbed13bdd78bf06eb37ef16ef45105d`.
- `PACKAGE_PROVENANCE.json` SHA-256:
  `e8469ba8c61d2905bd240c366d3dcab1c594373be73c9787c0f4905121b4312b`.
- `CONTEXT_SHA256SUMS` SHA-256:
  `bced12bcd4b6c7cb09ef2e704851d82add2815981a5786ab9d0b5f7838befc68`.
- Cargo.lock SHA-256:
  `b99ce3257857889b9b400ae999b4cf4b179c15d8e2852e172415ebdd7b793a0f`.
- Locked notice `SHA256SUMS` SHA-256:
  `fbcdf164bcba0c9d97c6a0192ff631222894f6dd49109695bb0de72c15e89f13`.
- Native-input `SHA256SUMS` SHA-256:
  `5a4101b9c7ea89ffdc8af21cf0376c021167996463bed185f2a71cdee41e07df`.
- Dockerfile SHA-256:
  `b90d3a959769d508fcf1a449cb874d01abdf1191503fcea5762fc09e04ac313f`.

The context contains 460 regular files and occupies 28 MiB. Context preparation
performed compile, link and metadata inspection only with at most two Cargo jobs.
It did not run tests, product code or native code.

## Image build and identity

The build used the reviewed build-only Docker-client override
`/usr/local/bin/docker`, SHA-256
`27f239f97492c434e091a70b41b8796c698f0aa2b6052c6f9c28da4ee7ae888b`.
The client and daemon both reported version `28.4.0`. The exact build command was:

```text
python3 deploy/protected/build-image.py --docker /usr/local/bin/docker --context deploy/protected/build-input --docker-config /tmp/ironleaf-empty-docker-config --tag ironleaf-protected:m92-079ed79 --build-arg IRONLEAF_PACKAGE_COMMIT=079ed794693d04c89fb1413ea21d86ac3e75a46a --build-arg IRONLEAF_PACKAGE_TREE=fdc0dd4d7bbed13bdd78bf06eb37ef16ef45105d
```

The builder enforced network-none, pull-false and no-cache. Both digest-pinned
base images were already available. The Dockerfile has no `RUN` instruction.
The build emitted only two lint warnings for constant `linux/amd64` platform
selectors; those selectors are deliberate input constraints.

- Local tag: `ironleaf-protected:m92-079ed79`.
- Image content ID:
  `sha256:638ec8e9d6d108a63c7be3e2066344fb4998d8adf0305d6dcdd4946dcb26acc9`.
- Image configuration: Linux amd64, user `2626:2626`, working directory
  `/var/lib/ironleaf-playtest`, entrypoint
  `/usr/local/bin/ironleaf-playtest-supervisor`, no command and no volumes.
- The five labels exactly bind the package commit, package tree, package
  provenance hash, product commit and guard manifest.
- `IMAGE_PROVENANCE.json` SHA-256:
  `6d03cd1ae766cc2c459cb36c1467dc524db4b67ba6f7924082f0b031c03d3b03`.

The generated `BUILD_COMMAND.txt` uses the default client path, so it is only a
template. The command above records the actual reviewed override used here.

## Embedded binary identities

- Host: `ce936b8568edadf4c608b75ef8b5b5f024d60c88ebd26d14f7ba7efca62ec39d`.
- Supervisor: `89a7734852cd018112b54e459f55a55c22ef7c3652f5a149fe1405f21e8c3dda`.
- Outer controller: `7653a42bc4be240550c58bb8630b2fc586c89dd3dde00aa47b439d99e131b9f1`.
- Product commit: `7af0a06c48bea2d45f46c413cf7577c1d183f882`.
- Guard manifest:
  `fc5152cf15b5f27496c8bc27b77351758046b835c301d78f2929d2900be3bb1d`.

The image finalizer initially exposed Docker 28's representation of absent
`Cmd` and `Volumes` as JSON `null`. Child tooling commit
`3eecc3a94575970333244ba08387f0e2a9f8befc` makes those absence checks explicit;
it then recorded the existing image through read-only `docker image inspect`.
This tooling-only child did not alter or rebuild the packaged source or image.

## Qualification boundary

No image command, controller, supervisor, host process, test, startup, listener,
native-library call, authentication, client join or gameplay path ran in M92.
There was no container creation, port exposure, external listener, deployment,
Railway mutation, daemon configuration, security-setting change or paid-resource
change. The local image is a packaging input for the still-unrun M91 closed
17-case startup/failure plan. That plan remains subject to exact fixture sealing,
host/daemon review and fresh explicit execution approval.
