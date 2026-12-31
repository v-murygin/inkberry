The same small plugin, packed by other programs on a Mac:

| File | Made with |
|---|---|
| `finder.zip` | `ditto -c -k --sequesterRsrc --keepParent`, which is what "Compress" in the Finder does. With `.DS_Store` and `__MACOSX` |
| `git.tar.gz`, `git.zip` | `git archive --prefix=…/`, as GitHub makes its archives |
| `tar.tar.gz` | the `tar` of macOS, in the folder itself, so that all paths begin with `./` |
| `zip.zip` | Info-ZIP |

An archive from Windows is missing.
