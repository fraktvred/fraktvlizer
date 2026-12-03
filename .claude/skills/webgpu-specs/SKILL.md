---
name: webgpu-specs
description: Download the WebGPU and WGSL specifications and look things up in them. Use when a question turns on exact WGSL or WebGPU rules (uniform buffer layout and alignment, uniformity analysis, builtins, texture formats, validation errors from wgpu) rather than on this repo's own code.
allowed-tools: "Bash(sh .claude/skills/webgpu-specs/download.sh)"
---

Adapted from the wgpu repo's own skill (gfx-rs/wgpu, `.agents/skills/webgpu-specs`).

Run `sh .claude/skills/webgpu-specs/download.sh` from the repo root to download the
WebGPU and WGSL specifications if they are not present or if they have
been updated (it needs `cargo`, `jq` and `curl`).

After the specs are downloaded, search in `target/claude/webgpu-spec.bs`
and `target/claude/wgsl-spec.bs` for relevant sections of the specification.
They are large: grep for the term, then read only the section around it.

Remember that wgpu (and naga, its shader compiler) may lag behind or differ from the
spec draft: when the spec and a wgpu error disagree, the error describes what this app
actually runs on.

When referencing the specifications, prefer to use named anchors rather than
line numbers. For example, to reference the "Object Descriptors" section, which has the
following header:

```
### Object Descriptors ### {#object-descriptors}
```

Use the URL <https://gpuweb.github.io/gpuweb/#object-descriptors> so the user
can click to navigate directly to that section.

For the WGSL specification, the base URL is <https://gpuweb.github.io/gpuweb/wgsl/>.

If necessary, read additional content from the file to find the header preceding
the text you want to reference. You may provide line numbers as additional
context, but always make every effort to provide the user with a clickable link.
