# Security

Please report security problems privately through
[the advisory form](https://github.com/TachyonConcepts/TachyonJson/security/advisories/new),
not in a public issue. Only the latest release gets fixes.

What counts:

- a string that comes out escaped wrong, so that its content can break out
  of the quotes and change the surrounding JSON;
- output that is not valid JSON for any input that went through the escaping
  path;
- a write past the end of a `TachyonBuffer` or a `Vec`, a read past the end
  of an input, or any other unsound `unsafe`;
- a panic on any input.

What does not: `NoEscape` and `RawJson` write what they are given, unchecked.
That is their whole point. Feeding them user input is a bug in the code that
did it, not in this crate.

"It is only twice as fast as serde_json on my machine" is not a security
problem either. Please open a normal issue for that one.
