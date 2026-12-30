#!/bin/sh
# Keeps what a job is asked for, beside the link that starts this.
here=${0%/*}
/bin/cat > "$here/asked/$$" || exit 1
exec "$here/inkberry" "$@" < "$here/asked/$$"
