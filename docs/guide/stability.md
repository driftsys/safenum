# What a version promises

SafeNum follows [Semantic Versioning](https://semver.org). This page says what
that means for a library whose contract is the value it returns, not only the
signature of its functions.

## What counts as a breaking change

Before 1.0 a breaking change raises the minor version (0.2 to 0.3); from 1.0 it
raises the major version.

| Change                                                                              | Kind         |
| ----------------------------------------------------------------------------------- | ------------ |
| A public item removed or renamed, or its signature changed                          | Breaking     |
| A domain narrowed: `None` where a value was returned                                | Breaking     |
| A domain widened: a value where `None` was returned                                 | Breaking     |
| A stated error bound loosened                                                       | Breaking     |
| A bound on a format parameter tightened, so that a type that compiled is refused    | Breaking     |
| A correctly rounded result changed                                                  | Bug fix      |
| A faithful result changed within its stated bound (the other neighbour is returned) | Not breaking |
| A stated error bound tightened                                                      | Not breaking |
| A new operation, type or trait implementation                                       | Not breaking |
| The minimum Rust version raised                                                     | Not breaking |
| The cost of an operation changed                                                    | Not breaking |

Three of these rows need a word.

**A correctly rounded result has one right value.** The exact operations (sum,
product, quotient, conversion, square root, interpolation) return the rounding
of the exact result in the mode asked for. A release that changes such a value
corrects an error, and the changelog names it as a fix.

**A faithful result may move to the other neighbour.** The functions of
[the precision contract](../math/functions.md) return one of the two
representable values around the exact result, within a stated bound. Which of
the two is not promised, and a new kernel may choose differently. The changelog
lists every release that does so. Code that needs the same bits from one version
to the next pins the version.

**A widened domain is breaking** because the callers of a library with no panic
path write code for the `None` case: a value where they handled a refusal
changes what their program does.

The minimum Rust version is the `rust-version` of `Cargo.toml`. It may rise in a
minor version, never in a patch version, and the changelog says so.

## How it is checked

`just semver` compares the public interface with the last published version,
using
[`cargo-semver-checks`](https://github.com/obi1kenobi/cargo-semver-checks), and
fails on a breaking change of a signature. It runs on every pull request.

A breaking change is announced in its commit, with the `!` mark or the
`BREAKING CHANGE:` footer of
[Conventional Commits](https://www.conventionalcommits.org). The release tool
reads the same marks to choose the next version, so once such a commit is on the
branch the check has nothing left to refuse and reports that instead.

The check sees signatures only. The rows of the table about values, domains and
bounds are held by the tests and proofs of
[How the claims are checked](verification.md): a change of a result fails a
hand-computed table, the oracle or a proof, and whoever changes the expected
value decides which row of the table applies.

## What 1.0 requires

Version 1.0 is the commitment that the interface no longer breaks without a new
major version. It is cut when all of these hold:

- the stories of the first milestone are closed: the float conversions, the
  restriction lints, the minimum Rust version, the tests on other targets;
- the cycle counts of the operations are measured on a real processor and
  published in [What an operation costs](cost.md);
- the panic-freedom check runs in CI (it does, see
  [How the claims are checked](verification.md));
- the 64-bit types offer the functions of the 32-bit types, so that the two
  interfaces are settled together;
- every public operation has its entry in the
  [reference](../reference/README.md) and its row in
  [Proofs and their limits](proofs.md);
- two releases in a row have passed `just semver` without a breaking change.
