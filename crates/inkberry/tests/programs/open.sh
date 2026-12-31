#!/bin/sh
# Started through a link: runs the program beside it so that the kernel refuses to shut it in, because
# nobody can raise a limit again.
ulimit -d 90000
exec "${0%/*}/inkberry" "$@"
